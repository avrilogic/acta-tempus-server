//! Reports agents send over MCP, and people from the user menu (US5), to the
//! developers of ActaTempus (specs/014): stored first, then notified and, with
//! the forward configured, queued for postgate (specs/016). The superadmin
//! reads them; every person sees their own with postgate's answers.

use std::collections::HashMap;

use acta_platform::db::{self, AssertSqlSafe, Connection, FromRow, Json};
use acta_platform::ids::new_id;
use acta_platform::notifications::{NotifyOptions, notify};
use acta_platform::storage::{Object, report_screenshot_key};
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::agent::postgate::{UpdateKind, repeat_text};
use acta_rules::agent::report::{
    CheckedPersonReport, CheckedReport, ImageType, PERSON_REPORTS_PER_DAY, PersonReportInput, REPORT_LIMITS,
    ReportContent, ReportInput, ReportKind, ReportSource, check_person_report, check_report,
};
use acta_rules::agent::text::{trim, utf16_len};
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::{AppLocale, Text, t};
use acta_rules::notifications::NotificationType;
use acta_rules::text;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::agent_reports_postgate::kick_forward;
use crate::api_keys::KeyRow;

pub use acta_rules::agent::postgate::LocalStatus as ReportStatus;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const KEEP_CLOSED_MS: i64 = 180 * DAY_MS;
const LIST_MAX: i64 = 200;
const MINE_MAX: i64 = 50;

/// What the tables name, as the rules know it. A name the check constraints
/// keep out is a fault.
fn named<T>(name: &str, parse: fn(&str) -> Option<T>) -> Result<T> {
    parse(name).ok_or_else(|| Error::fault(format!("unknown value {name:?} in agent_reports")))
}

/// Adds a job for postgate when the forward is configured; the caller kicks
/// after the commit.
async fn enqueue(
    tx: &mut Connection,
    app: &App,
    report_id: &str,
    action: &str,
    body: Option<String>,
    now: i64,
) -> Result<()> {
    if app.config.postgate.is_some() {
        db::query(
            "insert into agent_report_jobs (report_id, action, body, next_at, created_at)
             values ($1, $2, $3, $4, $4)",
        )
        .bind(report_id)
        .bind(action)
        .bind(body)
        .bind(now)
        .execute(tx)
        .await?;
    }
    Ok(())
}

/// One sender at a time, until the transaction ends.
async fn lock(tx: &mut Connection, key: String) -> Result<()> {
    db::lock(tx, &[key]).await
}

/// What a report is known by after its transaction.
#[derive(FromRow)]
struct Stored {
    id: String,
    number: i32,
    title: String,
    count: i32,
}

/// Tells the superadmins of a new or reopened report and wakes the forward. A
/// task of its own, awaited: the report is stored, so this happens also when
/// the caller has hung up in the meantime.
async fn announce(
    app: &App,
    notice: Option<NotificationType>,
    report: Stored,
    dedupe_key: String,
) -> Result<()> {
    let app = app.clone();
    tokio::spawn(async move {
        if let Some(notice) = notice
            && let Err(e) = notify_new(&app, notice, &report, &dedupe_key).await
        {
            tracing::warn!(error = %e, "agent reports: notify failed");
        }
        kick_forward(&app);
    })
    .await?;
    Ok(())
}

async fn notify_new(app: &App, notice: NotificationType, report: &Stored, dedupe_key: &str) -> Result<()> {
    let superadmins: Vec<String> =
        db::query_scalar("select id from users where is_superadmin order by id").fetch_all(&app.db).await?;
    let link = format!("/admin/agent-reports?report={}", report.id);
    let data = json!({ "number": report.number, "title": report.title });
    let options = NotifyOptions { link: Some(&link), dedupe_key: Some(dedupe_key), ..Default::default() };
    notify(app, &superadmins, notice, data, options).await?;
    Ok(())
}

