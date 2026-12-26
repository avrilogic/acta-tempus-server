//! Loading for the working day (specs/012): the recording-mode timelines of an
//! organisation, a person's entries and running timer as intervals, and the
//! attendance days of a range in the mode each day counts in.

use std::collections::HashMap;

use acta_entries::timer_booking::TimerRow;
use acta_leave::leave::{load_day_contexts, parse_work_days};
use acta_platform::db::{self, FromRow, Json};
use acta_platform::zone::{Midnight, Zone};
use acta_platform::{App, Error, Result};
use acta_rules::leave::dates::add_days;
use acta_rules::leave::days::{CostedDay, DayContext, cost_days};
use acta_rules::org::{
    AttendanceDay, CountedDay, Ids, RecordLike, build_attendance_day, finished_records_sec,
};
use acta_rules::worktime::contract_defaults::ModelDefaultsLike;
use acta_rules::worktime::day::{WorkingDayInput, working_day};
use acta_rules::worktime::intervals::{Interval, clip_intervals, merge_intervals, round_sec, total_ms};
use acta_rules::worktime::mode::{
    AssignmentLike, Dated, ModeRow, ModeSource, ModeTimelines, RecordingMode, resolve_mode,
};
use acta_rules::worktime::segments::booking_segments;
use jiff::civil::Date;
use serde::Deserialize;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// A row of a recording-mode timeline (organisation default or model).
#[derive(Clone, Debug, PartialEq)]
pub struct RecordingModeRow {
    pub id: String,
    /// `None` = the organisation's default.
    pub model_id: Option<String>,
    pub valid_from: Date,
    pub mode: RecordingMode,
}

/// A person's work-time setting from a day on (specs/012 R4).
#[derive(Clone, Debug, PartialEq)]
pub struct WorkAssignmentRow {
    pub id: String,
    pub user_id: String,
    pub valid_from: Date,
    pub model_id: Option<String>,
    /// `None` = follow the model / the default.
    pub mode: Option<RecordingMode>,
}

impl Dated for RecordingModeRow {
    fn valid_from(&self) -> Date {
        self.valid_from
    }
}

impl Dated for WorkAssignmentRow {
    fn valid_from(&self) -> Date {
        self.valid_from
    }
}

