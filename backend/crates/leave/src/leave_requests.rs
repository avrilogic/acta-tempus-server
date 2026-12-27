//! Recording leave (specs/010 phase 3, US3): the dialog's preview, create, change, withdraw, half a day. Approval
//! (phase 4, D8): in a team organisation with "Urlaub muss genehmigt werden" a
//! member's leave is a request the admins decide; an admin's own goes to
//! another admin and is approved at once when there is none; nobody decides
//! their own (FR-016). Leave in the past is changed by admins only, in a
//! personal organisation by its owner (FR-018). One leave per day: a range that
//! overlaps another is refused; an advisory lock per person keeps two replicas
//! from saving overlapping ranges at the same time.

use std::collections::HashMap;

use acta_accounts::memberships::{get_membership, org_members};
use acta_platform::db::{self, Connection, Executor, FromRow};
use acta_platform::events::UserEvent;
use acta_platform::ids::new_id;
use acta_platform::notifications::{NotifyOptions, notify, org_admin_ids};
use acta_platform::zone::{Midnight, Zone};
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::agent::text::trim;
use acta_rules::i18n::{AppLocale, Text};
use acta_rules::leave::dates::{add_days, days_between, round2, year_of};
use acta_rules::leave::days::{
    AbsenceType, CostedDay, DayContext, DayReason, HolidaySource, LeaveLike, LeaveStatus, cost_days,
};
use acta_rules::leave::format::format_day_month;
use acta_rules::leave::requests::{
    Colleague, LeavePreview, LeaveRange, LeaveRow, Overlap, PreviewClosure, PreviewDay, PreviewReason,
    PreviewYear,
};
use acta_rules::notifications::NotificationType;
use acta_rules::permissions::Ability;
use acta_rules::text;
use futures::try_join;
use jiff::civil::Date;
use serde_json::json;

use crate::leave::{LeaveSwap, leave_status, load_day_context, load_day_contexts, load_leave_accounts};

const MAX_SPAN: i32 = 400;
const PAST: Text = Text::new(
    "Urlaub in der Vergangenheit ändert die Verwaltung deiner Organisation.",
    "Leave in the past is changed by the admins of your organisation.",
);
const STALE: Text = Text::new(
    "Der Urlaub wurde inzwischen geändert. Bitte neu laden.",
    "The leave has been changed in the meantime. Please reload.",
);

/// A row of `leaves`.
#[derive(FromRow)]
struct Row {
    id: String,
    user_id: String,
    date_from: Midnight,
    date_to: Midnight,
    half_start: bool,
    half_end: bool,
    status: String,
    note: String,
    decision_note: String,
    version: i32,
    created_at: i64,
    updated_at: i64,
}

