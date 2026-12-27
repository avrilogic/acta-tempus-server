//! The leave account (specs/010 US6, phase 5): what is set by hand for a
//! year, the bookings, and the year of one employment after another — what each
//! owed, granted and paid out. The latter feeds the § 6 proposal for a new
//! employer (D10, only from the same organisation) and the leave certificate
//! (§ 6 (2) BUrlG, FR-021).

use acta_accounts::memberships::get_membership;
use acta_platform::db::{self, Executor};
use acta_platform::ids::new_id;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::i18n::Text;
use acta_rules::leave::balance::{AdjustmentKind, AdjustmentLike, YearBalance};
use acta_rules::leave::dates::{add_days, key_of, round2, year_of};
use acta_rules::leave::days::{CostedDay, cost_days};
use acta_rules::leave::entitlement::{PreviousEmployerGrant, compute_entitlement};
use acta_rules::permissions::Ability;
use acta_rules::text;
use futures::try_join;
use jiff::civil::Date;

use crate::leave::{load_balance, load_day_context, load_leave_years};
use crate::leave_requests::person_name;

/// Organisation and person: own data, or another member's with
/// `leave:manage:all` (FR-023).
pub async fn readable_for<'a>(
    app: &App,
    actor: &'a Actor,
    user_id: Option<&'a str>,
) -> Result<(&'a str, &'a str)> {
    let org_id = actor.org()?;
    let target = user_id.unwrap_or(&actor.id);
    if target != actor.id {
        actor.require(Ability::LeaveManageAll)?;
        is_member(app, target, org_id).await?;
    }
    Ok((org_id, target))
}

/// Overrides and adjustments: admins for members, the personal organisation's
/// owner for themselves.
pub async fn manageable_for<'a>(
    app: &App,
    actor: &'a Actor,
    user_id: Option<&'a str>,
) -> Result<(&'a str, &'a str)> {
    let org_id = actor.org()?;
    let target = user_id.unwrap_or(&actor.id);
    if actor.can(Ability::LeaveManageAll) {
        is_member(app, target, org_id).await?;
    } else if !(actor.can(Ability::LeaveManageOwn) && target == actor.id) {
        return Err(Error::forbidden(Text::new(
            "Urlaubskonten pflegt die Verwaltung der Organisation.",
            "Leave accounts are kept by the admins of the organisation.",
        )));
    }
    Ok((org_id, target))
}

async fn is_member(app: &App, user_id: &str, org_id: &str) -> Result<()> {
    get_membership(app, user_id, org_id).await?.map(|_| ()).ok_or_else(|| Error::forbidden(Text::NONE))
}

/// Costed days of one person, at most 400 at a time (`leave.days`, D12).
pub async fn person_days(
    app: &App,
    actor: &Actor,
    user_id: Option<&str>,
    from: Date,
    to: Date,
) -> Result<Vec<CostedDay>> {
    const MAX_DAYS: i64 = 400;
    let (org_id, user_id) = readable_for(app, actor, user_id).await?;
    if to < from {
        return Err(Error::invalid(Text::new(
            "Das Ende liegt vor dem Beginn.",
            "The end is before the start.",
        )));
    }
    if app.zone.start_of(to) - app.zone.start_of(from) >= MAX_DAYS * 86_400_000 {
        return Err(Error::invalid(text!(
            "Höchstens {MAX_DAYS} Tage auf einmal.",
            "{MAX_DAYS} days at a time at most."
        )));
    }
    let person = load_day_context(&app.db, &app.zone, user_id, org_id, from, to).await?;
    Ok(cost_days(from, to, &person.ctx))
}

/// The ledger of `year` as of today.
pub async fn year_balance(app: &App, actor: &Actor, user_id: Option<&str>, year: i32) -> Result<YearBalance> {
    let (org_id, user_id) = readable_for(app, actor, user_id).await?;
    load_balance(&app.db, &app.zone, user_id, org_id, year, app.zone.today()).await
}

/// What is `None` stays; the inner `None` goes back to the computed value or
/// the organisation's.
#[derive(Clone, Copy, Debug, Default)]
pub struct YearChange<'a> {
    pub override_days: Option<Option<f64>>,
    pub override_note: Option<&'a str>,
    pub carry_in: Option<Option<f64>>,
    pub carryover_until: Option<Option<Date>>,
}