/// A clock record (`attendance_records`).
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct AttendanceRecord {
    pub id: String,
    pub user_id: String,
    pub org_id: String,
    pub date: Midnight,
    /// `work` or `business_trip`.
    pub r#type: String,
    pub clocked_in: i64,
    pub clocked_out: Option<i64>,
    pub note: String,
    pub unresolved: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

impl AttendanceRecord {
    /// Without an end, and nobody has said it does not count.
    pub fn is_open(&self) -> bool {
        self.clocked_out.is_none() && !self.unresolved
    }
}

/// The rows of an organisation that decide how a day is recorded.
#[derive(Clone, Debug, Default)]
pub struct Recording {
    pub modes: Vec<RecordingModeRow>,
    /// By name, with what a new contract starts with.
    pub models: Vec<(String, ModelDefaultsLike)>,
    pub assignments: Vec<WorkAssignmentRow>,
}

impl Recording {
    /// The organisation's own timeline.
    pub fn organisation(&self) -> impl Iterator<Item = &RecordingModeRow> {
        self.modes.iter().filter(|m| m.model_id.is_none())
    }
}

/// All mode rows and models of an organisation, and the assignments of
/// `user_ids` (`None` = all). One statement: the header asks on every page.
pub async fn load_recording(app: &App, org_id: &str, user_ids: Option<&[String]>) -> Result<Recording> {
    #[derive(Deserialize)]
    struct Mode {
        id: String,
        model_id: Option<String>,
        valid_from: Midnight,
        mode: RecordingMode,
    }
    #[derive(Deserialize)]
    struct Model {
        id: String,
        name: String,
        weekly_hours: Option<f64>,
        work_days: Option<String>,
        leave_days: Option<f64>,
    }
    #[derive(Deserialize)]
    struct Assignment {
        id: String,
        user_id: String,
        valid_from: Midnight,
        model_id: Option<String>,
        mode: Option<RecordingMode>,
    }
    type Rows = (Json<Vec<Mode>>, Json<Vec<Model>>, Json<Vec<Assignment>>);
    let (Json(modes), Json(models), Json(assignments)): Rows = db::query_as(
        "select
           (select coalesce(jsonb_agg(jsonb_build_object('id', id, 'model_id', model_id,
                       'valid_from', valid_from, 'mode', mode) order by valid_from, id), '[]')
            from recording_modes where org_id = $1),
           (select coalesce(jsonb_agg(jsonb_build_object('id', id, 'name', name, 'weekly_hours', weekly_hours,
                       'work_days', work_days, 'leave_days', leave_days) order by name, id), '[]')
            from work_models where org_id = $1),
           (select coalesce(jsonb_agg(jsonb_build_object('id', id, 'user_id', user_id, 'valid_from', valid_from,
                       'model_id', model_id, 'mode', mode) order by valid_from, id), '[]')
            from work_assignments where org_id = $1 and ($2::text[] is null or user_id = any($2)))",
    )
    .bind(org_id)
    .bind(user_ids)
    .fetch_one(&app.db)
    .await?;
    // By day: the rollout row holds an instant, not a midnight (R5).
    let day = |at: Midnight| app.zone.date_of(at.0);
    Ok(Recording {
        modes: modes
            .into_iter()
            .map(|r| RecordingModeRow {
                id: r.id,
                model_id: r.model_id,
                valid_from: day(r.valid_from),
                mode: r.mode,
            })
            .collect(),
        models: models
            .into_iter()
            .map(|m| {
                let defaults = ModelDefaultsLike {
                    id: m.id,
                    weekly_hours: m.weekly_hours,
                    work_days: parse_work_days(m.work_days.as_deref()),
                    leave_days: m.leave_days,
                };
                (m.name, defaults)
            })
            .collect(),
        assignments: assignments
            .into_iter()
            .map(|a| WorkAssignmentRow {
                id: a.id,
                user_id: a.user_id,
                valid_from: day(a.valid_from),
                model_id: a.model_id,
                mode: a.mode,
            })
            .collect(),
    })
}

pub fn timelines_for(rec: &Recording, user_id: &str) -> ModeTimelines {
    let mut timelines = ModeTimelines::default();
    for row in &rec.modes {
        let rows = match &row.model_id {
            Some(model) => timelines.models.entry(model.clone()).or_default(),
            None => &mut timelines.organisation,
        };
        rows.push(ModeRow { valid_from: row.valid_from, mode: row.mode });
    }
    timelines.assignments = rec
        .assignments
        .iter()
        .filter(|a| a.user_id == user_id)
        .map(|a| AssignmentLike { valid_from: a.valid_from, model_id: a.model_id.clone(), mode: a.mode })
        .collect();
    timelines
}

/// How a day is recorded, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct DayMode {
    pub mode: RecordingMode,
    pub source: ModeSource,
    pub model_id: Option<String>,
    pub model_name: Option<String>,
}

fn resolve(rec: &Recording, timelines: &ModeTimelines, day: Date) -> DayMode {
    let r = resolve_mode(day, timelines);
    let model = rec.models.iter().find(|(_, m)| r.model_id.as_ref() == Some(&m.id));
    DayMode {
        mode: r.mode,
        source: r.source,
        model_name: model.map(|(name, _)| name.clone()),
        model_id: r.model_id,
    }
}

pub fn mode_on(rec: &Recording, user_id: &str, day: Date) -> DayMode {
    resolve(rec, &timelines_for(rec, user_id), day)
}

/// Today's mode of a person in an organisation.
pub async fn mode_today(app: &App, user_id: &str, org_id: &str) -> Result<DayMode> {
    Ok(mode_on(&load_recording(app, org_id, Some(&[user_id.to_owned()])).await?, user_id, app.zone.today()))
}

/// A day of the attendance page with its clock records.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordedDay {
    pub day: AttendanceDay,
    /// By clock-in.
    pub records: Vec<AttendanceRecord>,
}

/// The clock records of people on the days from `from` to `to`.
async fn records_between(
    app: &App,
    user_ids: &[String],
    org_id: &str,
    from: Date,
    to: Date,
) -> Result<Vec<AttendanceRecord>> {
    Ok(db::query_as(
        "select id, user_id, org_id, date, type, clocked_in, clocked_out, note, unresolved, created_at, updated_at
         from attendance_records
         where user_id = any($1) and org_id = $2 and date >= $3 and date <= $4
         order by clocked_in",
    )
    .bind(user_ids)
    .bind(org_id)
    .bind(app.zone.midnight_of(from))
    .bind(app.zone.midnight_of(to))
    .fetch_all(&app.db)
    .await?)
}