fn map_leave(zone: &Zone, row: Row) -> Result<LeaveRow> {
    Ok(LeaveRow {
        status: leave_status(&row.id, &row.status)?,
        id: row.id,
        user_id: row.user_id,
        range: LeaveRange {
            from: zone.date_of(row.date_from.0),
            to: zone.date_of(row.date_to.0),
            half_start: row.half_start,
            half_end: row.half_end,
        },
        note: row.note,
        decision_note: row.decision_note,
        version: row.version,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

/// Checked and normalised: end not before start, at most 400 days, one half
/// choice for a single day.
pub fn normalize_range(range: LeaveRange) -> Result<LeaveRange> {
    if range.to < range.from {
        return Err(Error::invalid(Text::new(
            "Das Ende liegt vor dem Beginn.",
            "The end is before the start.",
        )));
    }
    if days_between(range.from, range.to) > MAX_SPAN {
        return Err(Error::invalid(text!(
            "Höchstens {MAX_SPAN} Tage auf einmal.",
            "{MAX_SPAN} days at a time at most."
        )));
    }
    Ok(LeaveRange { half_end: range.half_end && range.from != range.to, ..range })
}

/// The days before `today` that a range covers, with their half flags.
pub fn past_part(range: LeaveRange, today: Date) -> Option<LeaveRange> {
    (range.from < today).then(|| LeaveRange {
        to: range.to.min(add_days(today, -1)),
        half_end: range.half_end && range.to < today,
        ..range
    })
}

/// Admins, and the owner of a personal organisation, change leave in the past.
pub fn may_change_past(actor: &Actor, user_id: &str) -> bool {
    actor.can(Ability::LeaveManageAll) || (actor.can(Ability::LeaveManageOwn) && user_id == actor.id)
}

/// Organisation and person: own leave, or another member's with
/// `leave:manage:all` (FR-023).
pub async fn leave_owner<'a>(
    app: &App,
    actor: &'a Actor,
    user_id: Option<&'a str>,
) -> Result<(&'a str, &'a str)> {
    let org_id = actor.org()?;
    let target = user_id.unwrap_or(&actor.id);
    if target != actor.id
        && !(actor.can(Ability::LeaveManageAll) && get_membership(app, target, org_id).await?.is_some())
    {
        return Err(Error::forbidden(Text::new(
            "Urlaub anderer trägt die Verwaltung ein.",
            "Leave of others is entered by the admins.",
        )));
    }
    Ok((org_id, target))
}

async fn load_row(app: &App, actor: &Actor, id: &str) -> Result<LeaveRow> {
    let row: Option<Row> = db::query_as("select * from leaves where id = $1 and org_id = $2")
        .bind(id)
        .bind(actor.org()?)
        .fetch_optional(&app.db)
        .await?;
    let row = row.ok_or_else(|| {
        Error::not_found(Text::new("Den Urlaub gibt es nicht mehr.", "The leave does not exist any more."))
    })?;
    if row.user_id != actor.id {
        actor.require(Ability::LeaveManageAll)?;
    }
    map_leave(&app.zone, row)
}

/// 24.12.
/// Active leave on any day of the range, except `except`, then single days an
/// old release wrote without a copy in `leaves` (D11). `ctx` covers the range.
fn overlapping(ctx: &DayContext, range: LeaveRange, except: Option<&str>) -> Vec<Overlap> {
    let leaves = ctx.leaves.iter().filter(|l| Some(l.id.as_str()) != except).map(|l| Overlap {
        id: l.id.clone(),
        from: l.date_from,
        to: l.date_to,
    });
    let single_days = ctx.absences.iter().filter(|a| a.r#type == AbsenceType::Vacation).map(|a| Overlap {
        id: a.id.clone(),
        from: a.date,
        to: a.date,
    });
    leaves.chain(single_days).filter(|o| o.from <= range.to && range.from <= o.to).collect()
}

fn candidate(range: LeaveRange) -> LeaveLike {
    LeaveLike {
        id: "__candidate".to_owned(),
        date_from: range.from,
        date_to: range.to,
        half_start: range.half_start,
        half_end: range.half_end,
        status: LeaveStatus::Approved,
        note: String::new(),
    }
}

/// The days of the range as if it were leave, with `except` left out.
fn cost_range(ctx: &DayContext, range: LeaveRange, except: Option<&str>) -> Vec<CostedDay> {
    let ctx = LeaveSwap { exclude: except, add: Some(candidate(range)) }.apply(ctx);
    cost_days(range.from, range.to, &ctx)
}

fn range_cost(ctx: &DayContext, range: LeaveRange, except: Option<&str>) -> f64 {
    cost_range(ctx, range, except).iter().map(|d| d.cost.leave).sum()
}

/// Whether leave is approved at once or a request, and who decides it.
#[derive(Clone, Debug, PartialEq)]
pub struct Approval {
    /// `Approved` or `Requested`.
    pub status: LeaveStatus,
    pub approvers: Vec<String>,
}

/// Leave of `target_id` recorded by `actor` (D8). A personal organisation and
/// approval switched off record at once; an admin recording another member's
/// leave decides it with that; an admin's own leave goes to the other admins.
pub async fn approval_for(
    db: impl Executor<'_>,
    actor: &Actor,
    target_id: &str,
    org_id: &str,
) -> Result<Approval> {
    let at_once = Approval { status: LeaveStatus::Approved, approvers: Vec::new() };
    if actor.solo || (target_id != actor.id && actor.can(Ability::LeaveApprove)) {
        return Ok(at_once);
    }
    let approvers: Vec<String> = db::query_scalar(
        "select m.user_id from organizations o join memberships m on m.org_id = o.id
         where o.id = $1 and o.leave_approval and m.role = 'orgadmin' and m.user_id <> $2
         order by m.created_at, m.user_id",
    )
    .bind(org_id)
    .bind(target_id)
    .fetch_all(db)
    .await?;
    Ok(if approvers.is_empty() { at_once } else { Approval { status: LeaveStatus::Requested, approvers } })
}

fn full_name(first: &str, last: &str) -> String {
    trim(&format!("{first} {last}")).to_owned()
}

pub(crate) async fn person_name(app: &App, user_id: &str) -> Result<String> {
    let row: Option<(String, String)> = db::query_as("select first_name, last_name from users where id = $1")
        .bind(user_id)
        .fetch_optional(&app.db)
        .await?;
    Ok(row.map(|(first, last)| full_name(&first, &last)).unwrap_or_default())
}

/// Tells the approvers about a new or changed request (once per version).
async fn announce_request(
    app: &App,
    org_id: &str,
    approvers: &[String],
    leave: (&str, &str, i32),
    range: LeaveRange,
    days: f64,
) -> Result<()> {
    let (id, user_id, version) = leave;
    let data = json!({
        "name": person_name(app, user_id).await?,
        "from": app.zone.start_of(range.from),
        "to": app.zone.start_of(range.to),
        "days": round2(days),
    });
    let options = NotifyOptions {
        org_id: Some(org_id),
        link: Some(&format!("/calendar?view=team&date={}", range.from)),
        dedupe_key: Some(&format!("leave-request:{id}:v{version}")),
    };
    notify(app, approvers, NotificationType::LeaveRequested, data, options).await?;
    Ok(())
}

/// A decided or withdrawn request needs nothing more from the approvers.
async fn close_request_notices(app: &App, leave_id: &str) -> Result<()> {
    db::query(
        "update notifications set read_at = $2 where substr(dedupe_key, 1, length($1::text)) = $1 and read_at is null",
    )
    .bind(format!("leave-request:{leave_id}:"))
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    Ok(())
}

/// Colleagues on leave on days of the range (US5 scenario 6), team
/// organisations only.
async fn colleagues_on_leave(
    app: &App,
    actor: &Actor,
    org_id: &str,
    user_id: &str,
    range: LeaveRange,
) -> Result<Vec<Colleague>> {
    if actor.solo {
        return Ok(Vec::new());
    }
    let rows: Vec<(Midnight, Midnight, String, String)> = db::query_as(
        "select l.date_from, l.date_to, u.first_name, u.last_name
         from leaves l join users u on u.id = l.user_id
         where l.org_id = $1 and l.user_id <> $2 and l.status in ('requested', 'approved')
           and l.date_from <= $4 and l.date_to >= $3
         order by l.date_from, u.first_name, l.id",
    )
    .bind(org_id)
    .bind(user_id)
    .bind(app.zone.midnight_of(range.from))
    .bind(app.zone.midnight_of(range.to))
    .fetch_all(&app.db)
    .await?;
    let colleague = |(from, to, first, last): (Midnight, Midnight, String, String)| Colleague {
        name: full_name(&first, &last),
        from: app.zone.date_of(from.0).max(range.from),
        to: app.zone.date_of(to.0).min(range.to),
    };
    Ok(rows.into_iter().map(colleague).collect())
}

/// Day list, total and balance afterwards for the dialog (FR-009), nothing
/// saved. `id` is the leave being changed.
pub async fn preview_leave(
    app: &App,
    actor: &Actor,
    user_id: Option<&str>,
    range: LeaveRange,
    id: Option<&str>,
) -> Result<LeavePreview> {
    let (org_id, user_id) = leave_owner(app, actor, user_id).await?;
    let range = normalize_range(range)?;
    let today = app.zone.today();
    let person = [user_id.to_owned()];
    let old = async {
        match id {
            Some(id) => load_row(app, actor, id).await.map(Some),
            None => Ok(None),
        }
    };
    let (accounts, approval, colleagues, old) = try_join!(
        load_leave_accounts(
            &app.db,
            &app.zone,
            &person,
            org_id,
            year_of(range.from)..=year_of(range.to),
            today
        ),
        approval_for(&app.db, actor, user_id, org_id),
        colleagues_on_leave(app, actor, org_id, user_id, range),
        old,
    )?;
    let account = accounts.first().ok_or_else(|| Error::fault("no leave account"))?;
    // The whole years of the range, so also its days.
    let ctx = &account.person.ctx;
    let overlaps = overlapping(ctx, range, id);

    let day = |d: CostedDay| {
        let overlap = overlaps.iter().any(|o| o.from <= d.key && d.key <= o.to);
        let reason = match d.cost.reason {
            _ if overlap => PreviewReason::Overlap,
            _ if d.cost.leave > 0.0 => PreviewReason::Leave,
            DayReason::NotEmployed => PreviewReason::NotEmployed,
            DayReason::NonWorkDay => PreviewReason::NonWorkDay,
            DayReason::Sick => PreviewReason::Sick,
            DayReason::Other => PreviewReason::Other,
            DayReason::Closure => PreviewReason::Closure,
            DayReason::Holiday => PreviewReason::Holiday,
            DayReason::Leave | DayReason::Work => PreviewReason::Leave,
        };
        PreviewDay {
            key: d.key,
            cost: if overlap { 0.0 } else { d.cost.leave },
            reason,
            half_leave: (range.half_start && d.key == range.from) || (range.half_end && d.key == range.to),
            holiday: d.input.holiday,
            closure: d.input.closure.map(|c| PreviewClosure { note: c.note, half: c.half }),
        }
    };
    let days: Vec<PreviewDay> = cost_range(ctx, range, id).into_iter().map(day).collect();

    let swap = LeaveSwap { exclude: id, add: Some(candidate(range)) };
    let years = (year_of(range.from)..=year_of(range.to)).map(|year| {
        let balance = account.balance(year, today, &swap);
        PreviewYear {
            year,
            cost: round2(days.iter().filter(|d| year_of(d.key) == year).map(|d| d.cost).sum()),
            has_account: balance.has_account,
            available_after: balance.available,
        }
    });

    Ok(LeavePreview {
        years: years.collect(),
        total: round2(days.iter().map(|d| d.cost).sum()),
        days,
        overlaps,
        past_locked: !may_change_past(actor, user_id)
            && old.and_then(|old| past_part(old.range, today)) != past_part(range, today),
        needs_approval: approval.status == LeaveStatus::Requested,
        colleagues,
    })
}

async fn lock_person(tx: &mut Connection, user_id: &str) -> Result<()> {
    db::lock(tx, &[format!("leave:{user_id}")]).await
}

/// What the range costs; refused where there is leave already or nothing to
/// take. `ctx` was read after [`lock_person`].
fn check_range(ctx: &DayContext, range: LeaveRange, except: Option<&str>) -> Result<f64> {
    if let Some(o) = overlapping(ctx, range, except).first() {
        let when = |locale| match (format_day_month(o.from, locale), format_day_month(o.to, locale)) {
            (from, to) if from == to => from,
            (from, to) => format!("{from}–{to}"),
        };
        return Err(Error::conflict(Text::from((
            format!("Für diese Tage ist schon Urlaub eingetragen ({}).", when(AppLocale::De)),
            format!("There is leave on these days already ({}).", when(AppLocale::En)),
        ))));
    }
    let cost = range_cost(ctx, range, except);
    if cost <= 0.0 {
        return Err(Error::invalid(Text::new(
            "Im Zeitraum liegt kein Urlaubstag.",
            "There is no leave day in this period.",
        )));
    }
    Ok(cost)
}

struct NewLeave<'a> {
    org_id: &'a str,
    user_id: &'a str,
    range: LeaveRange,
    status: LeaveStatus,
    note: &'a str,
    /// Who approved it by recording it.
    decided_by: Option<&'a str>,
    created_by: &'a str,
}

