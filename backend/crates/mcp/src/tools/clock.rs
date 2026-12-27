//! The agent stamps the person in and out of the Stempeluhr (right "Stempeln"),
//! now or, after a time without a connection, at an earlier moment inside the
//! key's write window. Stamps follow the rules of the app; no undo takes them
//! back, the person corrects them on the attendance page.

use acta_agents::api_keys::ApiKeyScope;
use acta_entries::entry_store::lock_persons;
use acta_platform::db::Connection;
use acta_platform::events::UserEvent;
use acta_platform::{Result, now_ms};
use acta_rules::agent::time_input::{format_instant, parse_instant};
use acta_rules::agent::window::CLOCK_SKEW_MS;
use acta_rules::i18n::Text;
use acta_rules::org::Ids;
use acta_rules::worktime::mode::RecordingMode;
use acta_worktime::attendance::{stamp_in, stamp_out};
use acta_worktime::worktime::{AttendanceRecord, RecordedDay, attendance_days, attendance_today};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, done};
use crate::shape::{answer, invalid, shape_entries};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    request_id: String,
    at: Option<String>,
}

impl Call<'_> {
    /// The presences of a day that the Stempeluhr records; null when working
    /// time comes from entries or the key may not stamp.
    pub fn clock_of(&self, day: &RecordedDay, before: Option<&RecordedDay>) -> Value {
        if day.day.mode != RecordingMode::Clock || !self.p.may(ApiKeyScope::Clock) {
            return Value::Null;
        }
        let tz = self.app.zone.tz();
        let presence = |r: &AttendanceRecord| {
            json!({
                "start": format_instant(r.clocked_in, tz),
                "end": r.clocked_out.map(|end| format_instant(end, tz)),
                "type": r.r#type,
            })
        };
        json!({
            "sessions": day.records.iter().filter(|r| !r.unresolved).map(presence).collect::<Vec<_>>(),
            // A presence of the day before without an end; the person settles it in the app.
            "unresolved": before.is_some_and(|day| day.records.iter().any(AttendanceRecord::is_open)),
        })
    }

    pub async fn stamp(&self, tool: &str, args: Stamp) -> Result<Value> {
        let (app, zone, now) = (self.app, &self.app.zone, now_ms());
        let ids = Ids { user_id: self.p.user_id(), org_id: self.p.org_id() };
        let mut at = now;
        if let Some(given) = &args.at {
            at = parse_instant(given, zone.tz())?;
            if at > now + CLOCK_SKEW_MS {
                return Err(invalid(Text::new(
                    "Die Zeit liegt in der Zukunft.",
                    "The time is in the future.",
                ))
                .into());
            }
            at = at.min(now);
        }
        self.assert_writable(at)?;
        let day = zone.date_of(at);
        let days = attendance_days(app, ids, day, day, now).await?;
        if days.first().is_none_or(|day| day.day.mode != RecordingMode::Clock) {
            return Err(invalid(Text::new(
                "Die Arbeitszeit wird aus Zeiteinträgen erfasst.",
                "Working time is recorded from time entries.",
            ))
            .into());
        }

        let body = async |tx: &mut Connection| {
            lock_persons(tx, [ids.user_id]).await?;
            let date = zone.midnight(at);
            let mut entries = vec![];
            if tool == "clock_in" {
                stamp_in(tx, ids, date, at).await?;
            } else {
                let booked = stamp_out(tx, ids, date, at, &self.writer()).await?;
                entries = shape_entries(zone, self.p, &booked, tx).await?;
            }
            Ok(json!({ "ok": true, "at": format_instant(at, zone.tz()), "entries": entries }))
        };
        let mut result = self.write(&args.request_id, tool, None, body).await?;
        if done(&result) {
            app.events.publish(ids.user_id, UserEvent::Attendance).await;
            if let Some(entries) = result["entries"].as_array().filter(|entries| !entries.is_empty()) {
                app.events.publish(ids.user_id, UserEvent::Timer).await;
                self.after_booking(entries).await;
            }
            // As it stands now, also for a retry.
            let today = attendance_today(app, ids, now_ms()).await?;
            let mut clock = self.clock_of(&today.day, None);
            if clock.is_object() {
                clock["unresolved"] = today.unresolved_prev.is_some().into();
            }
            result["clock"] = clock;
        }
        Ok(answer(result))
    }
}
