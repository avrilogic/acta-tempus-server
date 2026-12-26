//! Reminders (docu/feat/collaboration N3, plan E8). Every replica runs the
//! job; duplicates collapse on the dedupe key of each occasion, so no leader
//! election is needed.

use std::collections::HashMap;

use acta_leave::leave::{LeaveAccount, LeaveSwap, load_day_contexts, load_leave_accounts};
use acta_platform::db::{self, FromRow};
use acta_platform::notifications::{NotifyOptions, notify, prune_notifications, resolve_prefs};
use acta_platform::zone::{Midnight, Zone};
use acta_platform::{App, Result, counters, now_ms};
use acta_rules::leave::dates::{add_days, iso_weekday, key_of, year_of};
use acta_rules::leave::days::{day_cost, day_input};
use acta_rules::notifications::NotificationType;
use acta_rules::org::parse_work_days;
use jiff::civil::Date;
use serde_json::{Value, json};

const HOUR: i64 = 60 * 60 * 1000;
/// Missing-time reminders only in the morning hours of the server's time zone.
const MISSING_FROM_HOUR: i8 = 9;
const MISSING_UNTIL_HOUR: i8 = 18;

fn in_hours(app: &App, now: i64) -> bool {
    (MISSING_FROM_HOUR..MISSING_UNTIL_HOUR).contains(&app.zone.at(now).hour())
}

