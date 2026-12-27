//! The tools. Their names, descriptions and input schemas are in `tools.json`;
//! a call arrives here with its right and its arguments checked.

mod book;
mod changes;
mod clock;
mod computer;
mod describe;
mod masterdata;
mod read;
mod report;
mod revert;
mod split;
mod timer;

use acta_entries::entry_store::{EntryRow, Writer, lock_entry};
use acta_entries::rule;
use acta_platform::db::{self, Connection};
use acta_platform::{App, Error, Result, now_ms};
use acta_rules::agent::time_input::day_key_of;
use acta_rules::agent::window::{DayRange, assert_writable_day};
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::{Text, t};
use acta_rules::text;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::idempotency::once;
use crate::principal::Principal;
use crate::shape::{invalid, refusal, refused, shape_entry, tool_error, write_window};

/// One call of a tool.
pub struct Call<'a> {
    pub app: &'a App,
    pub p: &'a Principal,
    /// `mcp/<client>`
    pub via: String,
}

/// Runs a tool: a broken rule of the whole call becomes a tool error in the
/// person's language, anything else a generic one (logged, never leaked).
pub async fn run(call: &Call<'_>, tool: &str, arguments: Value) -> Value {
    match call.dispatch(tool, arguments).await {
        Ok(result) => result,
        Err(e) => match rule(&e) {
            Some(broken) => refused(refusal(call.p, broken, None)),
            None => {
                tracing::error!(error = %e, tool, "tool failed");
                tool_error(&t(call.p.locale, "mcp.failed", &[]))
            }
        },
    }
}

fn read<T: DeserializeOwned>(arguments: Value) -> Result<T> {
    Ok(serde_json::from_value(arguments)?)
}

/// Tells `null` from a field that is not there.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(d).map(Some)
}