/// People's entries in projects of the organisation that may reach into
/// `[from, to)`: whose, start, end.
async fn entry_intervals(
    app: &App,
    user_ids: &[String],
    org_id: &str,
    from: i64,
    to: i64,
) -> Result<Vec<(String, i64, i64)>> {
    Ok(db::query_as(
        "select e.user_id, e.started_at, e.started_at + e.duration_sec::bigint * 1000
         from time_entries e join projects p on p.id = e.project_id
         where e.user_id = any($1) and p.org_id = $2 and e.date >= $3 and e.date < $4
         order by e.started_at",
    )
    .bind(user_ids)
    .bind(org_id)
    // `date` is the start instant (specs/009); a day back for entries over midnight.
    .bind(Midnight(from - DAY_MS))
    .bind(Midnight(to))
    .fetch_all(&app.db)
    .await?)
}

/// The running or paused timers of people in the organisation.
async fn active_timers(app: &App, user_ids: &[String], org_id: &str) -> Result<Vec<TimerRow>> {
    Ok(db::query_as("select * from active_timers where user_id = any($1) and org_id = $2 order by user_id")
        .bind(user_ids)
        .bind(org_id)
        .fetch_all(&app.db)
        .await?)
}

/// The part of sorted, separate intervals that touches `[from, to)`.
fn touching(sorted: &[Interval], from: i64, to: i64) -> &[Interval] {
    let start = sorted.partition_point(|(_, end)| *end <= from);
    let end = sorted.partition_point(|(begin, _)| *begin < to);
    sorted.get(start..end).unwrap_or_default()
}

/// Attendance days of a person from `from` to `to` (both included), see
/// [`attendance_days_of`].
pub async fn attendance_days(
    app: &App,
    ids: Ids<'_>,
    from: Date,
    to: Date,
    now: i64,
) -> Result<Vec<RecordedDay>> {
    let people = attendance_days_of(app, &[ids.user_id.to_owned()], ids.org_id, from, to, now).await?;
    Ok(people.into_iter().next().unwrap_or_default())
}

/// Attendance days of several people, in the order of `user_ids`: the day cost
/// of specs/010 for target and credit, and the worked time of the mode each
/// day counts in (specs/012 R4, R6) — entries plus the running timer, or the
/// clock records plus today's open session, each up to `now`. Five statements,
/// however many days and people.
pub async fn attendance_days_of(
    app: &App,
    user_ids: &[String],
    org_id: &str,
    from: Date,
    to: Date,
    now: i64,
) -> Result<Vec<Vec<RecordedDay>>> {
    let zone = &app.zone;
    let (start, end) = (zone.start_of(from), zone.start_of(Zone::next(to)));
    let (records, contexts, recording, entries, timers) = tokio::try_join!(
        records_between(app, user_ids, org_id, from, to),
        load_day_contexts(&app.db, zone, user_ids, org_id, from, to),
        load_recording(app, org_id, Some(user_ids)),
        entry_intervals(app, user_ids, org_id, start, end),
        active_timers(app, user_ids, org_id),
    )?;
    let days: Vec<DayBounds> = std::iter::successors(Some(from), |day| day.tomorrow().ok())
        .take_while(|day| *day <= to)
        .map(|day| DayBounds { start: zone.start_of(day), end: zone.start_of(Zone::next(day)) })
        .collect();

    let mut records_of: HashMap<String, Vec<AttendanceRecord>> = HashMap::new();
    for r in records {
        records_of.entry(r.user_id.clone()).or_default().push(r);
    }
    let mut entries_of: HashMap<String, Vec<Interval>> = HashMap::new();
    for (user_id, start, end) in entries {
        entries_of.entry(user_id).or_default().push((start, end));
    }
    Ok(user_ids
        .iter()
        .zip(contexts)
        .map(|(user_id, person)| {
            let recorded = Recorded {
                records: records_of.remove(user_id).unwrap_or_default(),
                entries: entries_of.remove(user_id).unwrap_or_default(),
                timer: timers.iter().find(|t| t.user_id == *user_id),
            };
            let costed = cost_days(from, to, &person.ctx);
            let ids = Ids { org_id, user_id };
            days_of(zone, ids, &person.ctx, &recording, recorded, costed.iter().zip(&days), now)
        })
        .collect())
}