// ── From an agent ───────────────────────────────────────────────────────────

/// What a report needs of the principal of an MCP call. The organisation is
/// the key's.
#[derive(Clone, Copy, Debug)]
pub struct Sender<'a> {
    pub key: &'a KeyRow,
    pub first_name: &'a str,
    pub last_name: &'a str,
    pub org_name: &'a str,
    pub locale: AppLocale,
    /// `mcp/<client>`
    pub via: &'a str,
}

/// The answer of `report_issue`, kept for a retry with the same request id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendAnswer {
    pub ok: bool,
    pub number: i32,
    pub id: String,
    pub repeated: bool,
    pub count: i32,
    /// Always `open`.
    pub status: ReportStatus,
    pub message: String,
}

/// `report_issue` (specs/014 FR-001–FR-007, R2, R3): one transaction per key at
/// a time; a known request id returns its first answer, the daily cap counts
/// the key's sends, a repeat of the same kind and title counts on the key's
/// report and opens it again when it was closed; a report postgate deleted is
/// not repeated (specs/016 R6).
///
/// Refusals of the rules are [`AgentRuleError`]s, see [`crate::rule`].
pub async fn send_report(
    app: &App,
    sender: Sender<'_>,
    request_id: &str,
    input: &ReportInput<'_>,
) -> Result<SendAnswer> {
    let key = sender.key;
    let now = now_ms();
    let mut tx = app.db.begin().await?;
    lock(&mut tx, format!("mcp-report:{}", key.id)).await?;
    let done: Option<Json<SendAnswer>> =
        db::query_scalar("select answer from agent_report_sends where key_id = $1 and request_id = $2")
            .bind(&key.id)
            .bind(request_id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(Json(answer)) = done {
        return Ok(answer);
    }

    let sent: i64 = db::query_scalar("select count(*) from agent_report_sends where key_id = $1 and at > $2")
        .bind(&key.id)
        .bind(now - DAY_MS)
        .fetch_one(&mut *tx)
        .await?;
    let limit = app.config.mcp_reports_per_day;
    if sent >= limit {
        let message = text!(
            "Höchstens {limit} Meldungen je Schlüssel in 24 Stunden.",
            "{limit} reports per key in 24 hours at most."
        );
        return Err(AgentRuleError::new(AgentReason::Limit, message).with("limit", limit).into());
    }

    let r = check_report(input)?;
    let existing: Option<(String, String)> = db::query_as(
        "select id, status from agent_reports
         where key_id = $1 and kind = $2 and title_key = $3 and postgate_deleted_at is null
         order by last_at desc, number desc limit 1 for update",
    )
    .bind(&key.id)
    .bind(r.kind.as_str())
    .bind(&r.title_key)
    .fetch_optional(&mut *tx)
    .await?;
    let repeated = existing.is_some();
    let reopened = existing.as_ref().is_some_and(|(_, status)| status != ReportStatus::Open.as_str());

    let report = match &existing {
        Some((id, _)) => count_repeat(&mut tx, id, now).await?,
        None => insert_report(&mut tx, sender, &r, now).await?,
    };
    let text = if repeated { "mcp.report.repeated" } else { "mcp.report.sent" };
    let answer = SendAnswer {
        ok: true,
        number: report.number,
        id: report.id.clone(),
        repeated,
        count: report.count,
        status: ReportStatus::Open,
        message: t(sender.locale, text, &[("number", &report.number), ("count", &report.count)]),
    };

    // The first send's text is the report's.
    let own = repeated.then_some(&r);
    let send_id = new_id("rps");
    db::query(
        "insert into agent_report_sends
           (id, report_id, key_id, request_id, at, repeat, reopened, text, tool, arguments, result, answer)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(&send_id)
    .bind(&report.id)
    .bind(&key.id)
    .bind(request_id)
    .bind(now)
    .bind(repeated)
    .bind(reopened)
    .bind(own.map(|r| &r.text))
    .bind(own.and_then(|r| r.tool.as_ref()))
    .bind(own.and_then(|r| r.arguments.as_ref()))
    .bind(own.and_then(|r| r.result.as_ref()))
    .bind(Json(&answer))
    .execute(&mut *tx)
    .await?;

    // postgate opens a done or declined ticket again with the append itself.
    let (action, body) = if repeated {
        ("append", Some(repeat_text(report.count, now, content_of(&r), app.zone.tz())))
    } else {
        ("create", None)
    };
    enqueue(&mut tx, app, &report.id, action, body, now).await?;
    tx.commit().await?;

    let notice = match (repeated, reopened) {
        (false, _) => Some(NotificationType::AgentReportReceived),
        (true, true) => Some(NotificationType::AgentReportReopened),
        (true, false) => None,
    };
    announce(app, notice, report, format!("agent-report:{send_id}")).await?;
    Ok(answer)
}

fn content_of(r: &CheckedReport) -> ReportContent<'_> {
    ReportContent {
        text: &r.text,
        tool: r.tool.as_deref(),
        arguments: r.arguments.as_deref(),
        result: r.result.as_deref(),
    }
}

async fn count_repeat(tx: &mut Connection, id: &str, now: i64) -> Result<Stored> {
    Ok(db::query_as(
        "update agent_reports
         set count = count + 1, last_at = $2, status = 'open', closed_at = null, closed_by = null
         where id = $1 returning id, number, title, count",
    )
    .bind(id)
    .bind(now)
    .fetch_one(tx)
    .await?)
}

async fn insert_report(
    tx: &mut Connection,
    sender: Sender<'_>,
    r: &CheckedReport,
    now: i64,
) -> Result<Stored> {
    let key = sender.key;
    Ok(db::query_as(
        "insert into agent_reports
           (id, kind, title, title_key, text, tool, arguments, result, user_id, key_id, org_id,
            person_name, org_name, key_name, key_prefix, client, app_version, created_at, last_at)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $18)
         returning id, number, title, count",
    )
    .bind(new_id("rep"))
    .bind(r.kind.as_str())
    .bind(&r.title)
    .bind(&r.title_key)
    .bind(&r.text)
    .bind(&r.tool)
    .bind(&r.arguments)
    .bind(&r.result)
    .bind(&key.user_id)
    .bind(&key.id)
    .bind(&key.org_id)
    .bind(person_name(sender.first_name, sender.last_name))
    .bind(sender.org_name)
    .bind(&key.name)
    .bind(key.prefix())
    .bind(sender.via)
    .bind(acta_platform::version())
    .bind(now)
    .fetch_one(tx)
    .await?)
}