impl Call<'_> {
    async fn dispatch(&self, tool: &str, arguments: Value) -> Result<Value> {
        match tool {
            "whoami" => self.whoami().await,
            "get_day" => self.get_day(read(arguments)?).await,
            "get_computer_day" => self.get_computer_day(read(arguments)?).await,
            "list_entries" => self.list_entries(read(arguments)?).await,
            "list_changes" => self.list_changes(read(arguments)?).await,
            "list_projects" => self.list_projects(read(arguments)?).await,
            "get_project" => self.get_project(read(arguments)?).await,
            "list_customers" => self.list_customers().await,
            "list_activities" => self.list_activities().await,
            "describe_entries" => self.describe_entries(read(arguments)?).await,
            "describe_timer" => self.describe_timer(read(arguments)?).await,
            "split_entry" => self.split_entry(read(arguments)?).await,
            "create_entry" => self.create_entry(read(arguments)?).await,
            "update_entry" => self.update_entry(read(arguments)?).await,
            "start_timer" => self.start_timer(read(arguments)?).await,
            "stop_timer" => self.stop_timer(read(arguments)?).await,
            "switch_timer" => self.switch_timer(read(arguments)?).await,
            "clock_in" | "clock_out" => self.stamp(tool, read(arguments)?).await,
            "create_customer" | "update_customer" => self.customer(tool, read(arguments)?).await,
            "create_project" | "update_project" => self.project(tool, read(arguments)?).await,
            "create_activity" | "update_activity" => self.activity(tool, read(arguments)?).await,
            "revert_change" => self.revert_change(read(arguments)?).await,
            "report_issue" => self.report_issue(read(arguments)?).await,
            _ => Err(Error::fault("a tool without code")),
        }
    }

    fn writer(&self) -> Writer {
        Writer { key_id: Some(self.p.key.id.clone()), ..Writer::new(Some(self.p.user_id()), &self.via) }
    }

    fn window(&self) -> DayRange {
        write_window(&self.app.zone, self.p, now_ms())
    }

    fn assert_writable(&self, started_at: i64) -> Result<(), AgentRuleError> {
        assert_writable_day(day_key_of(started_at, self.app.zone.tz()), self.window())
    }

    /// One write per `request_id`. A broken rule leaves nothing behind but its
    /// refusal, which a retry gets again.
    async fn write(
        &self,
        request_id: &str,
        tool: &str,
        id: Option<&str>,
        body: impl AsyncFnOnce(&mut Connection) -> Result<Value>,
    ) -> Result<Value> {
        once(self.app, &self.p.key.id, request_id, tool, async |tx| self.attempt(tx, id, body).await).await
    }

    /// Runs `body` in a savepoint; `id` names the entry in the refusal.
    async fn attempt(
        &self,
        tx: &mut Connection,
        id: Option<&str>,
        body: impl AsyncFnOnce(&mut Connection) -> Result<Value>,
    ) -> Result<Value> {
        let mut savepoint = tx.begin().await?;
        let e = match body(&mut savepoint).await {
            Ok(result) => {
                savepoint.commit().await?;
                return Ok(result);
            }
            Err(e) => e,
        };
        let Some(broken) = rule(&e) else { return Err(e) };
        savepoint.rollback().await?;
        Ok(refusal(self.p, broken, id))
    }

    /// Refuses an activity that is not the organisation's.
    async fn check_activity(&self, tx: &mut Connection, id: Option<&str>) -> Result<()> {
        let Some(id) = id else { return Ok(()) };
        let known: Option<i32> = db::query_scalar("select 1 from activities where id = $1 and org_id = $2")
            .bind(id)
            .bind(self.p.org_id())
            .fetch_optional(tx)
            .await?;
        known.map(|_| ()).ok_or_else(|| {
            invalid(text!(
                "Tätigkeit {id} gibt es in dieser Organisation nicht.",
                "Activity {id} does not exist in this organisation."
            ))
            .into()
        })
    }

    /// The entry under lock when it is the person's and the organisation's.
    async fn own(&self, tx: &mut Connection, id: &str) -> Result<EntryRow> {
        let mut own = lock_entry(tx, id).await?.filter(|row| row.user_id == self.p.user_id());
        if let Some(row) = &own {
            let here: Option<i32> = db::query_scalar("select 1 from projects where id = $1 and org_id = $2")
                .bind(&row.project_id)
                .bind(self.p.org_id())
                .fetch_optional(&mut *tx)
                .await?;
            own = own.filter(|_| here.is_some());
        }
        own.ok_or_else(|| {
            AgentRuleError::new(
                AgentReason::NotFound,
                text!("Eintrag {id} nicht gefunden.", "Entry {id} not found."),
            )
            .with("id", id)
            .into()
        })
    }

    /// Refuses an entry that the key may not change, whatever its version.
    pub async fn check_entry(&self, id: &str) -> Result<()> {
        let row = self.own(&mut *self.app.db.begin().await?, id).await?;
        Ok(self.assert_writable_entry(&row)?)
    }

    /// An own entry in the version the agent read, when the key may change it.
    async fn own_entry(&self, tx: &mut Connection, id: &str, version: i64) -> Result<EntryRow> {
        let row = self.own(tx, id).await?;
        if i64::from(row.version) != version {
            let current = shape_entry(&self.app.zone, self.p, &row, tx).await?;
            return Err(AgentRuleError::new(
                AgentReason::Stale,
                Text::new(
                    "Der Eintrag wurde inzwischen geändert.",
                    "The entry has changed in the meantime; read it again and retry with the new version.",
                ),
            )
            .with("current", current)
            .into());
        }
        self.assert_writable_entry(&row)?;
        Ok(row)
    }

    /// Refuses an entry the key may not change: transferred, or outside the window.
    fn assert_writable_entry(&self, row: &EntryRow) -> Result<(), AgentRuleError> {
        if row.transferred {
            return Err(AgentRuleError::new(
                AgentReason::Transferred,
                Text::new("Der Eintrag ist bereits übertragen.", "The entry is transferred already."),
            ));
        }
        self.assert_writable(row.started_at)
    }
}

/// A person's text is replaced only on request (FR-025, R10).
fn human_text(row: &EntryRow) -> AgentRuleError {
    AgentRuleError::new(
        AgentReason::HumanText,
        Text::new(
            "Die Beschreibung stammt von einer Person; zum Ersetzen replace: true setzen.",
            "A person wrote the description; set replace: true to replace it (ask first).",
        ),
    )
    .with("text", row.description.as_str())
}

fn done(result: &Value) -> bool {
    result["ok"] == json!(true)
}
