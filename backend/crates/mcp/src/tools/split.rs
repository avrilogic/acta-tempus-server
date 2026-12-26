//! `split_entry` (specs/013 US3): one block becomes contiguous parts on the
//! same project, each with its own text. The first part keeps the entry's id and
//! attachments; the sum and the span stay, so the working time does too.

use acta_entries::entry_history::description_by_agent;
use acta_entries::entry_store::{
    EntryPatch, NewEntry, UpdateOptions, create_entries, publish_entries, update_entry,
};
use acta_platform::Result;
use acta_platform::db::Connection;
use acta_platform::ids::new_id;
use acta_rules::agent::split::{PartInterval, split_intervals};
use acta_rules::agent::text::{check_description, trim};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, done, human_text, present};
use crate::shape::{answer, shape_entries};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Split {
    request_id: String,
    id: String,
    version: i64,
    #[serde(default)]
    replace: bool,
    parts: Vec<Part>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Part {
    duration_sec: i64,
    description: Option<String>,
    #[serde(default, deserialize_with = "present")]
    activity_id: Option<Option<String>>,
}

impl Call<'_> {
    async fn split_one(&self, tx: &mut Connection, input: Split) -> Result<Value> {
        let row = self.own_entry(tx, &input.id, input.version).await?;
        let whole = PartInterval { started_at: row.started_at, duration_sec: row.duration_sec.into() };
        let durations: Vec<i64> = input.parts.iter().map(|part| part.duration_sec).collect();
        let intervals = split_intervals(whole, &durations)?;
        // A part after midnight lies on the next day; every part must be writable.
        for part in &intervals {
            self.assert_writable(part.started_at)?;
        }

        let mut parts = vec![];
        for (part, interval) in input.parts.into_iter().zip(intervals) {
            parts.push(NewEntry {
                id: None,
                user_id: row.user_id.clone(),
                project_id: row.project_id.clone(),
                // Without an activity or a text of its own, the entry's.
                activity_id: part.activity_id.unwrap_or_else(|| row.activity_id.clone()),
                started_at: interval.started_at,
                duration_sec: i32::try_from(interval.duration_sec)?,
                description: match part.description {
                    Some(text) => check_description(&text)?,
                    None => row.description.clone(),
                },
                billable: row.billable,
                transferred: false,
            });
        }
        let written = trim(&row.description);
        let replaces = !written.is_empty() && parts.iter().any(|part| part.description != written);
        if replaces && !input.replace && !description_by_agent(&mut *tx, &row).await? {
            return Err(human_text(&row).into());
        }
        let mut checked = vec![row.activity_id.clone()];
        for part in &parts {
            if !checked.contains(&part.activity_id) {
                self.check_activity(tx, part.activity_id.as_deref()).await?;
                checked.push(part.activity_id.clone());
            }
        }

        let operation_id = new_id("op");
        let writer = self.writer();
        let first = parts.remove(0);
        let patch = EntryPatch {
            duration_sec: Some(first.duration_sec),
            description: Some(first.description),
            activity_id: Some(first.activity_id),
            ..Default::default()
        };
        let options =
            UpdateOptions { operation_id: Some(&operation_id), current: Some(row), ..Default::default() };
        let first = update_entry(tx, &input.id, &patch, &writer, options).await?.entry;
        let mut entries = create_entries(tx, parts, &writer, Some(&operation_id)).await?.entries;
        entries.insert(0, first);
        let entries = shape_entries(&self.app.zone, self.p, &entries, tx).await?;
        Ok(json!({ "ok": true, "entries": entries, "operationId": operation_id }))
    }

    pub async fn split_entry(&self, args: Split) -> Result<Value> {
        let (request_id, id) = (args.request_id.clone(), args.id.clone());
        let body = async |tx: &mut Connection| self.split_one(tx, args).await;
        let result = self.write(&request_id, "split_entry", Some(&id), body).await?;
        if done(&result) {
            publish_entries(&self.app.events, std::slice::from_ref(&self.p.key.user_id)).await;
        }
        Ok(answer(result))
    }
}