async fn insert_leave(tx: &mut Connection, zone: &Zone, leave: NewLeave<'_>) -> Result<String> {
    let id = new_id("lv");
    let now = now_ms();
    db::query(
        "insert into leaves (id, org_id, user_id, date_from, date_to, half_start, half_end, status, note,
           decided_by, decided_at, created_by, created_at, updated_at, version)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13, 1)",
    )
    .bind(&id)
    .bind(leave.org_id)
    .bind(leave.user_id)
    .bind(zone.midnight_of(leave.range.from))
    .bind(zone.midnight_of(leave.range.to))
    .bind(leave.range.half_start)
    .bind(leave.range.half_end)
    .bind(leave.status.as_str())
    .bind(leave.note)
    .bind(leave.decided_by)
    .bind(leave.decided_by.map(|_| now))
    .bind(leave.created_by)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(id)
}

/// A leave after a write.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub id: String,
    pub version: i32,
    /// The second part, where half a day inside the range split it.
    pub split_id: Option<String>,
    /// `None`: there was nothing to change.
    pub status: Option<LeaveStatus>,
}

/// Records leave for the actor or, by an admin, for `user_id`.
pub async fn create_leave(
    app: &App,
    actor: &Actor,
    user_id: Option<&str>,
    range: LeaveRange,
    note: &str,
) -> Result<Saved> {
    let (org_id, user_id) = leave_owner(app, actor, user_id).await?;
    let range = normalize_range(range)?;
    if !may_change_past(actor, user_id) && past_part(range, app.zone.today()).is_some() {
        return Err(Error::forbidden(PAST));
    }
    let approval = approval_for(&app.db, actor, user_id, org_id).await?;
    let status = approval.status;

    let mut tx = app.db.begin().await?;
    lock_person(&mut tx, user_id).await?;
    let person = load_day_context(&mut *tx, &app.zone, user_id, org_id, range.from, range.to).await?;
    let days = check_range(&person.ctx, range, None)?;
    let leave = NewLeave {
        org_id,
        user_id,
        range,
        status,
        note: trim(note),
        // An admin recording a member's leave decides it with that.
        decided_by: (status == LeaveStatus::Approved && user_id != actor.id).then_some(&actor.id),
        created_by: &actor.id,
    };
    let id = insert_leave(&mut tx, &app.zone, leave).await?;
    tx.commit().await?;

    if status == LeaveStatus::Requested {
        announce_request(app, org_id, &approval.approvers, (&id, user_id, 1), range, days).await?;
    }
    app.events.publish(user_id, UserEvent::Attendance).await;
    Ok(Saved { id, version: 1, split_id: None, status: Some(status) })
}

