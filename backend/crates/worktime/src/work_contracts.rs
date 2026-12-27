//! Work contracts. Those of a team organisation are kept by its admins, also
//! the own row; in a personal organisation by its owner (specs/010 D9, spec Q3).

use std::ops::RangeInclusive;

use acta_accounts::memberships::get_membership;
use acta_leave::leave::WorkTimeContract;
use acta_platform::db::{self, Executor};
use acta_platform::ids::new_id;
use acta_platform::zone::Zone;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::i18n::Text;
use acta_rules::permissions::Ability;
use jiff::civil::Date;

use crate::{INVALID, check};

/// Per week.
pub(crate) const HOURS: RangeInclusive<f64> = 0.0..=168.0;
/// Per year.
pub(crate) const LEAVE_DAYS: RangeInclusive<f64> = 0.0..=366.0;

const NOT_YOURS: Text = Text::new(
    "Verträge pflegt die Verwaltung der Organisation.",
    "Contracts are managed by the admins of the organisation.",
);

/// The same rule decides who sets a person's recording mode (specs/012 R11).
pub fn may_manage_contract(user: &Actor, target_user_id: &str) -> bool {
    user.can(Ability::AttendanceManageAll) || (user.solo && target_user_id == user.id)
}

pub(crate) fn check_work_days(days: &[i32]) -> Result<()> {
    check(!days.is_empty() && days.iter().all(|d| (1..=7).contains(d)), INVALID)
}

/// ISO weekdays as the tables hold them, each once; `None` for no day at all.
pub(crate) fn work_days_json(days: &[i32]) -> Option<String> {
    let mut days = days.to_vec();
    days.sort_unstable();
    days.dedup();
    serde_json::to_string(&days).ok().filter(|_| !days.is_empty())
}

/// Of one person or of everybody in the organisation, by their first day.
pub(crate) async fn load_contracts(
    app: &App,
    org_id: &str,
    user_id: Option<&str>,
) -> Result<Vec<WorkTimeContract>> {
    Ok(db::query_as(
        "select * from work_time_contracts where org_id = $1 and ($2::text is null or user_id = $2)
         order by valid_from, created_at",
    )
    .bind(org_id)
    .bind(user_id)
    .fetch_all(&app.db)
    .await?)
}

/// The contract that applies today, among rows by their first day.
pub(crate) fn active_contract<'a>(
    app: &App,
    contracts: &'a [WorkTimeContract],
) -> Option<&'a WorkTimeContract> {
    let tomorrow = app.zone.start_of(Zone::next(app.zone.today()));
    contracts.iter().rfind(|c| c.valid_from < tomorrow)
}

/// First contract from today (local midnight).
pub fn contract_valid_from_today(app: &App) -> i64 {
    app.zone.start_of(app.zone.today())
}

/// The first contract of a new account.
pub async fn insert_work_time_contract(
    db: impl Executor<'_>,
    user_id: &str,
    org_id: &str,
    valid_from_ms: i64,
    weekly_hours_target: f64,
    note: &str,
) -> Result<String> {
    let id = new_id("wtc");
    db::query(
        "insert into work_time_contracts
           (id, user_id, org_id, valid_from, weekly_hours_target, note, created_at)
         values ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(&id)
    .bind(user_id)
    .bind(org_id)
    .bind(valid_from_ms)
    .bind(weekly_hours_target)
    .bind(note)
    .bind(now_ms())
    .execute(db)
    .await?;
    Ok(id)
}

pub(crate) struct ContractRow<'a> {
    pub user_id: &'a str,
    pub org_id: &'a str,
    /// Local midnight.
    pub valid_from: i64,
    pub weekly_hours_target: f64,
    pub leave_days_per_year: Option<f64>,
    pub work_days: Option<String>,
}

