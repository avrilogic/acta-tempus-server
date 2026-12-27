//! The opt-in right "Buchen" (specs/013 US6): an agent books what is missing and
//! corrects project, activity, time and billable of the person's entries. A
//! booking never overlaps another entry of the person (in any organisation) or
//! the running timer, stays inside the window and never ends in the future.

use acta_entries::budget_alerts::check_budget;
use acta_entries::entry_history::move_documents;
use acta_entries::entry_store::{
    EntryPatch, NewEntry, UpdateOptions, create_entries, lock_persons, publish_entries, update_entry,
};
use acta_platform::db::{self, Connection};
use acta_platform::{Result, now_ms};
use acta_rules::agent::overlap::{EntryInterval, TimeInterval, assert_no_overlap};
use acta_rules::agent::text::check_description;
use acta_rules::agent::time_input::parse_instant;
use acta_rules::agent::window::assert_not_future;
use acta_rules::i18n::Text;
use acta_rules::text;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, done, present};
use crate::shape::{answer, invalid, shape_entry};

const MIN_SEC: i64 = 60;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Create {
    request_id: String,
    project_id: String,
    activity_id: Option<String>,
    start: String,
    end: Option<String>,
    duration_sec: Option<i64>,
    #[serde(default)]
    description: String,
    billable: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    request_id: String,
    id: String,
    version: i64,
    project_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    activity_id: Option<Option<String>>,
    start: Option<String>,
    duration_sec: Option<i64>,
    billable: Option<bool>,
}

