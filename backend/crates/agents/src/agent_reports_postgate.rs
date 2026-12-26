//! The forward of reports to postgate (specs/016): jobs in `agent_report_jobs`
//! run per report under a transaction-scoped advisory lock, in order, with
//! back-off (`create` → `SubmitReport`, `append` → `AppendToReport`); one
//! replica reads postgate's feed and keeps the reports in step (replies,
//! status, forward, deletion). Nothing here runs unless `POSTGATE_URL` and
//! `POSTGATE_KEY` are set.

use std::time::{Duration, Instant};

use acta_platform::db::{self, AssertSqlSafe, Connection, DbError, FromRow, Held, ProcessLock};
use acta_platform::notifications::{NotifyOptions, notify};
use acta_platform::storage::report_screenshot_key;
use acta_platform::{App, Error, Result, now_ms};
use acta_rules::agent::postgate::{
    LocalStatus, SubmitReportRequest, SubmittedReport, UpdateKind, clip, int64, issue_number, local_status,
    safe_link, submit_request, timestamp_ms, update_kind,
};
use acta_rules::agent::text::{cut, trim};
use acta_rules::notifications::NotificationType;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use tokio::sync::{Mutex, Notify};

use crate::agent_reports::{COLUMNS, ReportRow, prune_reports};
use crate::postgate::{
    AppendToReportRequest, Message, PostgateError, Update, append_to_report, pull_updates, submit_report,
    watch_updates,
};

const FLUSH_MAX: i64 = 20;
const MAX_BACKOFF_MIN: i64 = 60;
const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;
const TICK: Duration = Duration::from_secs(60);
const PULL_PAGE: usize = 100;
const PULL_PAGES: usize = 50;
/// A stream that lived this long reconnects at once when it ends; a shorter one waits for the tick.
const HEALTHY_STREAM: Duration = Duration::from_secs(30);
const CURSOR_KEY: &str = "agentReports.postgateCursor";
const FEED_LOCK: &str = "agent-reports:postgate-feed";
const NOTICE_TEXT_MAX: usize = 300;

// ── Jobs ────────────────────────────────────────────────────────────────────

/// Back-off after `attempts` failures: 1, 2, 4 … minutes, at most an hour; a
/// day for an error a retry soon will not fix (contracts/postgate.md).
fn retry_delay_ms(attempts: i32, code: &str) -> i64 {
    if matches!(code, "invalid_argument" | "already_exists") {
        return DAY_MS;
    }
    // 2^6 minutes are more than an hour.
    MAX_BACKOFF_MIN.min(1 << (attempts - 1).clamp(0, 6)) * MINUTE_MS
}

/// The submission of a stored report, with its screenshot when it still exists.
async fn submission(app: &App, report: &ReportRow) -> Result<SubmitReportRequest> {
    let mut screenshot = None;
    if report.screenshot_type.is_some()
        && let Some(object) = app.storage.get(&report_screenshot_key(&report.id)).await?
    {
        screenshot = Some(STANDARD.encode(object.bytes().await?));
    }
    let submitted = SubmittedReport {
        id: &report.id,
        number: report.number,
        source: report.source()?,
        kind: report.kind()?,
        title: &report.title,
        content: report.content(),
        user_id: report.user_id.as_deref(),
        person_name: &report.person_name,
        org_name: report.org_name.as_deref(),
        key_name: report.key_name.as_deref(),
        key_prefix: report.key_prefix.as_deref(),
        client: &report.client,
        app_version: &report.app_version,
        page: report.page.as_deref(),
        browser: report.browser.as_deref(),
    };
    Ok(submit_request(&submitted, screenshot))
}

/// A call to postgate that failed waits for its retry; a fault of our own
/// database rolls the whole run back.
enum JobError {
    Call(PostgateError),
    Fault(Error),
}

impl From<PostgateError> for JobError {
    fn from(e: PostgateError) -> Self {
        Self::Call(e)
    }
}

impl From<DbError> for JobError {
    fn from(e: DbError) -> Self {
        Self::Fault(e.into())
    }
}