pub async fn set_year(
    app: &App,
    actor: &Actor,
    user_id: &str,
    year: i32,
    change: YearChange<'_>,
) -> Result<()> {
    let (org_id, user_id) = manageable_for(app, actor, Some(user_id)).await?;
    db::query(
        "insert into leave_years as y (user_id, org_id, year, override_days, override_note, carry_in,
           carryover_until, updated_by, updated_at)
         values ($1, $2, $3, $4, coalesce($5, ''), $6, $7, $8, $9)
         on conflict (user_id, org_id, year) do update set
           override_days = case when $10 then excluded.override_days else y.override_days end,
           override_note = coalesce($5, y.override_note),
           carry_in = case when $11 then excluded.carry_in else y.carry_in end,
           carryover_until = case when $12 then excluded.carryover_until else y.carryover_until end,
           updated_by = excluded.updated_by, updated_at = excluded.updated_at",
    )
    .bind(user_id)
    .bind(org_id)
    .bind(year)
    .bind(change.override_days.flatten())
    .bind(change.override_note)
    .bind(change.carry_in.flatten())
    .bind(change.carryover_until.flatten().map(|day| day.to_string()))
    .bind(&actor.id)
    .bind(now_ms())
    .bind(change.override_days.is_some())
    .bind(change.carry_in.is_some())
    .bind(change.carryover_until.is_some())
    .execute(&app.db)
    .await?;
    Ok(())
}

/// A booking of a leave year.
#[derive(Clone, Copy, Debug)]
pub struct NewAdjustment<'a> {
    pub year: i32,
    pub kind: AdjustmentKind,
    pub days: f64,
    pub date: Option<Date>,
    pub note: &'a str,
}

/// Returns the id of the new line.
pub async fn add_adjustment(
    app: &App,
    actor: &Actor,
    user_id: &str,
    new: NewAdjustment<'_>,
) -> Result<String> {
    let (org_id, user_id) = manageable_for(app, actor, Some(user_id)).await?;
    if new.date.is_some_and(|day| year_of(day) != new.year) {
        return Err(Error::invalid(Text::new(
            "Das Datum liegt nicht im Urlaubsjahr.",
            "The date is not in the leave year.",
        )));
    }
    insert_adjustment(&app.db, app, org_id, user_id, &actor.id, new).await
}

async fn insert_adjustment(
    db: impl Executor<'_>,
    app: &App,
    org_id: &str,
    user_id: &str,
    created_by: &str,
    new: NewAdjustment<'_>,
) -> Result<String> {
    let id = new_id("ladj");
    db::query(
        "insert into leave_adjustments (id, user_id, org_id, year, kind, days, effective_on, note, created_by,
           created_at)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(&id)
    .bind(user_id)
    .bind(org_id)
    .bind(new.year)
    .bind(new.kind.as_str())
    .bind(new.days)
    .bind(new.date.map(|day| app.zone.midnight_of(day)))
    .bind(new.note)
    .bind(created_by)
    .bind(now_ms())
    .execute(db)
    .await?;
    Ok(id)
}

pub async fn delete_adjustment(app: &App, actor: &Actor, id: &str) -> Result<()> {
    let user_id: Option<String> =
        db::query_scalar("select user_id from leave_adjustments where id = $1 and org_id = $2")
            .bind(id)
            .bind(actor.org()?)
            .fetch_optional(&app.db)
            .await?;
    let user_id = user_id.ok_or_else(|| Error::not_found(Text::NONE))?;
    manageable_for(app, actor, Some(&user_id)).await?;
    db::query("delete from leave_adjustments where id = $1").bind(id).execute(&app.db).await?;
    Ok(())
}

/// One employment within a year.
#[derive(Clone, Debug, PartialEq)]
pub struct EmploymentYear {
    pub start: Date,
    /// Last day; `None` = still employed.
    pub end: Option<Date>,
    pub employer: String,
    /// Days of the year within the employment.
    pub from: Date,
    pub to: Date,
    /// Entitlement of the employment in the year, after § 6.
    pub owed: f64,
    /// Leave and closure days taken or planned within the employment.
    pub granted: f64,
    /// Days paid out (Urlaubsabgeltung), positive.
    pub paid_out: f64,
}