/// The row's new range and note under the optimistic lock; 409 when stale.
/// `split` becomes a leave of its own, if it costs anything.
async fn write_range(
    app: &App,
    actor: &Actor,
    old: &LeaveRow,
    version: i32,
    range: LeaveRange,
    note: &str,
    split: Option<LeaveRange>,
) -> Result<Saved> {
    let org_id = actor.org()?;
    let user_id = old.user_id.as_str();
    if !matches!(old.status, LeaveStatus::Approved | LeaveStatus::Requested) {
        return Err(Error::conflict(Text::new("Der Urlaub ist zurückgezogen.", "The leave is withdrawn.")));
    }
    // Both parts together.
    let whole = split.map_or(range, |s| LeaveRange { to: s.to, half_end: s.half_end, ..range });
    if !may_change_past(actor, user_id) {
        let today = app.zone.today();
        let same_past = past_part(old.range, today) == past_part(whole, today);
        if !same_past || (split.is_some() && range.to < today) {
            return Err(Error::forbidden(PAST));
        }
    }
    // Approved leave changed by its owner goes back to the approvers (D8).
    let approval = approval_for(&app.db, actor, user_id, org_id).await?;
    let status = if approval.status == LeaveStatus::Requested { approval.status } else { old.status };
    let requested_again = status == LeaveStatus::Requested && old.status == LeaveStatus::Approved;

    let mut tx = app.db.begin().await?;
    lock_person(&mut tx, user_id).await?;
    let ctx = load_day_context(&mut *tx, &app.zone, user_id, org_id, whole.from, whole.to).await?.ctx;
    let days = check_range(&ctx, range, Some(&old.id))?;
    let updated = db::query(
        "update leaves set date_from = $3, date_to = $4, half_start = $5, half_end = $6, note = $7, status = $8,
           decided_by = case when $9 then null else decided_by end,
           decided_at = case when $9 then null else decided_at end,
           decision_note = case when $9 then '' else decision_note end,
           updated_at = $10, version = version + 1
         where id = $1 and version = $2",
    )
    .bind(&old.id)
    .bind(version)
    .bind(app.zone.midnight_of(range.from))
    .bind(app.zone.midnight_of(range.to))
    .bind(range.half_start)
    .bind(range.half_end)
    .bind(note)
    .bind(status.as_str())
    .bind(requested_again)
    .bind(now_ms())
    .execute(&mut *tx)
    .await?;
    if updated == 0 {
        return Err(Error::conflict(STALE));
    }
    let mut split_id = None;
    if let Some(split) = split.filter(|s| range_cost(&ctx, *s, Some(&old.id)) > 0.0) {
        let leave =
            NewLeave { org_id, user_id, range: split, status, note, decided_by: None, created_by: &actor.id };
        split_id = Some(insert_leave(&mut tx, &app.zone, leave).await?);
    }
    tx.commit().await?;

    let version = version + 1;
    if requested_again {
        announce_request(app, org_id, &approval.approvers, (&old.id, user_id, version), range, days).await?;
    }
    app.events.publish(user_id, UserEvent::Attendance).await;
    Ok(Saved { id: old.id.clone(), version, split_id, status: Some(status) })
}