/// The report's ticket, submitted now if it has none.
async fn ensure_ticket(app: &App, tx: &mut Connection, report: &mut ReportRow) -> Result<String, JobError> {
    if let Some(ticket) = &report.postgate_ticket {
        return Ok(ticket.clone());
    }
    let request = submission(app, report).await.map_err(|e| PostgateError::new("unknown", e.to_string()))?;
    let answer = submit_report(app, &request).await?;
    let ticket = answer
        .ticket_id
        .filter(|id| !id.is_empty())
        .ok_or_else(|| PostgateError::new("internal", "postgate SubmitReport: no ticket id"))?;
    db::query("update agent_reports set postgate_ticket = $2, postgate_number = $3 where id = $1")
        .bind(&report.id)
        .bind(&ticket)
        .bind(answer.number)
        .execute(tx)
        .await?;
    report.postgate_ticket = Some(ticket.clone());
    Ok(ticket)
}

#[derive(FromRow)]
struct Job {
    id: i64,
    action: String,
    body: Option<String>,
    attempts: i32,
    next_at: i64,
}

async fn run_job(app: &App, tx: &mut Connection, report: &mut ReportRow, job: &Job) -> Result<(), JobError> {
    match (job.action.as_str(), &job.body) {
        ("create", _) => {
            ensure_ticket(app, tx, report).await?;
        }
        // A ticket deleted in postgate takes no more messages (R6).
        ("append", Some(text)) if report.postgate_deleted_at.is_none() && !text.is_empty() => {
            let ticket = ensure_ticket(app, tx, report).await?;
            let request_id = format!("{}/{}", report.id, job.id);
            let request = AppendToReportRequest { request_id, ticket_id: &ticket, text, repeat: true };
            append_to_report(app, &request).await?;
        }
        // `attach`, `comment`, `close`, `reopen`: left from the Gitea forward.
        _ => {}
    }
    Ok(())
}

/// Runs one report's due jobs in order, unless another run holds the report.
/// The first failure stops the report (its later jobs wait), keeps the error
/// and schedules the retry.
async fn run_report(app: &App, report_id: &str, now: i64) -> Result<()> {
    // It calls postgate while it holds the report.
    let Some(mut tx) = Held::take(&app.db, format!("agent-report:{report_id}")).await? else {
        return Ok(());
    };
    let sql = format!("select {COLUMNS} from agent_reports r where r.id = $1");
    let report: Option<ReportRow> =
        db::query_as(AssertSqlSafe(sql)).bind(report_id).fetch_optional(&mut *tx).await?;
    let Some(mut report) = report else { return Ok(()) };
    let jobs: Vec<Job> = db::query_as(
        "select id, action, body, attempts, next_at from agent_report_jobs where report_id = $1 order by id",
    )
    .bind(report_id)
    .fetch_all(&mut *tx)
    .await?;
    for job in jobs {
        if job.next_at > now {
            break;
        }
        match run_job(app, &mut tx, &mut report, &job).await {
            Ok(()) => {}
            Err(JobError::Fault(e)) => return Err(e),
            Err(JobError::Call(e)) if job.action == "append" && e.code == "not_found" => {
                // The ticket is gone; the repeat stays in ActaTempus.
                tracing::warn!(error = %e, "agent reports: append dropped");
            }
            Err(JobError::Call(e)) => {
                let attempts = job.attempts + 1;
                db::query(
                    "update agent_report_jobs set attempts = $2, next_at = $3, last_error = $4 where id = $1",
                )
                .bind(job.id)
                .bind(attempts)
                .bind(now + retry_delay_ms(attempts, &e.code))
                .bind(cut(&e.to_string(), 500))
                .execute(&mut *tx)
                .await?;
                break;
            }
        }
        db::query("delete from agent_report_jobs where id = $1").bind(job.id).execute(&mut *tx).await?;
    }
    tx.finish().await?;
    Ok(())
}