/// One person, once per key. Returns how many notifications that made.
async fn remind(
    app: &App,
    user_id: &str,
    r#type: NotificationType,
    data: Value,
    (org_id, link, key): (&str, &str, &str),
) -> Result<i32> {
    let options = NotifyOptions { org_id: Some(org_id), link: Some(link), dedupe_key: Some(key) };
    let got = notify(app, &[user_id.to_owned()], r#type, data, options).await?;
    Ok(i32::try_from(got.len())?)
}

/// Stopwatch running longer than the account's threshold (default 8 h).
pub async fn remind_long_timers(app: &App, now: i64) -> Result<i32> {
    #[derive(FromRow)]
    struct Row {
        user_id: String,
        org_id: String,
        started_at: i64,
        running_ms: i64,
        project: String,
        prefs: Value,
    }
    let rows: Vec<Row> = db::query_as(
        "select t.user_id, t.org_id, t.started_at,
           t.accumulated_ms + coalesce($1 - t.segment_started_at, 0) as running_ms,
           p.title as project, u.notification_prefs as prefs
         from active_timers t join users u on u.id = t.user_id join projects p on p.id = t.project_id
         where t.state = 'running' and not exists (
           select 1 from notifications n
           where n.user_id = t.user_id and n.dedupe_key = 'timer:' || t.started_at)
         order by t.user_id",
    )
    .bind(now)
    .fetch_all(&app.db)
    .await?;
    let mut sent = 0;
    for row in rows {
        if row.running_ms < i64::from(resolve_prefs(&row.prefs).timer_hours) * HOUR {
            continue;
        }
        let data = json!({ "hours": row.running_ms.div_euclid(HOUR), "project": row.project });
        let key = format!("timer:{}", row.started_at);
        sent += remind(app, &row.user_id, NotificationType::ReminderTimer, data, (&row.org_id, "/", &key))
            .await?;
    }
    Ok(sent)
}

/// Still clocked in from an earlier day.
pub async fn remind_open_attendance(app: &App, now: i64) -> Result<i32> {
    let rows: Vec<(String, String, String, i64)> = db::query_as(
        "select a.id, a.user_id, a.org_id, a.clocked_in from attendance_records a
         where a.clocked_out is null and not a.unresolved and a.date < $1 and not exists (
           select 1 from notifications n where n.user_id = a.user_id and n.dedupe_key = 'attendance:' || a.id)
         order by a.clocked_in",
    )
    .bind(app.zone.midnight(now))
    .fetch_all(&app.db)
    .await?;
    let mut sent = 0;
    for (id, user_id, org_id, clocked_in) in rows {
        let (kind, data) = (NotificationType::ReminderAttendance, json!({ "date": clocked_in }));
        let key = format!("attendance:{id}");
        sent += remind(app, &user_id, kind, data, (&org_id, "/attendance", &key)).await?;
    }
    Ok(sent)
}

/// The latest day before `today` that is one of the organisation's work days.
pub fn previous_workday(today: Date, work_days: &[i32]) -> Option<Date> {
    (1..=7).map(|back| add_days(today, -back)).find(|day| work_days.contains(&iso_weekday(*day)))
}

/// Nothing booked on the last workday. Only for people who track time in that
/// organisation (an entry in the last 30 days), not on holidays, absences,
/// leave, closures, outside the contract's working days or after leaving
/// (contract with 0 hours) — each person's day through its cost (specs/010 D3).
pub async fn remind_missing_time(app: &App, now: i64) -> Result<i32> {
    if !in_hours(app, now) {
        return Ok(0);
    }
    let today = app.zone.date_of(now);
    let orgs: Vec<(String, String)> =
        db::query_as("select id, work_days from organizations order by id").fetch_all(&app.db).await?;
    let orgs: HashMap<String, Date> = orgs
        .into_iter()
        .filter_map(|(id, work_days)| Some((id, previous_workday(today, &parse_work_days(&work_days))?)))
        .collect();

    // Members with recent bookings in the organisation and none on its day, who
    // have not been told yet; organisations with an imported holiday, or an
    // organisation-wide one of an old pod (specs/010 D11), are left out.
    let (mut ids, mut keys, mut starts, mut ends) = (vec![], vec![], vec![], vec![]);
    for (id, day) in &orgs {
        ids.push(id.as_str());
        keys.push(day.to_string());
        starts.push(app.zone.midnight_of(*day));
        ends.push(app.zone.midnight_of(Zone::next(*day)));
    }
    let people: Vec<(String, String)> = db::query_as(
        "with o as materialized (
           select * from unnest($1::text[], $2::text[], $3::timestamptz[], $4::timestamptz[])
             as o (id, key, day, next_day)
           where not exists (
               select 1 from org_holiday_regions s join imported_holidays h on h.region_id = s.region_id
               where s.org_id = o.id and h.date = o.key)
             and not exists (
               select 1 from work_absences a where a.org_id = o.id and a.user_id is null and a.date = o.day)
         ), recent as materialized (
           select p.org_id, e.user_id, e.date from time_entries e join projects p on p.id = e.project_id
           where e.date >= $5
         )
         select o.id, m.user_id from o join memberships m on m.org_id = o.id
         where exists (select 1 from recent r where r.org_id = o.id and r.user_id = m.user_id)
           and not exists (select 1 from recent r where r.org_id = o.id and r.user_id = m.user_id
                             and r.date >= o.day and r.date < o.next_day)
           and not exists (select 1 from notifications n where n.user_id = m.user_id
                             and n.dedupe_key = 'missing:' || o.id || ':' || o.key)
         order by o.id, m.user_id",
    )
    .bind(&ids)
    .bind(&keys)
    .bind(&starts)
    .bind(&ends)
    .bind(Midnight(app.zone.start_of(today) - 30 * 24 * HOUR))
    .fetch_all(&app.db)
    .await?;
    let mut sent = 0;
    for colleagues in people.chunk_by(|a, b| a.0 == b.0) {
        let org_id = &colleagues[0].0;
        let Some(day) = orgs.get(org_id) else { continue };
        let ids: Vec<String> = colleagues.iter().map(|(_, user_id)| user_id.clone()).collect();
        let contexts = load_day_contexts(&app.db, &app.zone, &ids, org_id, *day, *day).await?;
        for (user_id, person) in ids.iter().zip(contexts) {
            let input = day_input(*day, &person.ctx);
            let cost = day_cost(&input);
            if !input.employed || !input.work_day || cost.capacity == 0.0 {
                continue;
            }
            // Fully away: sick, closure or leave (also a request) — nothing to book.
            if cost.absence + cost.closure + cost.leave >= cost.capacity {
                continue;
            }
            let (kind, data) =
                (NotificationType::ReminderMissingTime, json!({ "date": app.zone.start_of(*day) }));
            let key = format!("missing:{org_id}:{day}");
            sent += remind(app, user_id, kind, data, (org_id, "/time", &key)).await?;
        }
    }
    Ok(sent)
}