impl Call<'_> {
    /// Whether a project's bookings are billable; refuses one that is not the
    /// organisation's or takes none (only active and internal ones do).
    pub async fn bookable_project(&self, tx: &mut Connection, id: &str) -> Result<bool> {
        let billable: Option<bool> = db::query_scalar(
            "select billable from projects
             where id = $1 and org_id = $2 and status in ('active', 'internal')",
        )
        .bind(id)
        .bind(self.p.org_id())
        .fetch_optional(tx)
        .await?;
        billable.ok_or_else(|| {
            invalid(text!(
                "Projekt {id} gibt es hier nicht oder es nimmt keine Buchungen an.",
                "Project {id} does not exist here or takes no entries."
            ))
            .into()
        })
    }

    /// Refuses a time shorter than a minute, in the future or outside the window.
    fn check_time(&self, started_at: i64, duration_sec: i64) -> Result<()> {
        if duration_sec < MIN_SEC {
            return Err(invalid(Text::new(
                "Ein Eintrag dauert mindestens eine Minute.",
                "An entry lasts at least one minute.",
            ))
            .into());
        }
        assert_not_future(started_at, duration_sec, now_ms())?;
        Ok(self.assert_writable(started_at)?)
    }

    /// Refuses a time that overlaps another entry of the person (any
    /// organisation) or the running timer. Call under the person's lock.
    async fn assert_free(
        &self,
        tx: &mut Connection,
        started_at: i64,
        duration_sec: i64,
        ignore: &[&str],
    ) -> Result<()> {
        let interval = TimeInterval { start: started_at, end: started_at + duration_sec * 1000 };
        // The earliest overlapping entry is the one named.
        let near: Vec<(String, i64, i64)> = db::query_as(
            "select id, started_at, duration_sec::bigint from time_entries
             where user_id = $1 and started_at < $2 and started_at + duration_sec::bigint * 1000 > $3
             order by started_at, id",
        )
        .bind(self.p.user_id())
        .bind(interval.end)
        .bind(interval.start)
        .fetch_all(&mut *tx)
        .await?;
        let near: Vec<EntryInterval> = near
            .into_iter()
            .map(|(id, started_at, duration_sec)| EntryInterval { id, started_at, duration_sec })
            .collect();
        let timer: Option<i64> = db::query_scalar("select started_at from active_timers where user_id = $1")
            .bind(self.p.user_id())
            .fetch_optional(tx)
            .await?;
        let timer = timer.map(|start| TimeInterval { start, end: now_ms().max(start) });
        Ok(assert_no_overlap(interval, &near, timer, ignore)?)
    }

    async fn create_one(&self, tx: &mut Connection, input: Create) -> Result<Value> {
        let zone = self.app.zone.tz();
        if input.end.is_some() == input.duration_sec.is_some() {
            return Err(invalid(Text::new(
                "Genau eines von end und durationSec angeben.",
                "Give exactly one of end and durationSec.",
            ))
            .into());
        }
        let started_at = parse_instant(&input.start, zone)?;
        let duration_sec = match (input.duration_sec, &input.end) {
            (None, Some(end)) => (parse_instant(end, zone)? - started_at + 500).div_euclid(1000),
            (given, _) => given.unwrap_or_default(),
        };
        self.check_time(started_at, duration_sec)?;
        let billable = self.bookable_project(tx, &input.project_id).await?;
        self.check_activity(tx, input.activity_id.as_deref()).await?;
        let description = check_description(&input.description)?;

        lock_persons(tx, [self.p.user_id()]).await?;
        self.assert_free(tx, started_at, duration_sec, &[]).await?;
        let entry = NewEntry {
            id: None,
            user_id: self.p.user_id().to_owned(),
            project_id: input.project_id,
            activity_id: input.activity_id,
            started_at,
            duration_sec: i32::try_from(duration_sec)?,
            description,
            billable: input.billable.unwrap_or(billable),
            transferred: false,
        };
        let created = create_entries(tx, vec![entry], &self.writer(), None).await?;
        let mut entry = Value::Null;
        if let Some(row) = created.entries.first() {
            entry = shape_entry(&self.app.zone, self.p, row, tx).await?;
        }
        Ok(json!({ "ok": true, "entry": entry, "operationId": created.operation_id }))
    }

    async fn update_one(&self, tx: &mut Connection, input: Update) -> Result<Value> {
        let row = self.own_entry(tx, &input.id, input.version).await?;
        let started_at = match &input.start {
            Some(start) => parse_instant(start, self.app.zone.tz())?,
            None => row.started_at,
        };
        let duration_sec = input.duration_sec.unwrap_or(row.duration_sec.into());
        let longer = duration_sec != i64::from(row.duration_sec);
        let mut patch = EntryPatch::default();
        if started_at != row.started_at || longer {
            self.check_time(started_at, duration_sec)?;
            self.assert_free(tx, started_at, duration_sec, &[&row.id]).await?;
            patch.started_at = Some(started_at).filter(|at| *at != row.started_at);
            patch.duration_sec = longer.then(|| i32::try_from(duration_sec)).transpose()?;
        }
        if let Some(project_id) = input.project_id.filter(|id| *id != row.project_id) {
            self.bookable_project(tx, &project_id).await?;
            patch.project_id = Some(project_id);
        }
        if let Some(activity_id) = input.activity_id.filter(|id| *id != row.activity_id) {
            self.check_activity(tx, activity_id.as_deref()).await?;
            patch.activity_id = Some(activity_id);
        }
        patch.billable = input.billable.filter(|billable| *billable != row.billable);
        let (row, operation_id) = if patch == EntryPatch::default() {
            (row, None)
        } else {
            let options = UpdateOptions { current: Some(row), ..Default::default() };
            let updated = update_entry(tx, &input.id, &patch, &self.writer(), options).await?;
            // Attachments follow their entry to another project (plan E9).
            if let Some(project_id) = &patch.project_id {
                move_documents(tx, &input.id, project_id).await?;
            }
            (updated.entry, Some(updated.operation_id))
        };
        let entry = shape_entry(&self.app.zone, self.p, &row, tx).await?;
        Ok(json!({ "ok": true, "entry": entry, "operationId": operation_id }))
    }

    /// After a booking: live update and the projects' budget alerts, as the app
    /// does. `entries` are the shaped ones.
    pub async fn after_booking(&self, entries: &[Value]) {
        publish_entries(&self.app.events, std::slice::from_ref(&self.p.key.user_id)).await;
        let mut told: Vec<&str> = vec![];
        for project_id in entries.iter().filter_map(|entry| entry["projectId"].as_str()) {
            if told.contains(&project_id) {
                continue;
            }
            told.push(project_id);
            // The booking stands, whatever becomes of the alert.
            if let Err(e) = check_budget(self.app, project_id).await {
                tracing::error!(error = %e, project = project_id, "budget alert failed");
            }
        }
    }

    pub async fn create_entry(&self, args: Create) -> Result<Value> {
        let request_id = args.request_id.clone();
        let body = async |tx: &mut Connection| self.create_one(tx, args).await;
        let result = self.write(&request_id, "create_entry", None, body).await?;
        self.booked(result).await
    }

    pub async fn update_entry(&self, args: Update) -> Result<Value> {
        let (request_id, id) = (args.request_id.clone(), args.id.clone());
        let body = async |tx: &mut Connection| self.update_one(tx, args).await;
        let result = self.write(&request_id, "update_entry", Some(&id), body).await?;
        self.booked(result).await
    }

    async fn booked(&self, result: Value) -> Result<Value> {
        if done(&result) && result["operationId"].is_string() {
            self.after_booking(std::slice::from_ref(&result["entry"])).await;
        }
        Ok(answer(result))
    }
}