/// Replaces the row of the same day or adds one. `written` holds note and
/// employer; without it a row that exists keeps its own.
pub(crate) async fn upsert_row(
    app: &App,
    row: &ContractRow<'_>,
    written: Option<(&str, &str)>,
) -> Result<String> {
    let mut tx = app.db.begin().await?;
    let same: Option<String> = db::query_scalar(
        "update work_time_contracts set weekly_hours_target = $4, leave_days_per_year = $5, work_days = $6,
           note = coalesce($7, note), employer = coalesce($8, employer),
           created_at = case when $7 is null then created_at else $9 end
         where id = (select id from work_time_contracts
                     where user_id = $1 and org_id = $2 and valid_from = $3 limit 1)
         returning id",
    )
    .bind(row.user_id)
    .bind(row.org_id)
    .bind(row.valid_from)
    .bind(row.weekly_hours_target)
    .bind(row.leave_days_per_year)
    .bind(&row.work_days)
    .bind(written.map(|w| w.0))
    .bind(written.map(|w| w.1))
    .bind(now_ms())
    .fetch_optional(&mut *tx)
    .await?;
    let id = match same {
        Some(id) => id,
        None => {
            let id = new_id("wtc");
            let (note, employer) = written.unwrap_or_default();
            db::query(
                "insert into work_time_contracts (id, user_id, org_id, valid_from, weekly_hours_target,
                   leave_days_per_year, work_days, note, employer, created_at)
                 values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(&id)
            .bind(row.user_id)
            .bind(row.org_id)
            .bind(row.valid_from)
            .bind(row.weekly_hours_target)
            .bind(row.leave_days_per_year)
            .bind(&row.work_days)
            .bind(note)
            .bind(employer)
            .bind(now_ms())
            .execute(&mut *tx)
            .await?;
            id
        }
    };
    tx.commit().await?;
    Ok(id)
}

#[derive(Clone, Copy, Debug)]
pub struct NewContract<'a> {
    /// `None` = the caller.
    pub user_id: Option<&'a str>,
    pub valid_from: Date,
    pub weekly_hours_target: f64,
    pub note: &'a str,
    pub leave_days_per_year: Option<f64>,
    /// ISO weekdays; empty = the organisation's.
    pub work_days: &'a [i32],
    pub employer: &'a str,
}

pub async fn upsert_contract(app: &App, user: &Actor, c: NewContract<'_>) -> Result<String> {
    check(HOURS.contains(&c.weekly_hours_target), INVALID)?;
    check(c.leave_days_per_year.is_none_or(|d| LEAVE_DAYS.contains(&d)), INVALID)?;
    check(c.work_days.is_empty() || check_work_days(c.work_days).is_ok(), INVALID)?;
    check(c.employer.encode_utf16().count() <= 200, INVALID)?;
    let org_id = user.org()?;
    let user_id = c.user_id.unwrap_or(&user.id);
    if !may_manage_contract(user, user_id) {
        return Err(Error::forbidden(NOT_YOURS));
    }
    if user_id != user.id && get_membership(app, user_id, org_id).await?.is_none() {
        return Err(Error::forbidden(Text::NONE));
    }
    let row = ContractRow {
        user_id,
        org_id,
        valid_from: app.zone.start_of(c.valid_from),
        weekly_hours_target: c.weekly_hours_target,
        leave_days_per_year: c.leave_days_per_year,
        work_days: work_days_json(c.work_days),
    };
    // The employer only matters in a personal organisation (FR-019).
    let employer = if user.solo { c.employer.trim() } else { "" };
    upsert_row(app, &row, Some((c.note, employer))).await
}

pub async fn delete_contract(app: &App, user: &Actor, id: &str) -> Result<()> {
    let found: Option<(String, String)> =
        db::query_as("select user_id, org_id from work_time_contracts where id = $1")
            .bind(id)
            .fetch_optional(&app.db)
            .await?;
    let (user_id, org_id) = found.ok_or_else(|| Error::not_found(Text::NONE))?;
    if user.org_id.as_ref() != Some(&org_id) {
        return Err(Error::forbidden(Text::NONE));
    }
    if !may_manage_contract(user, &user_id) {
        return Err(Error::forbidden(NOT_YOURS));
    }
    db::query("delete from work_time_contracts where id = $1").bind(id).execute(&app.db).await?;
    Ok(())
}

/// By their first day.
pub async fn get_contracts_for_user(app: &App, user: &Actor, user_id: &str) -> Result<Vec<WorkTimeContract>> {
    user.require(Ability::AttendanceReadAll)?;
    load_contracts(app, user.org()?, Some(user_id)).await
}

/// The caller's contracts for the profile.
#[derive(Clone, Debug)]
pub struct OwnContracts {
    pub contracts: Vec<WorkTimeContract>,
    /// Members see their contracts; admins and personal owners keep them (D9).
    pub editable: bool,
    /// Of the contract valid today.
    pub active_weekly_hours: Option<f64>,
}

pub async fn get_own_contracts(app: &App, user: &Actor) -> Result<OwnContracts> {
    let contracts = match &user.org_id {
        Some(org_id) => load_contracts(app, org_id, Some(&user.id)).await?,
        None => vec![],
    };
    Ok(OwnContracts {
        editable: may_manage_contract(user, &user.id),
        active_weekly_hours: active_contract(app, &contracts).map(|c| c.weekly_hours_target),
        contracts,
    })
}
