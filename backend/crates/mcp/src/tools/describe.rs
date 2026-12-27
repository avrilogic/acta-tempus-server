//! The right "Beschreiben" (specs/013 US2): an agent fills in descriptions and
//! activities of the person's entries and of the running timer. Times, projects
//! and billable stay as they are.

use acta_entries::entry_history::description_by_agent;
use acta_entries::entry_store::{EntryPatch, UpdateOptions, publish_entries, update_entry};
use acta_entries::timer_booking::{TimerPatch, change_timer};
use acta_platform::Result;
use acta_platform::db::Connection;
use acta_platform::events::UserEvent;
use acta_rules::agent::text::{check_description, trim};
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::Text;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, done, human_text, present};
use crate::idempotency::once;
use crate::shape::{answer, invalid, shape_entry};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Items {
    request_id: String,
    #[serde(default)]
    replace: bool,
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    version: i64,
    description: Option<String>,
    #[serde(default, deserialize_with = "present")]
    activity_id: Option<Option<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timer {
    request_id: String,
    version: i64,
    description: Option<String>,
    #[serde(default, deserialize_with = "present")]
    activity_id: Option<Option<String>>,
}

fn nothing_given() -> AgentRuleError {
    invalid(Text::new(
        "Weder Beschreibung noch Tätigkeit angegeben.",
        "Neither description nor activity given.",
    ))
}

impl Call<'_> {
    async fn describe_one(&self, tx: &mut Connection, item: Item, replace: bool) -> Result<Value> {
        if item.description.is_none() && item.activity_id.is_none() {
            return Err(nothing_given().into());
        }
        let row = self.own_entry(tx, &item.id, item.version).await?;
        let mut patch = EntryPatch::default();
        if let Some(description) = item.description {
            let text = check_description(&description)?;
            let written = trim(&row.description);
            if text != written
                && !written.is_empty()
                && !replace
                && !description_by_agent(&mut *tx, &row).await?
            {
                return Err(human_text(&row).into());
            }
            patch.description = Some(text).filter(|text| *text != row.description);
        }
        if let Some(activity_id) = item.activity_id.filter(|id| *id != row.activity_id) {
            self.check_activity(tx, activity_id.as_deref()).await?;
            patch.activity_id = Some(activity_id);
        }
        let (row, operation_id) = if patch == EntryPatch::default() {
            (row, None)
        } else {
            let options = UpdateOptions { current: Some(row), ..Default::default() };
            let updated = update_entry(tx, &item.id, &patch, &self.writer(), options).await?;
            (updated.entry, Some(updated.operation_id))
        };
        let entry = shape_entry(&self.app.zone, self.p, &row, tx).await?;
        Ok(json!({ "id": row.id, "ok": true, "entry": entry, "operationId": operation_id }))
    }

    pub async fn describe_entries(&self, args: Items) -> Result<Value> {
        let Items { request_id, replace, items } = args;
        let result = once(self.app, &self.p.key.id, &request_id, "describe_entries", async |tx| {
            let mut results = vec![];
            for item in items {
                // A savepoint per item: a refused one leaves the others.
                let id = item.id.clone();
                let body = async |sp: &mut Connection| self.describe_one(sp, item, replace).await;
                results.push(self.attempt(tx, Some(&id), body).await?);
            }
            Ok(json!({ "results": results }))
        })
        .await?;
        let results = result["results"].as_array();
        if results.is_some_and(|all| all.iter().any(|r| r["operationId"].is_string())) {
            publish_entries(&self.app.events, std::slice::from_ref(&self.p.key.user_id)).await;
        }
        Ok(answer(result))
    }

    async fn describe_running(&self, tx: &mut Connection, args: Timer) -> Result<Value> {
        if args.description.is_none() && args.activity_id.is_none() {
            return Err(nothing_given().into());
        }
        let description = args.description.as_deref().map(check_description).transpose()?;
        if let Some(activity_id) = &args.activity_id {
            self.check_activity(tx, activity_id.as_deref()).await?;
        }
        let patch = TimerPatch { description, activity_id: args.activity_id, ..Default::default() };
        // A version the column cannot hold is none the timer has.
        let changed = match i32::try_from(args.version) {
            Ok(version) => {
                change_timer(&mut *tx, self.p.user_id(), version, &patch, Some(self.p.org_id())).await?
            }
            Err(_) => None,
        };
        let timer = self.timer_view(tx).await?;
        if changed.is_some() {
            return Ok(json!({ "ok": true, "timer": timer.json }));
        }
        Err(match timer.started_at {
            None => AgentRuleError::new(
                AgentReason::NotFound,
                Text::new(
                    "In dieser Organisation läuft kein Timer.",
                    "No timer is running in this organisation.",
                ),
            ),
            Some(_) => AgentRuleError::new(
                AgentReason::Stale,
                Text::new(
                    "Der Timer wurde inzwischen geändert.",
                    "The timer has been changed in the meantime.",
                ),
            )
            .with("current", timer.json),
        }
        .into())
    }

    pub async fn describe_timer(&self, args: Timer) -> Result<Value> {
        let request_id = args.request_id.clone();
        let body = async |tx: &mut Connection| self.describe_running(tx, args).await;
        let result = self.write(&request_id, "describe_timer", None, body).await?;
        if done(&result) {
            self.app.events.publish(self.p.user_id(), UserEvent::Timer).await;
        }
        Ok(answer(result))
    }
}