/// Another range; the note stays when it is `None`.
pub async fn update_leave(
    app: &App,
    actor: &Actor,
    id: &str,
    version: i32,
    range: LeaveRange,
    note: Option<&str>,
) -> Result<Saved> {
    let old = load_row(app, actor, id).await?;
    let range = normalize_range(range)?;
    write_range(app, actor, &old, version, range, trim(note.unwrap_or(&old.note)), None).await
}

/// One day of a leave becomes half or whole again (US3 scenario 5). The first
/// or last day switches its flag; a day inside the range splits the leave in
/// two, the first part ending with the half day.
pub async fn set_half_day(
    app: &App,
    actor: &Actor,
    id: &str,
    version: i32,
    day: Date,
    half: bool,
) -> Result<Saved> {
    let old = load_row(app, actor, id).await?;
    let range = old.range;
    if day < range.from || day > range.to {
        return Err(Error::invalid(Text::new(
            "Der Tag liegt nicht im Urlaub.",
            "The day is not within the leave.",
        )));
    }
    let (first, second) = if day == range.from {
        (LeaveRange { half_start: half, ..range }, None)
    } else if day == range.to {
        (LeaveRange { half_end: half, ..range }, None)
    } else if !half {
        return Ok(Saved { version: old.version, id: old.id, split_id: None, status: None });
    } else {
        let next = add_days(day, 1);
        // A single day left after the split keeps its half as the first day's.
        let rest = LeaveRange { from: next, half_start: next == range.to && range.half_end, ..range };
        (LeaveRange { to: day, half_end: true, ..range }, Some(normalize_range(rest)?))
    };
    write_range(app, actor, &old, version, first, &old.note, second).await
}

/// Status `withdrawn`; leave that has begun is shortened instead (FR-018).
/// Without a `version` the one just read counts.
pub async fn withdraw_leave(app: &App, actor: &Actor, id: &str, version: Option<i32>) -> Result<()> {
    let old = load_row(app, actor, id).await?;
    let org_id = actor.org()?;
    if matches!(old.status, LeaveStatus::Withdrawn | LeaveStatus::Declined) {
        return Ok(());
    }
    if !may_change_past(actor, &old.user_id) && past_part(old.range, app.zone.today()).is_some() {
        return Err(Error::forbidden(Text::new(
            "Urlaub, der schon begonnen hat, ändert die Verwaltung deiner Organisation.",
            "Leave that has begun is changed by the admins of your organisation.",
        )));
    }
    let updated = db::query(
        "update leaves set status = 'withdrawn', updated_at = $3, version = version + 1
         where id = $1 and version = $2",
    )
    .bind(&old.id)
    .bind(version.unwrap_or(old.version))
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    if updated == 0 {
        return Err(Error::conflict(STALE));
    }
    if old.status == LeaveStatus::Requested {
        close_request_notices(app, &old.id).await?;
    }
    // Approved future leave given back: the admins plan with it (FR-018).
    if old.status == LeaveStatus::Approved && !actor.solo {
        let mut admins = org_admin_ids(app, org_id, Some(&actor.id)).await?;
        admins.retain(|admin| *admin != old.user_id);
        if !admins.is_empty() {
            let data = json!({
                "name": person_name(app, &old.user_id).await?,
                "from": app.zone.start_of(old.range.from),
                "to": app.zone.start_of(old.range.to),
            });
            let options = NotifyOptions {
                org_id: Some(org_id),
                link: Some(&format!("/calendar?view=team&date={}", old.range.from)),
                dedupe_key: Some(&format!("leave-withdrawn:{}", old.id)),
            };
            notify(app, &admins, NotificationType::LeaveWithdrawn, data, options).await?;
        }
    }
    app.events.publish(&old.user_id, UserEvent::Attendance).await;
    Ok(())
}