/// Leave carried over from last year and not taken yet (specs/010 D13, spec
/// Q2): a reminder on 15 January, on 15 February and two weeks before the
/// deadline, each once per person and year (dedupe key) — it documents the
/// employer's duty to warn, so it cannot be switched off. Only the latest
/// milestone reached is sent, so a late first run does not send three.
pub async fn remind_carryover(app: &App, now: i64) -> Result<i32> {
    if !in_hours(app, now) {
        return Ok(0);
    }
    let today = app.zone.date_of(now);
    let year = year_of(today);

    // Members with leave days on a contract in that organisation.
    let members: Vec<(String, String)> = db::query_as(
        "select m.org_id, m.user_id from memberships m where exists (
           select 1 from work_time_contracts c
           where c.user_id = m.user_id and c.org_id = m.org_id and c.leave_days_per_year is not null)
         order by m.org_id, m.user_id",
    )
    .fetch_all(&app.db)
    .await?;
    let mut sent = 0;
    for colleagues in members.chunk_by(|a, b| a.0 == b.0) {
        let org_id = &colleagues[0].0;
        let ids: Vec<String> = colleagues.iter().map(|(_, user_id)| user_id.clone()).collect();
        let accounts = load_leave_accounts(&app.db, &app.zone, &ids, org_id, year..=year, today).await?;
        sent += remind_carryover_in(app, org_id, ids.iter().zip(&accounts), today).await?;
    }
    Ok(sent)
}

async fn remind_carryover_in<'a>(
    app: &App,
    org_id: &str,
    accounts: impl Iterator<Item = (&'a String, &'a LeaveAccount)>,
    today: Date,
) -> Result<i32> {
    let year = year_of(today);
    let mut sent = 0;
    for (user_id, account) in accounts {
        let balance = account.balance(year, today, &LeaveSwap::default());
        let Some(until) = balance.carry_until.filter(|until| *until >= today) else { continue };
        if !balance.has_account || balance.carry_left <= 0.0 {
            continue;
        }
        let milestones =
            [("jan", key_of(year, 1, 15)), ("feb", key_of(year, 2, 15)), ("deadline", add_days(until, -14))];
        // Of two on the same day the later one in the list, as the sort had it.
        let reached = milestones.iter().filter(|(_, day)| *day <= today).max_by_key(|(_, day)| *day);
        let Some((milestone, _)) = reached else { continue };
        let data = json!({ "days": balance.carry_left, "year": year - 1, "date": app.zone.start_of(until) });
        let link = format!("/calendar?view=year&date={year}-01-01");
        let key = format!("carryover:{org_id}:{year}:{milestone}");
        sent +=
            remind(app, user_id, NotificationType::ReminderCarryover, data, (org_id, &link, &key)).await?;
    }
    Ok(sent)
}

/// How many reminders went out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    pub timers: i32,
    pub attendance: i32,
    pub missing: i32,
    pub carryover: i32,
    /// Old notifications removed.
    pub pruned: i32,
}

/// Everything that is due at `now`.
pub async fn run_reminders(app: &App, now: i64) -> Result<Sent> {
    run(app, now, true).await
}

async fn run(app: &App, now: i64, carryover: bool) -> Result<Sent> {
    Ok(Sent {
        timers: remind_long_timers(app, now).await?,
        attendance: remind_open_attendance(app, now).await?,
        missing: remind_missing_time(app, now).await?,
        carryover: if carryover { remind_carryover(app, now).await? } else { 0 },
        pruned: i32::try_from(prune_notifications(app).await?)?,
    })
}

/// Called once a minute by every replica.
pub async fn tick(app: &App) {
    if let Err(e) = scheduled(app, now_ms()).await {
        tracing::error!(error = %e, "[reminders] tick failed");
    }
}

pub(crate) async fn scheduled(app: &App, now: i64) -> Result<Sent> {
    // The leave account of everybody is a lot of work: one replica looks at it
    // once a day.
    let carryover = in_hours(app, now) && {
        let key = format!("reminders:carryover:{}", app.zone.date_of(now));
        counters::bump(&app.db, &key, 24 * 60 * 60, None).await? == 1
    };
    run(app, now, carryover).await
}