/// Local midnight of a day and of the next one.
struct DayBounds {
    start: i64,
    end: i64,
}

/// What one person recorded.
struct Recorded<'a> {
    records: Vec<AttendanceRecord>,
    entries: Vec<Interval>,
    timer: Option<&'a TimerRow>,
}

fn days_of<'a>(
    zone: &Zone,
    ids: Ids<'_>,
    ctx: &DayContext,
    recording: &Recording,
    recorded: Recorded<'_>,
    days: impl Iterator<Item = (&'a CostedDay, &'a DayBounds)>,
    now: i64,
) -> Vec<RecordedDay> {
    let timelines = timelines_for(recording, ids.user_id);
    let today = zone.date_of(now);
    let timer = recorded.timer.map_or_else(Vec::new, |t| booking_segments(&t.like(), now, false));
    let old_timer = recorded.timer.is_some_and(|t| t.started_at < zone.start_of(today));
    let work = merge_intervals(&[recorded.entries.as_slice(), &timer].concat());
    let mut records_by_day: HashMap<Date, Vec<AttendanceRecord>> = HashMap::new();
    for r in recorded.records {
        records_by_day.entry(zone.date_of(r.date.0)).or_default().push(r);
    }

    days.map(|(day, &DayBounds { start: day_start, end: day_end })| {
        let records = records_by_day.remove(&day.key).unwrap_or_default();
        let mode = resolve(recording, &timelines, day.key);

        // Clock: finished sessions, and today's open one up to now.
        let finished = records.iter().map(|r| RecordLike {
            clocked_in: r.clocked_in,
            clocked_out: r.clocked_out,
            unresolved: r.unresolved,
        });
        let mut presence: Vec<Interval> = records
            .iter()
            .filter(|r| !r.unresolved)
            .filter_map(|r| Some((r.clocked_in, r.clocked_out?)))
            .collect();
        let mut presence_sec = finished_records_sec(finished);
        let open = records.iter().find(|r| r.is_open()).filter(|_| day.key == today);
        if let Some(open) = open {
            presence.push((open.clocked_in, now));
            presence_sec += round_sec((now - open.clocked_in).max(0));
        }

        let work = touching(&work, day_start, day_end);
        let entries_sec = round_sec(total_ms(&clip_intervals(work, day_start, day_end)));
        let clock = mode.mode == RecordingMode::Clock;
        let working = working_day(&WorkingDayInput {
            day_start,
            day_end,
            intervals: if clock { &presence } else { work },
            mode: mode.mode,
            other_sec: clock.then_some(entries_sec),
            open_timer: !clock && old_timer && !clip_intervals(&timer, day_start, day_end).is_empty(),
        });
        let counted = CountedDay {
            mode: mode.mode,
            mode_source: mode.source,
            model_name: mode.model_name,
            presence_sec,
            entries_sec,
            working,
        };
        let day = build_attendance_day(day, &ctx.contracts, &ctx.org_work_days, ids, counted);
        RecordedDay { day, records }
    })
    .collect()
}

/// The day of `now` and what the day before left open.
#[derive(Clone, Debug, PartialEq)]
pub struct Today {
    pub day: RecordedDay,
    /// Yesterday's session without an end that nobody has settled.
    pub unresolved_prev: Option<AttendanceRecord>,
}

/// The attendance day of today (header, `attendance.today`).
pub async fn attendance_today(app: &App, ids: Ids<'_>, now: i64) -> Result<Today> {
    let today = app.zone.date_of(now);
    // Yesterday is the calendar day before, not 24 hours: after a change of the
    // clock its midnight is 23 or 25 hours away.
    let mut days = attendance_days(app, ids, add_days(today, -1), today, now).await?;
    let (Some(day), Some(yesterday)) = (days.pop(), days.pop()) else {
        return Err(Error::fault("today has no attendance day"));
    };
    Ok(Today { day, unresolved_prev: yesterday.records.into_iter().find(AttendanceRecord::is_open) })
}