/// Approves or declines a request (FR-016): `leave:approve`, never the own,
/// the current version only. The requester hears of it, with the reason of a
/// decline; the other approvers' notices are closed. Returns the new version.
pub async fn decide_leave(
    app: &App,
    actor: &Actor,
    id: &str,
    version: i32,
    approve: bool,
    note: &str,
) -> Result<i32> {
    let org_id = actor.org()?;
    actor.require(Ability::LeaveApprove)?;
    let row: Option<Row> = db::query_as("select * from leaves where id = $1 and org_id = $2")
        .bind(id)
        .bind(org_id)
        .fetch_optional(&app.db)
        .await?;
    let leave = map_leave(
        &app.zone,
        row.ok_or_else(|| {
            Error::not_found(Text::new(
                "Den Antrag gibt es nicht mehr.",
                "The request does not exist any more.",
            ))
        })?,
    )?;
    if leave.user_id == actor.id {
        return Err(Error::forbidden(Text::new(
            "Den eigenen Antrag entscheidet eine andere Person der Verwaltung.",
            "Your own request is decided by another admin.",
        )));
    }
    if leave.status != LeaveStatus::Requested {
        return Err(Error::conflict(Text::new(
            "Der Antrag ist schon entschieden oder zurückgezogen.",
            "The request has been decided or withdrawn already.",
        )));
    }
    let note = trim(note);
    let decision = if approve { LeaveStatus::Approved } else { LeaveStatus::Declined };
    let updated = db::query(
        "update leaves set status = $3, decision_note = $4, decided_by = $5, decided_at = $6, updated_at = $6,
           version = version + 1
         where id = $1 and version = $2",
    )
    .bind(&leave.id)
    .bind(version)
    .bind(decision.as_str())
    .bind(note)
    .bind(&actor.id)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    if updated == 0 {
        return Err(Error::conflict(Text::new(
            "Der Antrag wurde inzwischen geändert. Bitte neu laden.",
            "The request has been changed in the meantime. Please reload.",
        )));
    }
    close_request_notices(app, &leave.id).await?;
    let data = json!({
        "approved": i32::from(approve),
        "admin": full_name(&actor.first_name, &actor.last_name),
        "from": app.zone.start_of(leave.range.from),
        "to": app.zone.start_of(leave.range.to),
        "note": note,
    });
    let version = leave.version + 1;
    let options = NotifyOptions {
        org_id: Some(org_id),
        link: Some(&format!("/calendar?view=month&date={}", leave.range.from)),
        dedupe_key: Some(&format!("leave-decided:{}:v{version}", leave.id)),
    };
    notify(app, std::slice::from_ref(&leave.user_id), NotificationType::LeaveDecided, data, options).await?;
    app.events.publish(&leave.user_id, UserEvent::Attendance).await;
    Ok(version)
}

/// A request with who asks and what it costs.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingRequest {
    pub leave: LeaveRow,
    pub name: String,
    pub days: f64,
}