/// The reports with due jobs, oldest report first, a bounded number per run.
pub async fn flush_due(app: &App) -> Result<()> {
    if app.config.postgate.is_none() {
        return Ok(());
    }
    let now = now_ms();
    let due: Vec<String> = db::query_scalar(
        "select distinct report_id from agent_report_jobs where next_at <= $1 order by report_id limit $2",
    )
    .bind(now)
    .bind(FLUSH_MAX)
    .fetch_all(&app.db)
    .await?;
    for report_id in due {
        run_report(app, &report_id, now).await?;
    }
    Ok(())
}

// ── Feed ────────────────────────────────────────────────────────────────────

/// The last applied sequence of postgate's feed (0 at the start).
async fn read_cursor(app: &App) -> Result<i64> {
    let value: Option<Value> = db::query_scalar("select value from platform_settings where key = $1")
        .bind(CURSOR_KEY)
        .fetch_optional(&app.db)
        .await?;
    Ok(int64(&value.unwrap_or_default()["seq"]))
}

/// The columns of a report an update may change.
#[derive(FromRow)]
struct Target {
    id: String,
    number: i32,
    title: String,
    status: String,
    closed_at: Option<i64>,
    closed_by: Option<String>,
    user_id: Option<String>,
    gitea_issue: Option<i32>,
    gitea_url: Option<String>,
    postgate_ticket: Option<String>,
    postgate_number: Option<i32>,
    postgate_deleted_at: Option<i64>,
}

impl Target {
    fn set_status(&mut self, status: LocalStatus, at: i64) {
        self.status = status.as_str().to_owned();
        self.closed_at = (status != LocalStatus::Open).then_some(at);
        self.closed_by = None;
    }
}