/// The employments of a year and its bookings. Nothing after `until` counts
/// (the § 6 proposal: the day before the new row).
async fn employment_years(
    app: &App,
    user_id: &str,
    org_id: &str,
    year: i32,
    until: Option<Date>,
) -> Result<(Vec<EmploymentYear>, Vec<AdjustmentLike>)> {
    let (year_start, year_end) = (key_of(year, 1, 1), key_of(year, 12, 31));
    let (person, lines) = try_join!(
        load_day_context(&app.db, &app.zone, user_id, org_id, year_start, year_end),
        load_leave_years(&app.db, &app.zone, user_id, org_id),
    )?;
    let mut booked = lines.adjustments;
    booked.retain(|a| a.year == year);
    let grants: Vec<PreviousEmployerGrant> = booked
        .iter()
        .filter(|a| a.kind == AdjustmentKind::PreviousEmployer)
        .map(|a| PreviousEmployerGrant { date: a.date, days: a.days })
        .collect();
    let employments = compute_entitlement(&person.ctx.contracts, year, &grants).employments;
    let days = cost_days(year_start, year_end, &person.ctx);

    let last = employments.len().saturating_sub(1);
    let of_year = employments.into_iter().enumerate().map(|(i, e)| {
        let from = e.start.max(year_start);
        let end = e.end.map_or(year_end, |end| end.min(year_end));
        let to = until.map_or(end, |until| end.min(until));
        let granted = days.iter().filter(|d| from <= d.key && d.key <= to).map(|d| {
            let leave = if d.input.leave_approved() { d.cost.leave } else { 0.0 };
            leave + d.cost.closure
        });
        // A payout belongs to the employment its date falls in; undated, to the last one.
        let paid_out = booked
            .iter()
            .filter(|a| a.kind == AdjustmentKind::Payout)
            .filter(|a| a.date.map_or(i == last, |day| from <= day && day <= to))
            .map(|a| -a.days);
        EmploymentYear {
            start: e.start,
            end: e.end,
            employer: e.employer,
            from,
            to,
            owed: e.owed,
            granted: round2(granted.sum()),
            paid_out: round2(paid_out.sum::<f64>().max(0.0)),
        }
    });
    Ok((of_year.collect(), booked))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub year: i32,
    pub proposed: f64,
    /// What is recorded for the same start already.
    pub recorded: Option<f64>,
    pub employments: Vec<EmploymentYear>,
}

/// Leave granted or paid out in the year of `valid_from` by earlier employments
/// of the same person in the same organisation (D10). Other organisations are
/// never read: there the user types the number from the certificate.
pub async fn propose_previous_employer(
    app: &App,
    actor: &Actor,
    user_id: Option<&str>,
    valid_from: Date,
) -> Result<Proposal> {
    let (org_id, user_id) = manageable_for(app, actor, user_id).await?;
    let year = year_of(valid_from);
    let day_before = add_days(valid_from, -1);
    let (mut employments, booked) = employment_years(app, user_id, org_id, year, Some(day_before)).await?;
    // Earlier employments end at the latest the day before the new row.
    employments.retain(|e| e.start < valid_from && e.from <= day_before);
    let recorded: Vec<f64> = booked
        .iter()
        .filter(|a| a.kind == AdjustmentKind::PreviousEmployer && a.date == Some(valid_from))
        .map(|a| a.days)
        .collect();
    Ok(Proposal {
        year,
        proposed: round2(employments.iter().map(|e| e.granted + e.paid_out).sum()),
        recorded: (!recorded.is_empty()).then(|| round2(recorded.iter().sum())),
        employments,
    })
}

/// The § 6 number of a new employment: replaces what was recorded for the
/// same start, nothing when 0.
pub async fn set_previous_employer(
    app: &App,
    actor: &Actor,
    user_id: Option<&str>,
    valid_from: Date,
    days: f64,
) -> Result<()> {
    let (org_id, user_id) = manageable_for(app, actor, user_id).await?;
    let year = year_of(valid_from);
    let mut tx = app.db.begin().await?;
    db::query(
        "delete from leave_adjustments where user_id = $1 and org_id = $2 and year = $3
           and kind = 'previous_employer' and effective_on = $4",
    )
    .bind(user_id)
    .bind(org_id)
    .bind(year)
    .bind(app.zone.midnight_of(valid_from))
    .execute(&mut *tx)
    .await?;
    if days > 0.0 {
        let kind = AdjustmentKind::PreviousEmployer;
        let new = NewAdjustment { year, kind, days, date: Some(valid_from), note: "" };
        insert_adjustment(&mut *tx, app, org_id, user_id, &actor.id, new).await?;
    }
    tx.commit().await?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Certificate {
    pub year: i32,
    pub person: String,
    pub organization: String,
    /// `None`: not employed in the year.
    pub employment: Option<EmploymentYear>,
    /// All of the year.
    pub employments: Vec<EmploymentYear>,
}

/// The leave certificate of one employment in a year (§ 6 (2) BUrlG, FR-021):
/// the one that began on `start`, else the last.
pub async fn leave_certificate(
    app: &App,
    actor: &Actor,
    user_id: Option<&str>,
    year: i32,
    start: Option<Date>,
) -> Result<Certificate> {
    let (org_id, user_id) = manageable_for(app, actor, user_id).await?;
    let organization = async {
        let name: Option<String> = db::query_scalar("select name from organizations where id = $1")
            .bind(org_id)
            .fetch_optional(&app.db)
            .await?;
        Ok(name.unwrap_or_default())
    };
    let ((employments, _), person, organization) = try_join!(
        employment_years(app, user_id, org_id, year, None),
        person_name(app, user_id),
        organization,
    )?;
    let chosen = start.and_then(|start| employments.iter().find(|e| e.start == start));
    let employment = chosen.or(employments.last()).cloned();
    Ok(Certificate { year, person, organization, employment, employments })
}
