//! What every key may ask: who it is, a day, a period.

use acta_agents::api_keys::ApiKeyScope;
use acta_entries::entry_store::EntryRow;
use acta_platform::db::{self, Executor, FromRow};
use acta_platform::zone::Zone;
use acta_platform::{Result, now_ms};
use acta_rules::agent::time_input::{format_instant, parse_day};
use acta_rules::agent::window::is_writable_day;
use acta_rules::i18n::Text;
use acta_rules::org::Ids;
use acta_rules::text;
use acta_worktime::worktime::attendance_days;
use jiff::ToSpan;
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::{Value, json};

use super::Call;
use crate::idempotency::DAY_MS;
use crate::shape::{
    PAGE_SIZE, answer, decode_cursor, encode_cursor, fitting, invalid, shape_entries, today, write_window,
};

const MAX_SPAN_DAYS: i64 = 43;
const MIN_GAP_MS: i64 = 60_000;

#[derive(Deserialize)]
pub struct Day {
    day: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Period {
    from: String,
    to: String,
    project_id: Option<String>,
    cursor: Option<String>,
}

/// The running timer as an agent may see it.
pub struct TimerView {
    /// Details only in the key's organisation.
    pub json: Value,
    /// Its start, when it runs in the key's organisation.
    pub started_at: Option<i64>,
}

impl Call<'_> {
    pub async fn whoami(&self) -> Result<Value> {
        let (app, p) = (self.app, self.p);
        let now = now_ms();
        let zone = &app.zone;
        let used: i64 =
            db::query_scalar("select count(*) from mcp_requests where key_id = $1 and created_at > $2")
                .bind(&p.key.id)
                .bind(now - DAY_MS)
                .fetch_one(&app.db)
                .await?;
        let range = write_window(zone, p, now);
        let window = match p.can_write() || p.may(ApiKeyScope::Clock) {
            true => json!({
                "days": p.window_days,
                "unlimited": p.window_days.is_none(),
                "from": p.window_days.map(|_| range.from),
                "to": range.to,
            }),
            false => json!({ "days": 0, "unlimited": false, "from": null, "to": null }),
        };
        Ok(answer(json!({
            "person": { "name": format!("{} {}", p.first_name, p.last_name).trim(), "initials": p.initials },
            "organisation": { "name": p.org_name, "kind": if p.personal { "personal" } else { "team" } },
            "rights": p.rights.iter().map(|right| right.as_str()).collect::<Vec<_>>(),
            "timeZone": zone.tz().iana_name().unwrap_or("UTC"),
            "today": today(zone, now),
            "writeWindow": window,
            "limits": {
                "requestsPerMinute": app.config.mcp_requests_per_minute,
                "writesPerDay": app.config.mcp_writes_per_day,
                "writesLeftToday": (app.config.mcp_writes_per_day - used).max(0),
                "pageSize": PAGE_SIZE,
            },
            "key": {
                "name": p.key.name,
                "prefix": p.key.prefix(),
                "expiresAt": p.key.ends_at().map(|at| format_instant(at, zone.tz())),
            },
        })))
    }

    /// The person's entries in the key's organisation from one day to another,
    /// by start, at most `limit` after a place.
    async fn entries_in(
        &self,
        (from, to): (Date, Date),
        project_id: Option<&str>,
        after: Option<(i64, String)>,
        limit: Option<i64>,
    ) -> Result<Vec<EntryRow>> {
        let zone = &self.app.zone;
        let (after_start, after_id) = after.unzip();
        Ok(db::query_as(
            "select e.* from time_entries e join projects p on p.id = e.project_id
             where e.user_id = $1 and p.org_id = $2 and e.started_at >= $3 and e.started_at < $4
               and ($5::text is null or e.project_id = $5)
               and ($6::bigint is null or (e.started_at, e.id) > ($6, $7))
             order by e.started_at, e.id limit $8",
        )
        .bind(self.p.user_id())
        .bind(self.p.org_id())
        .bind(zone.start_of(from))
        .bind(zone.start_of(Zone::next(to)))
        .bind(project_id)
        .bind(after_start)
        .bind(after_id)
        .bind(limit)
        .fetch_all(&self.app.db)
        .await?)
    }