/// Requests waiting for this approver (dashboard, team view), by start.
pub async fn pending_requests(app: &App, actor: &Actor) -> Result<Vec<PendingRequest>> {
    let Some(org_id) = actor.org_id.as_deref().filter(|_| actor.can(Ability::LeaveApprove)) else {
        return Ok(Vec::new());
    };
    #[derive(FromRow)]
    struct Request {
        #[sqlx(flatten)]
        leave: Row,
        first_name: String,
        last_name: String,
    }
    let rows: Vec<Request> = db::query_as(
        "select l.*, u.first_name, u.last_name from leaves l join users u on u.id = l.user_id
         where l.org_id = $1 and l.status = 'requested' and l.user_id <> $2
         order by l.date_from, l.id",
    )
    .bind(org_id)
    .bind(&actor.id)
    .fetch_all(&app.db)
    .await?;
    let mut requests = Vec::with_capacity(rows.len());
    for row in rows {
        let name = full_name(&row.first_name, &row.last_name);
        requests.push(PendingRequest { leave: map_leave(&app.zone, row.leave)?, name, days: 0.0 });
    }
    // Everybody's days at once, over the time all requests take together.
    let ranges = || requests.iter().map(|r| r.leave.range);
    let (Some(from), Some(to)) = (ranges().map(|r| r.from).min(), ranges().map(|r| r.to).max()) else {
        return Ok(requests);
    };
    let mut people: Vec<String> = requests.iter().map(|r| r.leave.user_id.clone()).collect();
    people.sort_unstable();
    people.dedup();
    let contexts = load_day_contexts(&app.db, &app.zone, &people, org_id, from, to).await?;
    let contexts: HashMap<_, _> = people.iter().zip(contexts).collect();
    for request in &mut requests {
        if let Some(person) = contexts.get(&request.leave.user_id) {
            let leave = &request.leave;
            request.days = round2(range_cost(&person.ctx, leave.range, Some(&leave.id)));
        }
    }
    Ok(requests)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamDayKind {
    Leave,
    Requested,
    Sick,
    Other,
    /// Sick or other, for who may not see the reason.
    Away,
    Closure,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeamDay {
    pub key: Date,
    pub kind: TeamDayKind,
    pub half: bool,
    pub leave_id: Option<String>,
}

/// A day above the team: what everybody has, and how many are away.
#[derive(Clone, Debug, PartialEq)]
pub struct TeamHeaderDay {
    pub key: Date,
    /// Name, half.
    pub holiday: Option<(String, bool)>,
    /// Note, half.
    pub closure: Option<(String, bool)>,
    pub away: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeamMember {
    pub id: String,
    pub name: String,
    pub color: String,
    /// Only those with something on them.
    pub days: Vec<TeamDay>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeamLeave {
    pub header: Vec<TeamHeaderDay>,
    pub members: Vec<TeamMember>,
    pub leaves: Vec<LeaveRow>,
    pub approver: bool,
    pub see_reasons: bool,
}

/// What the team sees of a person's day.
fn team_day(day: CostedDay, see_reasons: bool) -> Option<TeamDay> {
    let CostedDay { key, input, cost } = day;
    let entry = |kind, half, leave_id| Some(TeamDay { key, kind, half, leave_id });
    match (input.absence, input.closure, input.leave) {
        (Some(a), _, _) if cost.absence > 0.0 => {
            let kind = match a.r#type {
                _ if !see_reasons => TeamDayKind::Away,
                AbsenceType::Sick => TeamDayKind::Sick,
                AbsenceType::Other | AbsenceType::Vacation => TeamDayKind::Other,
            };
            entry(kind, a.half, None)
        }
        (_, Some(c), _) if cost.closure > 0.0 => entry(TeamDayKind::Closure, c.half, None),
        (_, _, Some(l)) if cost.leave > 0.0 => {
            let requested = l.status == LeaveStatus::Requested;
            entry(if requested { TeamDayKind::Requested } else { TeamDayKind::Leave }, l.half, Some(l.id))
        }
        _ => None,
    }
}

/// The team's month (FR-017): who is away on which day, leave and requests,
/// holidays and closures above, a count per day. Members see "abwesend"
/// instead of sick or other (US5 scenario 3) and no notes of others.
pub async fn team_leave(app: &App, actor: &Actor, from: Date, to: Date) -> Result<TeamLeave> {
    let org_id = actor.org_id.as_deref().filter(|_| !actor.solo).ok_or_else(|| {
        Error::forbidden(Text::new(
            "Die Teamansicht gibt es in Team-Organisationen.",
            "Only team organisations have the team view.",
        ))
    })?;
    if to < from {
        return Err(Error::invalid(Text::new(
            "Das Ende liegt vor dem Beginn.",
            "The end is before the start.",
        )));
    }
    if days_between(from, to) > 62 {
        return Err(Error::invalid(Text::new(
            "Höchstens zwei Monate auf einmal.",
            "Two months at a time at most.",
        )));
    }
    let see_reasons = actor.can(Ability::AbsencesReadAll);
    let approver = actor.can(Ability::LeaveApprove);
    let people = org_members(app, org_id).await?;

    // The actor's own days first: the line above everybody comes from them.
    let ids: Vec<String> = std::iter::once(&actor.id).chain(people.iter().map(|p| &p.id)).cloned().collect();
    let rows = async {
        let rows: Vec<Row> = db::query_as(
            "select * from leaves where org_id = $1 and status in ('requested', 'approved')
               and date_from <= $3 and date_to >= $2
             order by date_from, id",
        )
        .bind(org_id)
        .bind(app.zone.midnight_of(from))
        .bind(app.zone.midnight_of(to))
        .fetch_all(&app.db)
        .await?;
        Ok(rows)
    };
    let (contexts, rows) = try_join!(load_day_contexts(&app.db, &app.zone, &ids, org_id, from, to), rows)?;
    let mut contexts = contexts.into_iter().map(|person| person.ctx);

    let own = contexts.next().ok_or_else(|| Error::fault("no day context"))?;
    let above = |d: CostedDay| TeamHeaderDay {
        key: d.key,
        holiday: d.input.holiday.filter(|h| h.source != HolidaySource::Person).map(|h| (h.name, h.half)),
        closure: d.input.closure.filter(|c| !c.personal).map(|c| (c.note, c.half)),
        away: 0,
    };
    let mut header: Vec<TeamHeaderDay> = cost_days(from, to, &own).into_iter().map(above).collect();

    let mut members = Vec::with_capacity(people.len());
    for (person, ctx) in people.into_iter().zip(contexts) {
        let mut days = Vec::new();
        // Both lists have every day of the range.
        for (day, above) in cost_days(from, to, &ctx).into_iter().zip(&mut header) {
            let Some(day) = team_day(day, see_reasons) else { continue };
            above.away += i32::from(day.kind != TeamDayKind::Requested);
            days.push(day);
        }
        members.push(TeamMember {
            name: full_name(&person.first_name, &person.last_name),
            id: person.id,
            color: person.color,
            days,
        });
    }

    let mut leaves = rows.into_iter().map(|row| map_leave(&app.zone, row)).collect::<Result<Vec<_>>>()?;
    for leave in leaves.iter_mut().filter(|l| !approver && l.user_id != actor.id) {
        leave.note.clear();
        leave.decision_note.clear();
    }
    Ok(TeamLeave { header, members, leaves, approver, see_reasons })
}

pub async fn get_leave(app: &App, actor: &Actor, id: &str) -> Result<LeaveRow> {
    load_row(app, actor, id).await
}

/// Active leave of a person touching `from`…`to`, by start.
pub async fn list_leaves(
    app: &App,
    actor: &Actor,
    user_id: Option<&str>,
    from: Date,
    to: Date,
    include_declined: bool,
) -> Result<Vec<LeaveRow>> {
    if to < from {
        return Err(Error::invalid(Text::new(
            "Das Ende liegt vor dem Beginn.",
            "The end is before the start.",
        )));
    }
    let (org_id, user_id) = leave_owner(app, actor, user_id).await?;
    let rows: Vec<Row> = db::query_as(
        "select * from leaves where org_id = $1 and user_id = $2
           and (status in ('requested', 'approved') or ($5 and status = 'declined'))
           and date_from <= $4 and date_to >= $3
         order by date_from, id",
    )
    .bind(org_id)
    .bind(user_id)
    .bind(app.zone.midnight_of(from))
    .bind(app.zone.midnight_of(to))
    .bind(include_declined)
    .fetch_all(&app.db)
    .await?;
    rows.into_iter().map(|row| map_leave(&app.zone, row)).collect()
}

/// A company closure that was just recorded.
#[derive(Clone, Copy, Debug)]
pub struct Closure<'a> {
    pub id: &'a str,
    /// `None` = everybody.
    pub user_id: Option<&'a str>,
    pub from: Date,
    pub to: Date,
    pub yearly: bool,
}

/// A closure that leaves a person with a negative balance is still recorded
/// (FR-015); the person and the admins hear of it once per closure, person
/// and year (D6).
pub async fn notify_closure_shortfall(app: &App, org_id: &str, closure: Closure<'_>) -> Result<()> {
    let people: Vec<String> = match closure.user_id {
        Some(id) => vec![id.to_owned()],
        None => org_members(app, org_id).await?.into_iter().map(|p| p.id).collect(),
    };
    let today = app.zone.today();
    let years = if closure.yearly {
        let next = year_of(closure.from).max(year_of(today));
        next..=next
    } else {
        year_of(closure.from)..=year_of(closure.to)
    };
    let (admins, accounts) = try_join!(
        org_admin_ids(app, org_id, None),
        load_leave_accounts(&app.db, &app.zone, &people, org_id, years.clone(), today),
    )?;

    for (person, account) in people.iter().zip(accounts) {
        for year in years.clone() {
            let balance = account.balance(year, today, &LeaveSwap::default());
            if !balance.has_account || balance.available >= 0.0 {
                continue;
            }
            let days = balance.available.abs();
            let dedupe_key = format!("leave-negative:{}:{person}:{year}", closure.id);
            let options =
                NotifyOptions { org_id: Some(org_id), dedupe_key: Some(&dedupe_key), ..Default::default() };
            let calendar = format!("/calendar?view=year&date={year}-01-01");
            notify(
                app,
                std::slice::from_ref(person),
                NotificationType::LeaveNegativeBalance,
                json!({ "year": year, "days": days }),
                NotifyOptions { link: Some(&calendar), ..options },
            )
            .await?;
            let others: Vec<String> = admins.iter().filter(|a| *a != person).cloned().collect();
            if !others.is_empty() {
                notify(
                    app,
                    &others,
                    NotificationType::LeaveMemberNegativeBalance,
                    json!({ "name": person_name(app, person).await?, "year": year, "days": days }),
                    NotifyOptions { link: Some("/settings/users"), ..options },
                )
                .await?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(from: &str, to: &str, half_start: bool, half_end: bool) -> LeaveRange {
        LeaveRange { from: from.parse().unwrap(), to: to.parse().unwrap(), half_start, half_end }
    }

    #[test]
    fn a_range_is_checked_and_a_single_day_has_one_half() {
        let single = normalize_range(range("2026-12-24", "2026-12-24", true, true)).unwrap();
        assert_eq!(single, range("2026-12-24", "2026-12-24", true, false));
        assert!(normalize_range(range("2026-01-01", "2027-02-04", false, false)).is_ok(), "400 days");
        let long = normalize_range(range("2026-01-01", "2027-02-05", false, false)).unwrap_err();
        assert_eq!(long.to_string(), "Höchstens 400 Tage auf einmal.");
        assert!(normalize_range(range("2026-12-24", "2026-12-23", false, false)).is_err());
    }

    #[test]
    fn the_past_ends_yesterday() {
        let today = "2026-12-25".parse().unwrap();
        assert_eq!(past_part(range("2026-12-25", "2026-12-28", true, true), today), None);
        let begun = past_part(range("2026-12-23", "2026-12-28", true, true), today);
        assert_eq!(begun, Some(range("2026-12-23", "2026-12-24", true, false)));
        let over = range("2026-12-21", "2026-12-23", false, true);
        assert_eq!(past_part(over, today), Some(over));
    }
}