fn person_name(first: &str, last: &str) -> String {
    trim(&format!("{first} {last}")).to_owned()
}

// ── From a person ───────────────────────────────────────────────────────────

/// `type` is what the bytes say (`rules::agent::report::image_type`), never the
/// form.
#[derive(Clone, Debug)]
pub struct Screenshot {
    pub bytes: Bytes,
    pub r#type: ImageType,
}

/// The answer of `/api/reports`.
#[derive(Clone, Debug, Serialize)]
pub struct PersonSendAnswer {
    pub ok: bool,
    pub id: String,
    pub number: i32,
    pub message: String,
}

/// A person's report from the user menu (specs/014 US5, FR-041–FR-046): never
/// merged, at most 20 per person in 24 hours (one at a time per person), the
/// screenshot stored before the row and removed again if the row fails.
///
/// Refusals of the rules are [`AgentRuleError`]s, see [`crate::rule`].
pub async fn send_person_report(
    app: &App,
    user: &Actor,
    locale: AppLocale,
    input: &PersonReportInput<'_>,
    screenshot: Option<Screenshot>,
) -> Result<PersonSendAnswer> {
    let r = check_person_report(input)?;
    let (app, user) = (app.clone(), user.clone());
    // A task of its own: when the browser hangs up half-way, no screenshot
    // stays behind without its report.
    tokio::spawn(async move {
        let id = new_id("rep");
        let key = report_screenshot_key(&id);
        if let Some(s) = &screenshot {
            app.storage.put(&key, s.bytes.clone(), s.r#type.as_str()).await?;
        }
        let report = match insert_person_report(&app, &user, &id, &r, screenshot.as_ref()).await {
            Ok(report) => report,
            Err(e) => {
                if screenshot.is_some() {
                    let _ = app.storage.delete(&key).await;
                }
                return Err(e);
            }
        };
        let number = report.number;
        let dedupe_key = format!("agent-report:{id}");
        announce(&app, Some(NotificationType::AgentReportReceived), report, dedupe_key).await?;
        Ok(PersonSendAnswer {
            ok: true,
            id,
            number,
            message: t(locale, "report.sent", &[("number", &number)]),
        })
    })
    .await?
}

async fn insert_person_report(
    app: &App,
    user: &Actor,
    id: &str,
    r: &CheckedPersonReport,
    screenshot: Option<&Screenshot>,
) -> Result<Stored> {
    let now = now_ms();
    let mut tx = app.db.begin().await?;
    lock(&mut tx, format!("person-report:{}", user.id)).await?;
    let sent: i64 = db::query_scalar(
        "select count(*) from agent_reports where user_id = $1 and source = 'person' and created_at > $2",
    )
    .bind(&user.id)
    .bind(now - DAY_MS)
    .fetch_one(&mut *tx)
    .await?;
    if sent >= PERSON_REPORTS_PER_DAY {
        let message = Text::of("report.limit", &[("limit", &PERSON_REPORTS_PER_DAY)]);
        return Err(AgentRuleError::new(AgentReason::Limit, message)
            .with("limit", PERSON_REPORTS_PER_DAY)
            .into());
    }
    // Without an active organisation both columns stay empty.
    let report: Stored = db::query_as(
        "insert into agent_reports
           (id, source, kind, title, title_key, text, user_id, org_id, org_name, person_name, client,
            app_version, page, browser, screenshot_type, screenshot_size, created_at, last_at)
         select $1, 'person', $2, $3, $4, $5, $6, o.id, o.name, $8, 'web', $9, $10, $11, $12, $13, $14, $14
         from (select 1) one left join organizations o on o.id = $7
         returning id, number, title, count",
    )
    .bind(id)
    .bind(r.kind.as_str())
    .bind(&r.title)
    .bind(&r.title_key)
    .bind(&r.text)
    .bind(&user.id)
    .bind(&user.org_id)
    .bind(person_name(&user.first_name, &user.last_name))
    .bind(acta_platform::version())
    .bind(&r.page)
    .bind(&r.browser)
    .bind(screenshot.map(|s| s.r#type.as_str()))
    .bind(screenshot.map(|s| i32::try_from(s.bytes.len())).transpose()?)
    .bind(now)
    .fetch_one(&mut *tx)
    .await?;
    // The screenshot travels with the submission.
    enqueue(&mut tx, app, id, "create", None, now).await?;
    tx.commit().await?;
    Ok(report)
}

/// A report's screenshot with who sent it; who may see it is the caller's
/// question (FR-048: superadmins and the sender).
pub struct ReportScreenshot {
    pub object: Object,
    /// Media type.
    pub r#type: String,
    pub user_id: Option<String>,
}

pub async fn report_screenshot(app: &App, id: &str) -> Result<Option<ReportScreenshot>> {
    let row: Option<(String, Option<String>)> = db::query_as(
        "select screenshot_type, user_id from agent_reports where id = $1 and screenshot_type is not null",
    )
    .bind(id)
    .fetch_optional(&app.db)
    .await?;
    let Some((r#type, user_id)) = row else { return Ok(None) };
    let object = app.storage.get(&report_screenshot_key(id)).await?;
    Ok(object.map(|object| ReportScreenshot { object, r#type, user_id }))
}

// ── Superadmin ──────────────────────────────────────────────────────────────

/// How far a report is on its way to postgate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForwardState {
    None,
    Pending,
    Failed,
    /// In postgate, or forwarded to Gitea before specs/016.
    Done,
}

/// `failed`: whether one of its jobs has failed; `None` without jobs.
fn forward_state(gitea_issue: Option<i32>, in_postgate: bool, failed: Option<bool>) -> ForwardState {
    match failed {
        Some(true) => ForwardState::Failed,
        Some(false) => ForwardState::Pending,
        None if in_postgate || gitea_issue.is_some() => ForwardState::Done,
        None => ForwardState::None,
    }
}

/// `None` is no filter.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReportFilter {
    pub status: Option<ReportStatus>,
    pub kind: Option<ReportKind>,
    pub source: Option<ReportSource>,
}

#[derive(Clone, Debug)]
pub struct ReportListItem {
    pub id: String,
    pub number: i32,
    pub source: ReportSource,
    pub kind: ReportKind,
    pub title: String,
    pub status: ReportStatus,
    pub count: i32,
    pub client: String,
    pub person_name: String,
    pub org_name: Option<String>,
    pub key_name: Option<String>,
    pub page: Option<String>,
    pub screenshot: bool,
    pub created_at: i64,
    pub last_at: i64,
    pub gitea_issue: Option<i32>,
    pub gitea_url: Option<String>,
    pub postgate_number: Option<i32>,
    pub forward: ForwardState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromRow)]
pub struct ReportCounts {
    pub open: i32,
    pub done: i32,
    pub discarded: i32,
}

#[derive(Clone, Debug)]
pub struct ReportList {
    pub reports: Vec<ReportListItem>,
    /// Of all reports, whatever the filter.
    pub counts: ReportCounts,
    pub forward_configured: bool,
}

pub async fn list_reports(app: &App, filter: ReportFilter) -> Result<ReportList> {
    #[derive(FromRow)]
    struct Row {
        #[sqlx(flatten)]
        report: ReportRow,
        /// 1 when one of its jobs has failed.
        failed: Option<i32>,
    }
    let sql = format!(
        "select {COLUMNS},
           (select max(case when j.last_error is null then 0 else 1 end)
            from agent_report_jobs j where j.report_id = r.id) as failed
         from agent_reports r
         where ($1::text is null or r.status = $1) and ($2::text is null or r.kind = $2)
           and ($3::text is null or r.source = $3)
         order by r.last_at desc, r.number desc limit $4"
    );
    let rows = db::query_as::<Row>(AssertSqlSafe(sql))
        .bind(filter.status.map(ReportStatus::as_str))
        .bind(filter.kind.map(ReportKind::as_str))
        .bind(filter.source.map(ReportSource::as_str))
        .bind(LIST_MAX)
        .fetch_all(&app.db);
    let counts = db::query_as(
        "select count(*) filter (where status = 'open')::int as open,
                count(*) filter (where status = 'done')::int as done,
                count(*) filter (where status = 'discarded')::int as discarded
         from agent_reports",
    )
    .fetch_one(&app.db);
    let (rows, counts): (Vec<Row>, ReportCounts) = tokio::try_join!(rows, counts)?;
    let item = |Row { report: r, failed }: Row| {
        Ok(ReportListItem {
            number: r.number,
            source: named(&r.source, ReportSource::parse)?,
            kind: named(&r.kind, ReportKind::parse)?,
            status: named(&r.status, ReportStatus::parse)?,
            forward: forward_state(r.gitea_issue, r.postgate_ticket.is_some(), failed.map(|n| n > 0)),
            screenshot: r.screenshot_type.is_some(),
            id: r.id,
            title: r.title,
            count: r.count,
            client: r.client,
            person_name: r.person_name,
            org_name: r.org_name,
            key_name: r.key_name,
            page: r.page,
            created_at: r.created_at,
            last_at: r.last_at,
            gitea_issue: r.gitea_issue,
            gitea_url: r.gitea_url,
            postgate_number: r.postgate_number,
        })
    };
    Ok(ReportList {
        reports: rows.into_iter().map(item).collect::<Result<_>>()?,
        counts,
        forward_configured: app.config.postgate.is_some(),
    })
}

/// A stored report. `kind`, `source` and `status` are the names of the rules'
/// enums, held to them by check constraints.
#[derive(Clone, Debug, FromRow)]
pub struct ReportRow {
    pub id: String,
    /// Shown as `#42`.
    pub number: i32,
    pub source: String,
    pub kind: String,
    pub title: String,
    pub text: String,
    pub tool: Option<String>,
    pub arguments: Option<String>,
    pub result: Option<String>,
    pub status: String,
    pub note: Option<String>,
    pub closed_at: Option<i64>,
    pub closed_by: Option<String>,
    pub user_id: Option<String>,
    pub person_name: String,
    pub org_name: Option<String>,
    pub key_name: Option<String>,
    pub key_prefix: Option<String>,
    pub client: String,
    pub app_version: String,
    pub count: i32,
    pub created_at: i64,
    pub last_at: i64,
    pub gitea_issue: Option<i32>,
    pub gitea_url: Option<String>,
    pub postgate_ticket: Option<String>,
    pub postgate_number: Option<i32>,
    pub postgate_deleted_at: Option<i64>,
    pub page: Option<String>,
    pub browser: Option<String>,
    pub screenshot_type: Option<String>,
    pub screenshot_size: Option<i32>,
}

impl ReportRow {
    pub fn kind(&self) -> Result<ReportKind> {
        named(&self.kind, ReportKind::parse)
    }
    pub fn source(&self) -> Result<ReportSource> {
        named(&self.source, ReportSource::parse)
    }
    pub fn status(&self) -> Result<ReportStatus> {
        named(&self.status, ReportStatus::parse)
    }
    pub fn content(&self) -> ReportContent<'_> {
        ReportContent {
            text: &self.text,
            tool: self.tool.as_deref(),
            arguments: self.arguments.as_deref(),
            result: self.result.as_deref(),
        }
    }
}

/// The columns of [`ReportRow`] of the table `r`. Named one by one: `r.*` in a
/// prepared statement breaks when a migration adds a column.
pub(crate) const COLUMNS: &str = "r.id, r.number, r.source, r.kind, r.title, r.text, r.tool, r.arguments,
    r.result, r.status, r.note, r.closed_at, r.closed_by, r.user_id, r.person_name, r.org_name, r.key_name,
    r.key_prefix, r.client, r.app_version, r.count, r.created_at, r.last_at, r.gitea_issue, r.gitea_url,
    r.postgate_ticket, r.postgate_number, r.postgate_deleted_at, r.page, r.browser, r.screenshot_type,
    r.screenshot_size";

/// One send. Text and context only of a repeat; the first one's are the report's.
#[derive(Clone, Debug, FromRow)]
pub struct ReportSend {
    pub at: i64,
    pub repeat: bool,
    pub reopened: bool,
    pub text: Option<String>,
    pub tool: Option<String>,
    pub arguments: Option<String>,
    pub result: Option<String>,
}

#[derive(Clone, Debug, FromRow)]
pub struct ReportJob {
    /// `create`, `append`, or left from the Gitea forward.
    pub action: String,
    pub attempts: i32,
    pub next_at: i64,
    pub last_error: Option<String>,
}

/// What postgate told about a report.
#[derive(Clone, Debug)]
pub struct ReportUpdate {
    pub kind: UpdateKind,
    /// The report's status after it.
    pub status: Option<ReportStatus>,
    pub text: Option<String>,
    pub author: Option<String>,
    pub issue_url: Option<String>,
    pub at: i64,
}

#[derive(Clone, Debug)]
pub struct ReportDetail {
    pub report: ReportRow,
    pub closed_by_name: Option<String>,
    /// Oldest first.
    pub sends: Vec<ReportSend>,
    pub jobs: Vec<ReportJob>,
    pub updates: Vec<ReportUpdate>,
    pub forward: ForwardState,
    pub forward_configured: bool,
}

pub async fn get_report(app: &App, id: &str) -> Result<Option<ReportDetail>> {
    #[derive(FromRow)]
    struct Row {
        #[sqlx(flatten)]
        report: ReportRow,
        closed_by_first: Option<String>,
        closed_by_last: Option<String>,
    }
    let sql = format!(
        "select {COLUMNS}, u.first_name as closed_by_first, u.last_name as closed_by_last
         from agent_reports r left join users u on u.id = r.closed_by where r.id = $1"
    );
    let row: Option<Row> = db::query_as(AssertSqlSafe(sql)).bind(id).fetch_optional(&app.db).await?;
    let Some(Row { report, closed_by_first, closed_by_last }) = row else { return Ok(None) };
    let sends = db::query_as(
        "select at, repeat, reopened, text, tool, arguments, result from agent_report_sends
         where report_id = $1 order by at, id",
    )
    .bind(id)
    .fetch_all(&app.db);
    let jobs = db::query_as(
        "select action, attempts, next_at, last_error from agent_report_jobs where report_id = $1 order by id",
    )
    .bind(id)
    .fetch_all(&app.db);
    let (sends, jobs): (Vec<ReportSend>, Vec<ReportJob>) = tokio::try_join!(sends, jobs)?;
    let updates = report_updates(app, &[id.to_owned()]).await?.remove(id).unwrap_or_default();

    let failed = (!jobs.is_empty()).then(|| jobs.iter().any(|j| j.last_error.is_some()));
    Ok(Some(ReportDetail {
        closed_by_name: closed_by_first.map(|first| person_name(&first, &closed_by_last.unwrap_or_default())),
        forward: forward_state(report.gitea_issue, report.postgate_ticket.is_some(), failed),
        report,
        sends,
        jobs,
        updates,
        forward_configured: app.config.postgate.is_some(),
    }))
}

/// Sets the status (FR-022); a note only with it. Stays in ActaTempus:
/// postgate has no call for a tool to set a status, and a later status from
/// postgate's feed wins (specs/016 R5). `false`: there is no such report.
pub async fn set_report_status(
    app: &App,
    actor_id: &str,
    id: &str,
    status: ReportStatus,
    note: Option<&str>,
) -> Result<bool> {
    if note.is_some_and(|n| utf16_len(n) > REPORT_LIMITS.note) {
        return Err(Error::invalid(text!(
            "Die Notiz ist länger als {} Zeichen.",
            "The note is longer than {} characters.",
            REPORT_LIMITS.note
        )));
    }
    let note = note.map(trim).filter(|n| !n.is_empty());
    // Closing again keeps the time and, without a new one, the note.
    let done = db::query(
        "update agent_reports set status = $2,
           closed_at = case when $2 = 'open' then null when status = $2 then coalesce(closed_at, $4) else $4 end,
           closed_by = case when $2 = 'open' then null else $3 end,
           note = coalesce($5, case when $2 = 'open' or status = $2 then note end)
         where id = $1",
    )
    .bind(id)
    .bind(status.as_str())
    .bind(actor_id)
    .bind(now_ms())
    .bind(note)
    .execute(&app.db)
    .await?;
    Ok(done > 0)
}

/// postgate's updates of the reports, oldest first, by report (specs/016 FR-009).
async fn report_updates(app: &App, ids: &[String]) -> Result<HashMap<String, Vec<ReportUpdate>>> {
    #[derive(FromRow)]
    struct Row {
        report_id: String,
        kind: String,
        status: Option<String>,
        text: Option<String>,
        author: Option<String>,
        issue_url: Option<String>,
        at: i64,
    }
    let mut by_report: HashMap<String, Vec<ReportUpdate>> = HashMap::new();
    if ids.is_empty() {
        return Ok(by_report);
    }
    let rows: Vec<Row> = db::query_as(
        "select report_id, kind, status, text, author, issue_url, at from agent_report_updates
         where report_id = any($1) order by at, id",
    )
    .bind(ids)
    .fetch_all(&app.db)
    .await?;
    for r in rows {
        let update = ReportUpdate {
            kind: named(&r.kind, UpdateKind::parse)?,
            status: r.status.as_deref().and_then(ReportStatus::parse),
            text: r.text,
            author: r.author,
            issue_url: r.issue_url,
            at: r.at,
        };
        by_report.entry(r.report_id).or_default().push(update);
    }
    Ok(by_report)
}

/// Deletes the screenshots of removed reports; a leftover file only logs.
async fn drop_screenshots(app: &App, rows: &[(String, Option<String>)]) {
    for (id, screenshot_type) in rows {
        if screenshot_type.is_some()
            && let Err(e) = app.storage.delete(&report_screenshot_key(id)).await
        {
            tracing::warn!(error = %e, report = id, "agent reports: screenshot not deleted");
        }
    }
}

/// `false`: there is no such report.
pub async fn remove_report(app: &App, id: &str) -> Result<bool> {
    let rows = db::query_as("delete from agent_reports where id = $1 returning id, screenshot_type")
        .bind(id)
        .fetch_all(&app.db)
        .await?;
    drop_screenshots(app, &rows).await;
    Ok(!rows.is_empty())
}

/// For the superadmin's navigation and overview.
pub async fn open_report_count(app: &App) -> Result<i32> {
    Ok(db::query_scalar("select count(*)::int from agent_reports where status = 'open'")
        .fetch_one(&app.db)
        .await?)
}

/// A report as the person who sent it sees it.
#[derive(Clone, Debug)]
pub struct MyReport {
    pub report: ReportRow,
    pub updates: Vec<ReportUpdate>,
}

/// The person's own reports and those sent with their keys (FR-030, FR-051),
/// with postgate's answers (specs/016 FR-009). The developers' note and the
/// issue link are taken out.
pub async fn list_mine(app: &App, me: &Actor) -> Result<Vec<MyReport>> {
    let sql = format!(
        "select {COLUMNS} from agent_reports r where r.user_id = $1 and ($3::text is null or r.org_id = $3)
         order by r.created_at desc, r.number desc limit $2"
    );
    let rows: Vec<ReportRow> = db::query_as(AssertSqlSafe(sql))
        .bind(&me.id)
        .bind(MINE_MAX)
        .bind(&me.only_org)
        .fetch_all(&app.db)
        .await?;
    let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
    let mut updates = report_updates(app, &ids).await?;
    let mine = |report: ReportRow| {
        let mut updates = updates.remove(&report.id).unwrap_or_default();
        updates.iter_mut().for_each(|u| u.issue_url = None);
        MyReport { report: ReportRow { note: None, gitea_url: None, gitea_issue: None, ..report }, updates }
    };
    Ok(rows.into_iter().map(mine).collect())
}

/// Closed reports go 180 days after closing (FR-025); sends and jobs cascade,
/// screenshots follow.
pub async fn prune_reports(app: &App) -> Result<usize> {
    let rows = db::query_as(
        "delete from agent_reports where status <> 'open' and closed_at < $1 returning id, screenshot_type",
    )
    .bind(now_ms() - KEEP_CLOSED_MS)
    .fetch_all(&app.db)
    .await?;
    drop_screenshots(app, &rows).await;
    Ok(rows.len())
}