    pub async fn get_day(&self, args: Day) -> Result<Value> {
        let (app, p) = (self.app, self.p);
        let now = now_ms();
        let zone = &app.zone;
        let day = match args.day.as_deref().filter(|day| !day.is_empty()) {
            Some(day) => parse_day(day)?,
            None => today(zone, now),
        };
        let entries = async {
            let rows = self.entries_in((day, day), None, None, None).await?;
            let shaped = shape_entries(zone, p, &rows, &app.db).await?;
            Ok((rows, shaped))
        };
        let ids = Ids { user_id: p.user_id(), org_id: p.org_id() };
        // The day before shows a presence that was never ended.
        let (mut days, (rows, entries), timer) = tokio::try_join!(
            attendance_days(app, ids, day.yesterday().unwrap_or(day), day, now),
            entries,
            self.timer_view(&app.db),
        )?;
        let worked = days.pop();

        // The running timer counts up to now.
        let (start, end) = (zone.start_of(day), zone.start_of(Zone::next(day)));
        let running = timer
            .started_at
            .filter(|started| *started < end && now > start)
            .map(|started| (started.max(start), now.min(end)));
        let booked = rows.iter().map(|e| (e.started_at, e.started_at + i64::from(e.duration_sec) * 1000));
        let gaps: Vec<Value> = gaps(booked.chain(running).collect())
            .into_iter()
            .map(|(start, end)| {
                json!({
                    "start": format_instant(start, zone.tz()),
                    "end": format_instant(end, zone.tz()),
                    "durationSec": (end - start + 500) / 1000,
                })
            })
            .collect();
        let clock = worked.as_ref().map(|today| self.clock_of(today, days.first()));
        let worked = worked.as_ref().map(|worked| &worked.day);
        Ok(answer(json!({
            "day": day,
            "entries": entries,
            "gaps": gaps,
            "timer": timer.json,
            "worked": {
                "seconds": worked.map_or(0, |day| day.actual_sec),
                "mode": worked.map_or("entries", |day| day.mode.as_str()),
            },
            "clock": clock,
            "writable": p.can_write() && is_writable_day(day, write_window(zone, p, now)),
        })))
    }

    pub async fn list_entries(&self, args: Period) -> Result<Value> {
        let (from, to) = (parse_day(&args.from)?, parse_day(&args.to)?);
        if to < from {
            return Err(invalid(Text::new("\"to\" liegt vor \"from\".", "\"to\" is before \"from\".")).into());
        }
        if from.checked_add((MAX_SPAN_DAYS - 1).days()).is_ok_and(|last| to > last) {
            let message = text!(
                "Höchstens {MAX_SPAN_DAYS} Tage auf einmal; teile den Zeitraum auf.",
                "{MAX_SPAN_DAYS} days at a time at most; split the period."
            );
            return Err(invalid(message).into());
        }
        let after = args.cursor.as_deref().filter(|c| !c.is_empty()).map(decode_cursor).transpose()?;
        let project_id = args.project_id.as_deref().filter(|id| !id.is_empty());
        // One more than a page shows whether there is another.
        let limit = Some(PAGE_SIZE as i64 + 1);
        let rows = self.entries_in((from, to), project_id, after, limit).await?;
        let page = rows.get(..PAGE_SIZE).unwrap_or(&rows);
        let mut entries = shape_entries(&self.app.zone, self.p, page, &self.app.db).await?;
        entries.truncate(fitting(&entries));
        let last =
            entries.len().checked_sub(1).and_then(|i| rows.get(i)).filter(|_| entries.len() < rows.len());
        Ok(answer(json!({
            "entries": entries,
            "nextCursor": last.map(|row| encode_cursor(row.started_at, &row.id)),
        })))
    }

    pub async fn timer_view(&self, db: impl Executor<'_>) -> Result<TimerView> {
        #[derive(FromRow)]
        struct Row {
            org_id: String,
            version: i32,
            project_id: String,
            project: String,
            activity_id: Option<String>,
            activity: Option<String>,
            description: String,
            started_at: i64,
            state: String,
            segment_started_at: Option<i64>,
            accumulated_ms: i64,
        }
        let row: Option<Row> = db::query_as(
            "select t.org_id, t.version, t.project_id, p.title as project, t.activity_id, a.name as activity,
                    t.description, t.started_at, t.state, t.segment_started_at, t.accumulated_ms
             from active_timers t join projects p on p.id = t.project_id
             left join activities a on a.id = t.activity_id
             where t.user_id = $1",
        )
        .bind(self.p.user_id())
        .fetch_optional(db)
        .await?;
        Ok(match row {
            None => TimerView { json: json!({ "running": false }), started_at: None },
            Some(t) if t.org_id != self.p.org_id() => {
                TimerView { json: json!({ "running": true, "here": false }), started_at: None }
            }
            Some(t) => TimerView {
                started_at: Some(t.started_at),
                json: json!({
                    "running": true,
                    "here": true,
                    "version": t.version,
                    "projectId": t.project_id,
                    "project": t.project,
                    "activityId": t.activity_id,
                    "activity": t.activity,
                    "description": t.description,
                    "since": format_instant(t.started_at, self.app.zone.tz()),
                    "state": t.state,
                    // Without the pauses.
                    "elapsedSec": (t.accumulated_ms
                        + t.segment_started_at.map_or(0, |start| (now_ms() - start).max(0))) / 1000,
                }),
            },
        })
    }
}

/// The free time of at least a minute between the blocks of a day.
fn gaps(mut blocks: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    blocks.sort_by_key(|(start, _)| *start);
    let mut gaps = vec![];
    let mut reach = blocks.first().map_or(0, |(_, end)| *end);
    for (start, end) in blocks.into_iter().skip(1) {
        if start - reach >= MIN_GAP_MS {
            gaps.push((reach, start));
        }
        reach = reach.max(end);
    }
    gaps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_lie_between_blocks_also_when_these_overlap() {
        let min = |from: i64, to: i64| (from * 60_000, to * 60_000);
        assert_eq!(
            gaps(vec![min(60, 90), min(0, 30), min(5, 50), (90 * 60_000 + 59_999, 95 * 60_000)]),
            [min(50, 60)]
        );
        assert_eq!(gaps(vec![]), []);
    }
}
