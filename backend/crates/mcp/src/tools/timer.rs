//! The agent steers the person's timer (right "Buchen"): start, stop (also at an
//! earlier end) and switch to another project. Booking works as in the app, one
//! entry per run segment; each call is one operation that `revert_change` and
//! the day undo take back, timer included (`agent_timer_ops`).

use acta_entries::agent_timer::TimerOpKind;
use acta_entries::timer_booking::{TimerData, TimerRow, WhichTimer, book_timer, put_timer};
use acta_platform::db::{self, Connection, Json};
use acta_platform::events::UserEvent;
use acta_platform::ids::new_id;
use acta_platform::{Error, Result, now_ms};
use acta_rules::agent::text::check_description;
use acta_rules::agent::time_input::parse_instant;
use acta_rules::agent::window::CLOCK_SKEW_MS;
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::Text;
use acta_rules::worktime::segments::{RunState, switch_instant};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, done};
use crate::shape::{answer, invalid, shape_entries};

/// A start may lie this far back, as in the app (specs/008).
const MAX_BACKDATE_MS: i64 = 24 * 60 * 60 * 1000;

/// What the timer runs on.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Task {
    project_id: String,
    activity_id: Option<String>,
    #[serde(default)]
    description: String,
    /// `None`: the project's when it stops.
    billable: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Start {
    request_id: String,
    #[serde(flatten)]
    task: Task,
    start: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stop {
    request_id: String,
    version: i64,
    end: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Switch {
    request_id: String,
    version: i64,
    #[serde(flatten)]
    task: Task,
}

impl Task {
    fn running_from(self, started_at: i64, description: String) -> TimerData {
        TimerData {
            project_id: self.project_id,
            activity_id: self.activity_id,
            description,
            billable: self.billable,
            state: RunState::Running,
            started_at,
            segment_started_at: Some(started_at),
            accumulated_ms: 0,
            segments: vec![],
        }
    }
}

impl Call<'_> {
    /// The person's timer in this organisation under lock, with the version the
    /// agent read.
    async fn own_timer(&self, tx: &mut Connection, version: i64) -> Result<TimerRow> {
        let which = WhichTimer { user_id: self.p.user_id(), ..Default::default() };
        let row = which.lock(tx).await?.filter(|row| row.org_id == self.p.org_id());
        let Some(row) = row else {
            return Err(AgentRuleError::new(
                AgentReason::NotFound,
                Text::new(
                    "In dieser Organisation läuft keine Uhr.",
                    "No clock is running in this organisation.",
                ),
            )
            .into());
        };
        if i64::from(row.version) != version {
            let current = self.timer_view(tx).await?.json;
            return Err(AgentRuleError::new(
                AgentReason::Stale,
                Text::new(
                    "Die Uhr wurde inzwischen geändert.",
                    "The clock has been changed in the meantime.",
                ),
            )
            .with("current", current)
            .into());
        }
        Ok(row)
    }

    /// Notes the operation, so that its undo can bring the timer back.
    async fn record(
        &self,
        tx: &mut Connection,
        op_id: &str,
        kind: TimerOpKind,
        previous: Option<&TimerRow>,
        after_version: Option<i32>,
    ) -> Result<()> {
        db::query(
            "insert into agent_timer_ops (op_id, user_id, org_id, key_id, kind, previous, after_version, at)
             values ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(op_id)
        .bind(self.p.user_id())
        .bind(self.p.org_id())
        .bind(&self.p.key.id)
        .bind(kind.as_str())
        .bind(previous.map(|row| Json(row.data())))
        .bind(after_version)
        .bind(now_ms())
        .execute(tx)
        .await?;
        Ok(())
    }

    /// Live update and budget alerts after a timer call, as the app does.
    async fn after_timer(&self, result: Value) -> Result<Value> {
        if done(&result) {
            self.app.events.publish(self.p.user_id(), UserEvent::Timer).await;
            if let Some(entries) = result["entries"].as_array().filter(|entries| !entries.is_empty()) {
                self.after_booking(entries).await;
            }
        }
        Ok(answer(result))
    }

    async fn start(&self, tx: &mut Connection, args: Start) -> Result<Value> {
        let now = now_ms();
        let mut started_at = now;
        if let Some(start) = &args.start {
            started_at = parse_instant(start, self.app.zone.tz())?;
            if started_at > now + CLOCK_SKEW_MS {
                return Err(invalid(Text::new(
                    "Die Startzeit liegt in der Zukunft.",
                    "The start time is in the future.",
                ))
                .into());
            }
            if started_at < now - MAX_BACKDATE_MS {
                return Err(invalid(Text::new(
                    "Die Startzeit darf höchstens 24 Stunden zurückliegen.",
                    "The start time can be 24 hours ago at most.",
                ))
                .into());
            }
            started_at = started_at.min(now);
        }
        self.bookable_project(tx, &args.task.project_id).await?;
        self.check_activity(tx, args.task.activity_id.as_deref()).await?;
        let description = check_description(&args.task.description)?;
        let timer = args.task.running_from(started_at, description);
        let row = put_timer(&mut *tx, self.p.user_id(), self.p.org_id(), &timer, None, false).await?;
        let Some(row) = row else {
            let timer = self.timer_view(tx).await?.json;
            return Err(invalid(Text::new("Es läuft bereits eine Uhr.", "A clock is running already."))
                .with("timer", timer)
                .into());
        };
        let operation_id = new_id("op");
        self.record(tx, &operation_id, TimerOpKind::Start, None, Some(row.version)).await?;
        let timer = self.timer_view(tx).await?.json;
        Ok(json!({ "ok": true, "timer": timer, "operationId": operation_id }))
    }

    async fn stop(&self, tx: &mut Connection, args: Stop) -> Result<Value> {
        let now = now_ms();
        let row = self.own_timer(tx, args.version).await?;
        let mut end_at = now;
        if let Some(end) = &args.end {
            end_at = parse_instant(end, self.app.zone.tz())?;
            if end_at > now + CLOCK_SKEW_MS {
                return Err(invalid(Text::new(
                    "Die Endzeit liegt in der Zukunft.",
                    "The end time is in the future.",
                ))
                .into());
            }
            end_at = end_at.min(now);
            if end_at <= row.started_at {
                return Err(invalid(Text::new(
                    "Die Endzeit liegt vor dem Start der Uhr.",
                    "The end time is before the start of the clock.",
                ))
                .into());
            }
        }
        self.assert_writable(row.started_at)?;
        let operation_id = new_id("op");
        WhichTimer { user_id: self.p.user_id(), ..Default::default() }.take(tx).await?;
        let entries = book_timer(tx, &row, end_at, true, &self.writer(), Some(&operation_id)).await?;
        self.record(tx, &operation_id, TimerOpKind::Stop, Some(&row), None).await?;
        let entries = shape_entries(&self.app.zone, self.p, &entries, tx).await?;
        Ok(json!({ "ok": true, "entries": entries, "operationId": operation_id }))
    }

    async fn switch(&self, tx: &mut Connection, args: Switch) -> Result<Value> {
        let row = self.own_timer(tx, args.version).await?;
        self.bookable_project(tx, &args.task.project_id).await?;
        if args.task.project_id == row.project_id {
            return Err(invalid(
                Text::new("Die Uhr läuft schon auf diesem Projekt; Beschreibung und Tätigkeit ändert describe_timer.", "The clock is running on this project already; describe_timer changes description and activity."),
            )
            .into());
        }
        self.check_activity(tx, args.task.activity_id.as_deref()).await?;
        let description = check_description(&args.task.description)?;
        self.assert_writable(row.started_at)?;
        let operation_id = new_id("op");
        let switch_at = switch_instant(&row.like(), now_ms());
        let entries = book_timer(tx, &row, switch_at, false, &self.writer(), Some(&operation_id)).await?;
        let timer = args.task.running_from(switch_at, description);
        let updated = put_timer(&mut *tx, self.p.user_id(), self.p.org_id(), &timer, None, true)
            .await?
            .ok_or_else(|| Error::fault("the timer under lock is gone"))?;
        self.record(tx, &operation_id, TimerOpKind::Switch, Some(&row), Some(updated.version)).await?;
        let entries = shape_entries(&self.app.zone, self.p, &entries, &mut *tx).await?;
        let timer = self.timer_view(tx).await?.json;
        Ok(json!({ "ok": true, "entries": entries, "timer": timer, "operationId": operation_id }))
    }

    pub async fn start_timer(&self, args: Start) -> Result<Value> {
        let request_id = args.request_id.clone();
        let body = async |tx: &mut Connection| self.start(tx, args).await;
        self.after_timer(self.write(&request_id, "start_timer", None, body).await?).await
    }

    pub async fn stop_timer(&self, args: Stop) -> Result<Value> {
        let request_id = args.request_id.clone();
        let body = async |tx: &mut Connection| self.stop(tx, args).await;
        self.after_timer(self.write(&request_id, "stop_timer", None, body).await?).await
    }

    pub async fn switch_timer(&self, args: Switch) -> Result<Value> {
        let request_id = args.request_id.clone();
        let body = async |tx: &mut Connection| self.switch(tx, args).await;
        self.after_timer(self.write(&request_id, "switch_timer", None, body).await?).await
    }
}
