//! The Stempeluhr, corrections of its records and single days of absence.
//! Every page's days come from [`crate::worktime`].

use acta_accounts::memberships::get_membership;
use acta_entries::entry_store::{EntryRow, Writer};
use acta_entries::timer_booking::{TimerRow, book_timer};
use acta_leave::leave_requests::{create_leave, withdraw_leave};
use acta_platform::db::{self, Connection};
use acta_platform::events::UserEvent;
use acta_platform::ids::new_id;
use acta_platform::zone::Midnight;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::Text;
use acta_rules::leave::days::AbsenceType;
use acta_rules::leave::requests::LeaveRange;
use acta_rules::org::Ids;
use acta_rules::permissions::Ability;
use acta_rules::worktime::mode::RecordingMode;
use jiff::civil::Date;

use crate::worktime::{RecordedDay, attendance_days, mode_today};
use crate::{INVALID, check};

/// The person whose days are read: the caller, or with `attendance:read:all`
/// another member of the active organisation (specs/012 R13). `None`: the
/// caller has no organisation.
async fn day_owner<'a>(app: &App, user: &'a Actor, user_id: Option<&'a str>) -> Result<Option<Ids<'a>>> {
    let Some(org_id) = user.org_id.as_deref() else { return Ok(None) };
    let user_id = user_id.filter(|id| !id.is_empty()).unwrap_or(&user.id);
    if user_id != user.id {
        user.require(Ability::AttendanceReadAll)?;
        if get_membership(app, user_id, org_id).await?.is_none() {
            return Err(Error::forbidden(Text::NONE));
        }
    }
    Ok(Some(Ids { org_id, user_id }))
}

/// The days between two instants with activity, in either source.
pub async fn history(
    app: &App,
    user: &Actor,
    from: i64,
    to: i64,
    user_id: Option<&str>,
) -> Result<Vec<RecordedDay>> {
    let Some(owner) = day_owner(app, user, user_id).await? else { return Ok(vec![]) };
    let (from, to) = (app.zone.date_of(from), app.zone.date_of(to));
    let mut days = attendance_days(app, owner, from, to, now_ms()).await?;
    days.retain(|RecordedDay { day: d, .. }| {
        [d.actual_sec, d.target_sec, d.credit_sec, d.presence_sec, d.entries_sec].iter().any(|sec| *sec > 0)
            || d.absence.is_some()
    });
    Ok(days)
}

pub async fn calendar_month(
    app: &App,
    user: &Actor,
    year: i32,
    month: i32,
    user_id: Option<&str>,
) -> Result<Vec<RecordedDay>> {
    check((1970..=2100).contains(&year) && (1..=12).contains(&month), INVALID)?;
    let Some(owner) = day_owner(app, user, user_id).await? else { return Ok(vec![]) };
    let first = acta_rules::leave::dates::key_of(year, month, 1);
    attendance_days(app, owner, first, first.last_of_month(), now_ms()).await
}

/// `attendance_records.type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordType {
    Work,
    BusinessTrip,
}

impl RecordType {
    pub fn as_str(self) -> &'static str {
        match self {
            RecordType::Work => "work",
            RecordType::BusinessTrip => "business_trip",
        }
    }
}