/// The report an update is about, held until the transaction ends.
async fn target_of(tx: &mut Connection, u: &Update) -> Result<Option<Target>> {
    for (column, value) in [("id", &u.external_id), ("postgate_ticket", &u.ticket_id)] {
        let Some(value) = value.as_deref().filter(|v| !v.is_empty()) else { continue };
        let sql = format!(
            "select id, number, title, status, closed_at, closed_by, user_id, gitea_issue, gitea_url,
                    postgate_ticket, postgate_number, postgate_deleted_at
             from agent_reports where {column} = $1 limit 1 for update"
        );
        let found = db::query_as(AssertSqlSafe(sql)).bind(value).fetch_optional(&mut *tx).await?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

struct Notice {
    r#type: NotificationType,
    user_id: String,
    dedupe_key: String,
    data: Value,
}

/// Applies one update of the feed (FR-007, FR-008) in one transaction that
/// moves the cursor forward; when the cursor is already past it, another reader
/// applied it and nothing happens. Returns whether it was applied.
pub async fn apply_update(app: &App, u: &Update) -> Result<bool> {
    let seq = int64(&u.seq);
    if seq == 0 {
        return Ok(false);
    }
    let mut tx = app.db.begin().await?;
    let moved = db::query(
        "insert into platform_settings as s (key, value, updated_at) values ($1, $2, $3)
         on conflict (key) do update set value = excluded.value, updated_at = excluded.updated_at
         where coalesce((s.value->>'seq')::bigint, 0) < $4",
    )
    .bind(CURSOR_KEY)
    .bind(json!({ "seq": seq }))
    .bind(now_ms())
    .bind(seq)
    .execute(&mut *tx)
    .await?;
    if moved == 0 {
        return Ok(false);
    }
    let notice = keep_in_step(&mut tx, u, seq).await?;
    tx.commit().await?;

    if let Some(n) = notice {
        let options = NotifyOptions {
            link: Some("/profile#my-agent-reports"),
            dedupe_key: Some(&n.dedupe_key),
            ..Default::default()
        };
        if let Err(e) = notify(app, &[n.user_id], n.r#type, n.data, options).await {
            tracing::warn!(error = %e, "agent reports: notify failed");
        }
    }
    Ok(true)
}

/// The update on its report, and what the reporter is told.
async fn keep_in_step(tx: &mut Connection, u: &Update, seq: i64) -> Result<Option<Notice>> {
    let Some(kind) = update_kind(&u.kind) else { return Ok(None) };
    // Not ours: deleted here, or another installation on the same tool.
    let Some(mut report) = target_of(tx, u).await? else { return Ok(None) };

    let filled = |s: &Option<String>| s.as_deref().map(trim).filter(|s| !s.is_empty()).map(str::to_owned);
    let at = timestamp_ms(&u.created_at).unwrap_or_else(now_ms);
    let text = filled(&u.text);
    let author = filled(&u.author).map(|a| cut(&a, 200).to_owned());
    // A ticket the job has not stored yet (its answer got lost) is known from the feed.
    if report.postgate_ticket.is_none()
        && let Some(ticket) = u.ticket_id.clone().filter(|t| !t.is_empty())
    {
        report.postgate_ticket = Some(ticket);
        report.postgate_number = u.number;
    }
    let mut issue_url = None;
    let mut notice = None;
    match kind {
        UpdateKind::Reply => notice = Some(NotificationType::AgentReportReply),
        UpdateKind::Status => {
            let next = local_status(&u.status).filter(|next| next.as_str() != report.status);
            if let Some(next) = next {
                report.set_status(next, at);
            }
            // A status that changes nothing here and says nothing is not worth a line (FR-008).
            if next.is_some() || text.is_some() {
                notice = Some(NotificationType::AgentReportStatus);
            }
        }
        UpdateKind::Forwarded => {
            issue_url = u.issue_url.as_deref().and_then(safe_link);
            if let Some(url) = &issue_url {
                report.gitea_issue = issue_number(url);
                report.gitea_url = Some(url.clone());
            }
        }
        UpdateKind::Deleted => {
            report.postgate_deleted_at = Some(at);
            if report.status == LocalStatus::Open.as_str() {
                report.set_status(LocalStatus::Discarded, at);
            }
        }
    }
    db::query(
        "update agent_reports set status = $2, closed_at = $3, closed_by = $4, gitea_issue = $5, gitea_url = $6,
           postgate_ticket = $7, postgate_number = $8, postgate_deleted_at = $9 where id = $1",
    )
    .bind(&report.id)
    .bind(&report.status)
    .bind(report.closed_at)
    .bind(&report.closed_by)
    .bind(report.gitea_issue)
    .bind(&report.gitea_url)
    .bind(&report.postgate_ticket)
    .bind(report.postgate_number)
    .bind(report.postgate_deleted_at)
    .execute(&mut *tx)
    .await?;
    if kind != UpdateKind::Status || notice.is_some() {
        db::query(
            "insert into agent_report_updates (report_id, seq, kind, status, text, author, issue_url, at)
             values ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(&report.id)
        .bind(seq)
        .bind(kind.as_str())
        .bind(&report.status)
        .bind(&text)
        .bind(&author)
        .bind(issue_url)
        .bind(at)
        .execute(&mut *tx)
        .await?;
    }
    Ok(notice.zip(report.user_id).map(|(r#type, user_id)| Notice {
        r#type,
        user_id,
        dedupe_key: format!("agent-report-update:{}:{seq}", report.id),
        data: json!({
            "number": report.number,
            "title": report.title,
            "status": report.status,
            "text": text.map(|t| clip(&t, NOTICE_TEXT_MAX)).unwrap_or_default(),
            "author": author.unwrap_or_default(),
        }),
    }))
}

/// Everything after the cursor with `PullUpdates`, page by page (the fallback of FR-006).
async fn pull_all(app: &App) -> Result<()> {
    let mut cursor = read_cursor(app).await?;
    for _ in 0..PULL_PAGES {
        let answer = pull_updates(app, cursor, PULL_PAGE).await?;
        for u in &answer.updates {
            apply_update(app, u).await?;
        }
        let next = answer.updates.iter().map(|u| int64(&u.seq)).fold(int64(&answer.cursor), i64::max);
        if answer.updates.len() < PULL_PAGE || next <= cursor {
            break;
        }
        cursor = next;
    }
    Ok(())
}

/// The reader of the feed in this process.
struct Feed {
    app: App,
    lock: Option<ProcessLock>,
    last_error: Option<String>,
}

/// Wakes the reader between two rounds.
static WAKE: Notify = Notify::const_new();

impl Feed {
    /// Whether this process may read: takes the lock (plan R3), or asks whether it
    /// still has it.
    async fn hold_lock(&mut self) -> Result<bool> {
        if let Some(lock) = &mut self.lock {
            if lock.is_held().await {
                return Ok(true);
            }
            tracing::warn!("agent reports: feed lock connection lost");
        }
        self.lock = ProcessLock::take(&self.app.db, FEED_LOCK).await?;
        Ok(self.lock.is_some())
    }

    /// `WatchUpdates` from the cursor until it ends, fails, or the lock is gone.
    async fn watch(&mut self) -> Result<()> {
        let app = self.app.clone();
        let mut shutdown = app.shutdown.clone();
        let mut updates = watch_updates(&app, read_cursor(&app).await?).await?;
        loop {
            let message = tokio::select! {
                _ = shutdown.wait_for(|down| *down) => return Ok(()),
                message = updates.next() => message?,
            };
            match message {
                None => return Ok(()),
                Some(Message::Update(u)) => {
                    apply_update(&app, &u).await?;
                }
                Some(Message::Heartbeat) => {
                    if !self.hold_lock().await? {
                        return Ok(());
                    }
                }
            }
        }
    }

    /// One round (FR-006): take the lock, pull what is missing, then watch. A
    /// stream that ran a while reconnects at once; otherwise the next tick, or
    /// report, tries again.
    async fn round(&mut self) -> Result<()> {
        while !self.app.is_shutting_down() && self.hold_lock().await? {
            pull_all(&self.app).await?;
            self.last_error = None;
            let started = Instant::now();
            if let Err(e) = self.watch().await {
                self.log_once(&e);
            }
            if started.elapsed() < HEALTHY_STREAM {
                break;
            }
        }
        Ok(())
    }

    fn log_once(&mut self, e: &Error) {
        let message = e.to_string();
        if self.last_error.as_ref() != Some(&message) {
            tracing::warn!(error = message, "agent reports: postgate feed");
            self.last_error = Some(message);
        }
    }

    async fn run(mut self) {
        let mut shutdown = self.app.shutdown.clone();
        loop {
            if let Err(e) = self.round().await {
                self.log_once(&e);
            }
            tokio::select! {
                _ = shutdown.wait_for(|down| *down) => break,
                () = WAKE.notified() => {}
                () = tokio::time::sleep(TICK) => {}
            }
        }
        if let Some(lock) = self.lock {
            lock.release().await;
        }
    }
}

/// Starts the reader of postgate's feed; once per process. One replica reads at
/// a time, the others ask each minute whether they may.
pub fn start(app: App) {
    if app.config.postgate.is_some() {
        tokio::spawn(Feed { app, lock: None, last_error: None }.run());
    }
}

// ── Scheduler ───────────────────────────────────────────────────────────────

/// Runs the due jobs now, without waiting, and wakes the feed when it sleeps.
pub fn kick_forward(app: &App) {
    // One run per process at a time. A run may have read a report's jobs just
    // before a new one came; whoever waits here gets a run of its own.
    static RUN: Mutex<()> = Mutex::const_new(());
    if app.config.postgate.is_none() {
        return;
    }
    WAKE.notify_waiters();
    let app = app.clone();
    tokio::spawn(async move {
        let _turn = RUN.lock().await;
        if let Err(e) = flush_due(&app).await {
            tracing::warn!(error = %e, "agent reports: forward failed");
        }
    });
}

/// Each minute: prune closed reports, run the jobs, keep the feed going
/// (specs/014 T028, specs/016). Does not wait for postgate.
pub async fn tick(app: &App) {
    if let Err(e) = prune_reports(app).await {
        tracing::warn!(error = %e, "agent reports: prune failed");
    }
    kick_forward(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_off_doubles_up_to_an_hour_a_day_for_a_permanent_error() {
        let minutes = |attempts, code| retry_delay_ms(attempts, code) / MINUTE_MS;
        assert_eq!([1, 2, 3, 6, 7, 5000].map(|n| minutes(n, "unavailable")), [1, 2, 4, 32, 60, 60]);
        assert_eq!(minutes(1, "invalid_argument"), 24 * 60);
        assert_eq!(minutes(1, "already_exists"), 24 * 60);
    }
}