/// Returns the new record's id and its instant.
pub async fn clock_in(app: &App, user: &Actor, r#type: RecordType, note: &str) -> Result<(String, i64)> {
    let org_id = user
        .org_id
        .as_deref()
        .ok_or_else(|| Error::forbidden(Text::new("Kein Org-Kontext", "No organisation")))?;
    // What the UI hides, the server refuses (specs/012 R10).
    if mode_today(app, &user.id, org_id).await?.mode == RecordingMode::Entries {
        return Err(Error::conflict(Text::new(
            "Die Arbeitszeit wird aus Zeiteinträgen erfasst.",
            "Working time is recorded from time entries.",
        )));
    }
    let (id, now) = (new_id("att"), now_ms());
    // The partial unique index attendance_one_open_per_day lets one open record
    // per day through, also under parallel clock-ins (double tap, second device).
    let done = db::query(
        "insert into attendance_records
           (id, user_id, org_id, date, type, clocked_in, note, unresolved, created_at, updated_at)
         values ($1, $2, $3, $4, $5, $6, $7, false, $6, $6)
         on conflict (user_id, date) where clocked_out is null do nothing",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(org_id)
    .bind(app.zone.midnight(now))
    .bind(r#type.as_str())
    .bind(now)
    .bind(note)
    .execute(&app.db)
    .await?;
    if done == 0 {
        return Err(Error::conflict(Text::new("Bereits eingestempelt", "Clocked in already")));
    }
    app.events.publish(&user.id, UserEvent::Attendance).await;
    Ok((id, now))
}

/// Ends a session and books the running timer at the same instant: presence
/// ends, so does a running task (specs/012 R9). Returns the instant and the
/// booked entries.
pub async fn clock_out(
    app: &App,
    user: &Actor,
    id: &str,
    note: Option<&str>,
) -> Result<(i64, Vec<EntryRow>)> {
    let found: Option<(String, String, bool)> =
        db::query_as("select user_id, org_id, clocked_out is null from attendance_records where id = $1")
            .bind(id)
            .fetch_optional(&app.db)
            .await?;
    let (user_id, org_id, open) =
        found.ok_or_else(|| Error::not_found(Text::new("Record nicht gefunden", "Record not found")))?;
    if user_id != user.id || user.org_id.as_ref() != Some(&org_id) {
        return Err(Error::forbidden(Text::same("Forbidden")));
    }
    let already = || Error::conflict(Text::new("Bereits ausgestempelt", "Clocked out already"));
    if !open {
        return Err(already());
    }

    let now = now_ms();
    let mut tx = app.db.begin().await?;
    let closed = db::query(
        "update attendance_records set clocked_out = $2, updated_at = $2, note = coalesce($3, note)
         where id = $1 and clocked_out is null",
    )
    .bind(id)
    .bind(now)
    .bind(note)
    .execute(&mut *tx)
    .await?;
    if closed == 0 {
        return Err(already());
    }
    let timer: Option<TimerRow> =
        db::query_as("delete from active_timers where user_id = $1 and org_id = $2 returning *")
            .bind(&user.id)
            .bind(&org_id)
            .fetch_optional(&mut *tx)
            .await?;
    let entries = match timer {
        Some(timer) => book_timer(&mut tx, &timer, now, false, &Writer::timer(&user.id), None).await?,
        None => vec![],
    };
    tx.commit().await?;

    if !entries.is_empty() {
        app.events.publish(&user.id, UserEvent::Timer).await;
    }
    app.events.publish(&user.id, UserEvent::Attendance).await;
    Ok((now, entries))
}

/// What becomes of a session of an earlier day that was never closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// It ended then.
    Correct(i64),
    BusinessTrip,
    /// It does not count.
    Ignore,
}

pub async fn resolve_unresolved(app: &App, user: &Actor, id: &str, how: Resolution) -> Result<()> {
    let found: Option<(String, String)> =
        db::query_as("select user_id, org_id from attendance_records where id = $1")
            .bind(id)
            .fetch_optional(&app.db)
            .await?;
    let (user_id, org_id) = found.ok_or_else(|| Error::not_found(Text::NONE))?;
    if user_id != user.id || user.org_id.as_ref() != Some(&org_id) {
        return Err(Error::forbidden(Text::NONE));
    }
    let now = now_ms();
    let (clocked_out, r#type) = match how {
        Resolution::Correct(at) => (Some(at), None),
        Resolution::BusinessTrip => (Some(now), Some(RecordType::BusinessTrip.as_str())),
        Resolution::Ignore => (None, None),
    };
    db::query(
        "update attendance_records set clocked_out = coalesce($2, clocked_out), type = coalesce($3, type),
           unresolved = unresolved or $4, updated_at = $5
         where id = $1",
    )
    .bind(id)
    .bind(clocked_out)
    .bind(r#type)
    .bind(how == Resolution::Ignore)
    .bind(now)
    .execute(&app.db)
    .await?;
    app.events.publish(&user.id, UserEvent::Attendance).await;
    Ok(())
}

/// `None` leaves a field as it is.
#[derive(Clone, Debug, Default)]
pub struct RecordPatch {
    pub clocked_in: Option<i64>,
    pub clocked_out: Option<i64>,
    pub r#type: Option<RecordType>,
    pub note: Option<String>,
}

/// Stamps in at a moment that may have passed: a program that was offline sends
/// it later. The caller has checked the mode of the day. Call under
/// `lock_persons`.
pub async fn stamp_in(tx: &mut Connection, ids: Ids<'_>, date: Midnight, at: i64) -> Result<()> {
    refuse_second_presence(tx, ids, date, at, at).await?;
    let done = db::query(
        "insert into attendance_records
           (id, user_id, org_id, date, type, clocked_in, note, unresolved, created_at, updated_at)
         values ($1, $2, $3, $4, 'work', $5, '', false, $6, $6)
         on conflict (user_id, date) where clocked_out is null do nothing",
    )
    .bind(new_id("att"))
    .bind(ids.user_id)
    .bind(ids.org_id)
    .bind(date)
    .bind(at)
    .bind(now_ms())
    .execute(tx)
    .await?;
    match done {
        0 => Err(AgentRuleError::new(
            AgentReason::Invalid,
            Text::new("Bereits eingestempelt.", "Clocked in already."),
        )
        .into()),
        _ => Ok(()),
    }
}

/// Stamps out at a moment that may have passed. A timer that ran then ends with
/// it and is booked, as [`clock_out`] does; one started later goes on.
pub async fn stamp_out(
    tx: &mut Connection,
    ids: Ids<'_>,
    date: Midnight,
    at: i64,
    writer: &Writer,
) -> Result<Vec<EntryRow>> {
    let open: Option<(String, i64)> = db::query_as(
        "select id, clocked_in from attendance_records
         where user_id = $1 and org_id = $2 and date = $3 and clocked_out is null and not unresolved",
    )
    .bind(ids.user_id)
    .bind(ids.org_id)
    .bind(date)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((id, clocked_in)) = open else {
        return Err(AgentRuleError::new(
            AgentReason::NotFound,
            Text::new("Nicht eingestempelt.", "Not clocked in."),
        )
        .into());
    };
    if at <= clocked_in {
        let message =
            Text::new("Das Ausstempeln liegt vor dem Einstempeln.", "Clocking out is before clocking in.");
        return Err(AgentRuleError::new(AgentReason::Invalid, message).into());
    }
    refuse_second_presence(tx, ids, date, clocked_in, at).await?;
    db::query("update attendance_records set clocked_out = $2, updated_at = $3 where id = $1")
        .bind(&id)
        .bind(at)
        .bind(now_ms())
        .execute(&mut *tx)
        .await?;
    let timer: Option<TimerRow> = db::query_as(
        "delete from active_timers where user_id = $1 and org_id = $2 and started_at < $3 returning *",
    )
    .bind(ids.user_id)
    .bind(ids.org_id)
    .bind(at)
    .fetch_optional(&mut *tx)
    .await?;
    match timer {
        Some(timer) => book_timer(tx, &timer, at, false, writer, None).await,
        None => Ok(vec![]),
    }
}

/// Refuses a presence from `start` to `end` that another ended one touches.
async fn refuse_second_presence(
    tx: &mut Connection,
    ids: Ids<'_>,
    date: Midnight,
    start: i64,
    end: i64,
) -> Result<()> {
    let other: Option<i32> = db::query_scalar(
        "select 1 from attendance_records
         where user_id = $1 and date = $2 and clocked_out > $3 and clocked_in <= $4 limit 1",
    )
    .bind(ids.user_id)
    .bind(date)
    .bind(start)
    .bind(end)
    .fetch_optional(tx)
    .await?;
    match other {
        Some(_) => {
            let message = Text::new(
                "In dieser Zeit ist schon eine Anwesenheit erfasst.",
                "Attendance is recorded for this time already.",
            );
            Err(AgentRuleError::new(AgentReason::Overlap, message).into())
        }
        None => Ok(()),
    }
}

pub async fn correct_record(app: &App, user: &Actor, id: &str, patch: &RecordPatch) -> Result<()> {
    let found: Option<(String, String)> =
        db::query_as("select user_id, org_id from attendance_records where id = $1")
            .bind(id)
            .fetch_optional(&app.db)
            .await?;
    let allowed = found.is_some_and(|(user_id, org_id)| {
        user.org_id == Some(org_id) && (user_id == user.id || user.can(Ability::AttendanceManageAll))
    });
    if !allowed {
        return Err(Error::forbidden(Text::same("Forbidden")));
    }
    db::query(
        "update attendance_records set clocked_in = coalesce($2, clocked_in),
           clocked_out = coalesce($3, clocked_out), type = coalesce($4, type), note = coalesce($5, note),
           updated_at = $6
         where id = $1",
    )
    .bind(id)
    .bind(patch.clocked_in)
    .bind(patch.clocked_out)
    .bind(patch.r#type.map(RecordType::as_str))
    .bind(&patch.note)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    Ok(())
}

pub async fn delete_record(app: &App, user: &Actor, id: &str) -> Result<()> {
    user.require(Ability::AttendanceManageAll)?;
    db::query("delete from attendance_records where id = $1 and org_id = $2")
        .bind(id)
        .bind(user.org()?)
        .execute(&app.db)
        .await?;
    Ok(())
}

/// Records a single day of the caller; returns the id of the row.
pub async fn add_absence(
    app: &App,
    user: &Actor,
    day: Date,
    r#type: AbsenceType,
    half_day: bool,
    note: &str,
) -> Result<String> {
    let org_id = user.org()?;
    // Leave is a range now (specs/010 D2): a single day of it is a one-day leave.
    if r#type == AbsenceType::Vacation {
        let range = LeaveRange { from: day, to: day, half_start: half_day, half_end: false };
        return Ok(create_leave(app, user, None, range, note).await?.id);
    }
    let id = new_id("abs");
    db::query(
        "insert into work_absences (id, org_id, user_id, date, type, half_day, note, created_at)
         values ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(&id)
    .bind(org_id)
    .bind(&user.id)
    .bind(app.zone.midnight_of(day))
    .bind(r#type.as_str())
    .bind(half_day)
    .bind(note)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    app.events.publish(&user.id, UserEvent::Attendance).await;
    Ok(id)
}

/// Removes a day of absence, or withdraws the leave with this id.
pub async fn delete_absence(app: &App, user: &Actor, id: &str) -> Result<()> {
    // The absence first: a day copied by migration 0006 is in both tables.
    let rows: Vec<(String, Option<String>, bool)> = db::query_as(
        "select org_id, user_id, false as is_leave from work_absences where id = $1
         union all select org_id, user_id, true from leaves where id = $1
         order by is_leave",
    )
    .bind(id)
    .fetch_all(&app.db)
    .await?;
    let Some((org_id, user_id, _)) = rows.first() else { return Err(Error::not_found(Text::NONE)) };
    if user.org_id.as_ref() != Some(org_id) {
        return Err(Error::forbidden(Text::NONE));
    }
    if user_id.as_ref() != Some(&user.id) {
        user.require(Ability::AbsencesManageAll)?;
    }
    // Leave is withdrawn, never deleted (specs/010 constitution III); a single
    // day copied by 0006 keeps its legacy row, which the copy hides (D11).
    if rows.iter().any(|(.., is_leave)| *is_leave) {
        return withdraw_leave(app, user, id, None).await;
    }
    db::query("delete from work_absences where id = $1").bind(id).execute(&app.db).await?;
    app.events.publish(&user.id, UserEvent::Attendance).await;
    Ok(())
}
