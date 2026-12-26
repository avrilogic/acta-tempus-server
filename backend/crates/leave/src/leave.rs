//! Loads what the leave rules count with (specs/010 D3, D5, D11): the contract timeline, special days, imported
//! holidays, absences and leave of a person in one organisation. Old rows of
//! `work_absences` (own holidays, single days of leave) are read only where no
//! copy with the same id exists, i.e. rows an old release wrote during the
//! rollout.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use acta_platform::db::{self, DbError, Executor, FromRow, Json, Pool};
use acta_platform::holiday_regions::{SpecialDayRow, map_special_day};
use acta_platform::zone::{Midnight, Zone};
use acta_platform::{Error, Result};
use acta_rules::leave::balance::{
    AdjustmentKind, AdjustmentLike, BalanceInput, LeaveYearLike, YearBalance, compute_balance,
};
use acta_rules::leave::dates::{key_of, parse_key, year_of};
use acta_rules::leave::days::{AbsenceLike, AbsenceType, DayContext, LeaveLike, LeaveStatus, cost_days};
use acta_rules::leave::entitlement::ContractPeriod;
use acta_rules::org;
use jiff::civil::Date;
use serde::Deserialize;

/// ISO weekdays of a column that may be empty; also `None` when it is broken.
pub fn parse_work_days(raw: Option<&str>) -> Option<Vec<i32>> {
    serde_json::from_str(raw?).ok()
}

/// A row of `work_time_contracts`; `query_as` reads it from `select *`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(from = "ContractRow")]
pub struct WorkTimeContract {
    pub id: String,
    pub user_id: String,
    pub org_id: String,
    /// Epoch milliseconds of local midnight.
    pub valid_from: i64,
    /// 0 = has left.
    pub weekly_hours_target: f64,
    pub note: String,
    /// `None` = no leave account (specs/010).
    pub leave_days_per_year: Option<f64>,
    /// ISO weekdays; `None` = the organisation's.
    pub work_days: Option<Vec<i32>>,
    /// Personal organisations: another employer starts a new employment.
    pub employer: String,
    pub created_at: i64,
}

#[derive(Deserialize, FromRow)]
struct ContractRow {
    id: String,
    user_id: String,
    org_id: String,
    valid_from: i64,
    weekly_hours_target: f64,
    note: String,
    leave_days_per_year: Option<f64>,
    work_days: Option<String>,
    employer: String,
    created_at: i64,
}

impl From<ContractRow> for WorkTimeContract {
    fn from(row: ContractRow) -> Self {
        WorkTimeContract {
            work_days: parse_work_days(row.work_days.as_deref()),
            id: row.id,
            user_id: row.user_id,
            org_id: row.org_id,
            valid_from: row.valid_from,
            weekly_hours_target: row.weekly_hours_target,
            note: row.note,
            leave_days_per_year: row.leave_days_per_year,
            employer: row.employer,
            created_at: row.created_at,
        }
    }
}

impl<'r, R: db::AnyRow> FromRow<'r, R> for WorkTimeContract
where
    ContractRow: FromRow<'r, R>,
{
    fn from_row(row: &'r R) -> Result<Self, DbError> {
        ContractRow::from_row(row).map(Into::into)
    }
}

pub fn contract_period(zone: &Zone, contract: &WorkTimeContract) -> ContractPeriod {
    ContractPeriod {
        valid_from: zone.date_of(contract.valid_from),
        weekly_hours: contract.weekly_hours_target,
        leave_days_per_year: contract.leave_days_per_year,
        work_days: contract.work_days.clone(),
        employer: contract.employer.clone(),
    }
}

/// Absences of people, and own holidays of the organisation (no `user_id`).
#[derive(Deserialize)]
struct AbsenceJson {
    id: String,
    user_id: Option<String>,
    date: Midnight,
    r#type: String,
    #[serde(deserialize_with = "db::flag")]
    half_day: bool,
    note: String,
}

#[derive(Deserialize)]
struct LeaveJson {
    id: String,
    user_id: String,
    date_from: Midnight,
    date_to: Midnight,
    #[serde(deserialize_with = "db::flag")]
    half_start: bool,
    #[serde(deserialize_with = "db::flag")]
    half_end: bool,
    status: String,
    note: String,
}

#[derive(Deserialize)]
struct HolidayJson {
    date: String,
    name: String,
}

pub(crate) fn leave_status(id: &str, text: &str) -> Result<LeaveStatus> {
    LeaveStatus::parse(text).ok_or_else(|| Error::fault(format!("leave {id}: status {text:?}")))
}

/// What [`cost_days`] needs for one person, with the contracts as stored.
#[derive(Clone, Debug)]
pub struct PersonDays {
    /// The organisation's end of the carry-over, `MM-DD`; empty = none.
    pub carryover_until: String,
    /// By start.
    pub contracts: Vec<WorkTimeContract>,
    pub ctx: DayContext,
}

/// Everything `cost_days` needs for one person from `from` to `to`.
pub async fn load_day_context(
    db: impl Executor<'_>,
    zone: &Zone,
    user_id: &str,
    org_id: &str,
    from: Date,
    to: Date,
) -> Result<PersonDays> {
    let mut people = load_day_contexts(db, zone, &[user_id.to_owned()], org_id, from, to).await?;
    people.pop().ok_or_else(|| Error::fault("no day context"))
}

/// The same for several people, in the order of `user_ids`: one statement,
/// however many they are. Where two regions name a holiday differently, the
/// first by id wins, i.e. the country before its parts.
pub async fn load_day_contexts(
    db: impl Executor<'_>,
    zone: &Zone,
    user_ids: &[String],
    org_id: &str,
    from: Date,
    to: Date,
) -> Result<Vec<PersonDays>> {
    #[derive(FromRow)]
    struct Row {
        work_days: String,
        leave_carryover_until: String,
        contracts: Json<Vec<WorkTimeContract>>,
        special_days: Json<Vec<SpecialDayRow>>,
        absences: Json<Vec<AbsenceJson>>,
        leaves: Json<Vec<LeaveJson>>,
        holidays: Json<Vec<HolidayJson>>,
    }
    let row: Option<Row> = db::query_as(
        "select o.work_days, o.leave_carryover_until,
           (select coalesce(jsonb_agg(jsonb_build_object('id', c.id, 'user_id', c.user_id, 'org_id', c.org_id,
                       'valid_from', c.valid_from, 'weekly_hours_target', c.weekly_hours_target, 'note', c.note,
                       'leave_days_per_year', c.leave_days_per_year, 'work_days', c.work_days,
                       'employer', c.employer, 'created_at', c.created_at)
                     order by c.valid_from, c.created_at), '[]') from work_time_contracts c
            where c.org_id = o.id and c.user_id = any($2)) as contracts,
           (select coalesce(jsonb_agg(jsonb_build_object('id', s.id, 'user_id', s.user_id, 'kind', s.kind,
                       'half_day', s.half_day, 'date_from', s.date_from, 'date_to', s.date_to,
                       'yearly', s.yearly, 'note', s.note)
                     order by s.kind, s.id), '[]') from special_days s
            where s.org_id = o.id and (s.user_id is null or s.user_id = any($2))
              and (s.yearly or (s.date_from <= $4 and s.date_to >= $3))) as special_days,
           (select coalesce(jsonb_agg(jsonb_build_object('id', a.id, 'user_id', a.user_id, 'date', a.date,
                       'type', a.type, 'half_day', a.half_day, 'note', a.note)
                     order by a.date, a.id), '[]') from work_absences a
            where a.org_id = o.id and a.date >= $3 and a.date <= $4 and (
              (a.user_id is null and a.type = 'holiday'
                and not exists (select 1 from special_days s where s.id = a.id))
              or (a.user_id = any($2) and a.type in ('sick', 'other'))
              or (a.user_id = any($2) and a.type = 'vacation'
                and not exists (select 1 from leaves l where l.id = a.id)))) as absences,
           (select coalesce(jsonb_agg(jsonb_build_object('id', l.id, 'user_id', l.user_id,
                       'date_from', l.date_from, 'date_to', l.date_to, 'half_start', l.half_start,
                       'half_end', l.half_end, 'status', l.status, 'note', l.note)
                     order by l.date_from, l.id), '[]') from leaves l
            where l.org_id = o.id and l.user_id = any($2) and l.status in ('requested', 'approved')
              and l.date_from <= $4 and l.date_to >= $3) as leaves,
           (select coalesce(jsonb_agg(jsonb_build_object('date', i.date, 'name', i.name)
                     order by i.date, i.region_id, i.name), '[]')
            from imported_holidays i join org_holiday_regions r on r.region_id = i.region_id
            where r.org_id = o.id and i.date >= $5 and i.date <= $6) as holidays
         from organizations o where o.id = $1",
    )
    .bind(org_id)
    .bind(user_ids)
    .bind(zone.midnight_of(from))
    .bind(zone.midnight_of(to))
    .bind(from.to_string())
    .bind(to.to_string())
    .fetch_optional(db)
    .await?;
    let row = row.ok_or_else(|| Error::fault(format!("organisation {org_id} not found")))?;

    let mut special_days = Vec::new();
    for s in row.special_days.0 {
        special_days.push(map_special_day(zone, s)?);
    }
    let mut absences: HashMap<String, Vec<AbsenceLike>> = HashMap::new();
    for a in row.absences.0 {
        let Some(user_id) = a.user_id else {
            special_days.push(map_special_day(
                zone,
                SpecialDayRow {
                    id: a.id,
                    user_id: None,
                    kind: a.r#type,
                    half_day: a.half_day,
                    date_from: a.date,
                    date_to: a.date,
                    yearly: false,
                    note: a.note,
                },
            )?);
            continue;
        };
        let Some(r#type) = AbsenceType::parse(&a.r#type) else { continue };
        absences.entry(user_id).or_default().push(AbsenceLike {
            id: a.id,
            date: zone.date_of(a.date.0),
            r#type,
            half_day: a.half_day,
            note: a.note,
        });
    }
    let mut leaves: HashMap<String, Vec<LeaveLike>> = HashMap::new();
    for l in row.leaves.0 {
        leaves.entry(l.user_id).or_default().push(LeaveLike {
            status: leave_status(&l.id, &l.status)?,
            id: l.id,
            date_from: zone.date_of(l.date_from.0),
            date_to: zone.date_of(l.date_to.0),
            half_start: l.half_start,
            half_end: l.half_end,
            note: l.note,
        });
    }
    let mut contracts: HashMap<String, Vec<WorkTimeContract>> = HashMap::new();
    for c in row.contracts.0 {
        contracts.entry(c.user_id.clone()).or_default().push(c);
    }
    let mut imported_holidays: HashMap<Date, String> = HashMap::new();
    for h in row.holidays.0 {
        if let Some(day) = parse_key(&h.date) {
            imported_holidays.entry(day).or_insert(h.name);
        }
    }
    let org_work_days = org::parse_work_days(&row.work_days);

    let person = |user_id: &String| {
        let contracts = contracts.get(user_id).cloned().unwrap_or_default();
        let theirs = special_days.iter().filter(|s| s.user_id.as_ref().is_none_or(|id| id == user_id));
        PersonDays {
            carryover_until: row.leave_carryover_until.clone(),
            ctx: DayContext {
                user_id: Some(user_id.clone()),
                contracts: contracts.iter().map(|c| contract_period(zone, c)).collect(),
                org_work_days: org_work_days.clone(),
                special_days: theirs.cloned().collect(),
                imported_holidays: imported_holidays.clone(),
                absences: absences.get(user_id).cloned().unwrap_or_default(),
                leaves: leaves.get(user_id).cloned().unwrap_or_default(),
            },
            contracts,
        }
    };
    Ok(user_ids.iter().map(person).collect())
}

/// The lines of a leave account over all years.
#[derive(Clone, Debug, Default)]
pub struct LeaveYears {
    pub years: Vec<LeaveYearLike>,
    pub adjustments: Vec<AdjustmentLike>,
    /// Year of the earliest leave, also a single day from before ranges.
    pub first_leave: Option<i32>,
}

pub(crate) async fn load_leave_years(
    db: impl Executor<'_>,
    zone: &Zone,
    user_id: &str,
    org_id: &str,
) -> Result<LeaveYears> {
    Ok(load_leave_years_of(db, zone, &[user_id.to_owned()], org_id).await?.pop().unwrap_or_default())
}

/// In the order of `user_ids`.
async fn load_leave_years_of(
    db: impl Executor<'_>,
    zone: &Zone,
    user_ids: &[String],
    org_id: &str,
) -> Result<Vec<LeaveYears>> {
    #[derive(Deserialize)]
    struct YearJson {
        year: i32,
        override_days: Option<f64>,
        override_note: String,
        carry_in: Option<f64>,
        carryover_until: Option<String>,
        updated_by: Option<String>,
        updated_at: i64,
    }
    #[derive(Deserialize)]
    struct AdjustmentJson {
        id: String,
        year: i32,
        kind: String,
        days: f64,
        effective_on: Option<Midnight>,
        note: String,
        created_by: Option<String>,
        created_at: i64,
    }
    #[derive(FromRow)]
    struct Row {
        years: Json<Vec<YearJson>>,
        adjustments: Json<Vec<AdjustmentJson>>,
        first_leave: Option<Midnight>,
    }
    let rows: Vec<Row> = db::query_as(
        "select
           (select coalesce(jsonb_agg(jsonb_build_object('year', y.year, 'override_days', y.override_days,
                       'override_note', y.override_note, 'carry_in', y.carry_in,
                       'carryover_until', y.carryover_until, 'updated_by', y.updated_by,
                       'updated_at', y.updated_at) order by y.year), '[]') from leave_years y
            where y.user_id = u.id and y.org_id = $1) as years,
           (select coalesce(jsonb_agg(jsonb_build_object('id', a.id, 'year', a.year, 'kind', a.kind,
                       'days', a.days, 'effective_on', a.effective_on, 'note', a.note,
                       'created_by', a.created_by, 'created_at', a.created_at)
                     order by a.year, a.created_at), '[]') from leave_adjustments a
            where a.user_id = u.id and a.org_id = $1) as adjustments,
           (select min(first.day) from (
              select l.date_from as day from leaves l
              where l.org_id = $1 and l.user_id = u.id and l.status in ('requested', 'approved')
              union all
              select w.date from work_absences w
              where w.org_id = $1 and w.user_id = u.id and w.type = 'vacation') first) as first_leave
         from unnest($2::text[]) with ordinality u (id, position) order by u.position",
    )
    .bind(org_id)
    .bind(user_ids)
    .fetch_all(db)
    .await?;
    let year = |y: YearJson| LeaveYearLike {
        year: y.year,
        override_days: y.override_days,
        override_note: y.override_note,
        carryover_until: y.carryover_until.as_deref().and_then(parse_key),
        carry_in: y.carry_in,
        updated_by: y.updated_by,
        updated_at: Some(y.updated_at),
    };
    let adjustment = |a: AdjustmentJson| {
        let kind = AdjustmentKind::parse(&a.kind)
            .ok_or_else(|| Error::fault(format!("leave adjustment {}: kind {:?}", a.id, a.kind)))?;
        Ok(AdjustmentLike {
            id: a.id,
            year: a.year,
            kind,
            days: a.days,
            note: a.note,
            date: a.effective_on.map(|day| zone.date_of(day.0)),
            created_by: a.created_by,
            created_at: a.created_at,
        })
    };
    let person = |row: Row| {
        Ok(LeaveYears {
            years: row.years.0.into_iter().map(year).collect(),
            adjustments: row.adjustments.0.into_iter().map(adjustment).collect::<Result<_>>()?,
            first_leave: row.first_leave.map(|day| year_of(zone.date_of(day.0))),
        })
    };
    rows.into_iter().map(person).collect()
}

/// Leave as it would be after a change: without the row being edited, with
/// the range of the leave dialog (`leave.preview`, "danach verfügbar").
#[derive(Clone, Debug, Default)]
pub struct LeaveSwap<'a> {
    pub exclude: Option<&'a str>,
    pub add: Option<LeaveLike>,
}

impl LeaveSwap<'_> {
    pub fn apply(&self, ctx: &DayContext) -> DayContext {
        let others = ctx.leaves.iter().filter(|l| Some(l.id.as_str()) != self.exclude).cloned();
        DayContext { leaves: self.add.clone().into_iter().chain(others).collect(), ..ctx.clone() }
    }
}

/// A person's leave account: with it the balance of any of the years it was
/// loaded for.
#[derive(Clone, Debug)]
pub struct LeaveAccount {
    pub person: PersonDays,
    pub lines: LeaveYears,
}

/// The carry-over chain never looks back further than this.
const MAX_YEARS_BACK: i32 = 15;

/// Where the chain of carry-overs into `year` begins.
fn start_year(lines: &LeaveYears, year: i32, today: Date) -> i32 {
    let recorded = lines.years.iter().map(|y| y.year).chain(lines.adjustments.iter().map(|a| a.year));
    let first = recorded.chain(lines.first_leave).fold(year.min(year_of(today)), i32::min);
    first.max(year - MAX_YEARS_BACK)
}

/// The accounts of several people, in the order of `user_ids`, for the
/// balances of `years`. Two statements, however many people and years.
pub async fn load_leave_accounts(
    db: &Pool,
    zone: &Zone,
    user_ids: &[String],
    org_id: &str,
    years: RangeInclusive<i32>,
    today: Date,
) -> Result<Vec<LeaveAccount>> {
    let lines = load_leave_years_of(db, zone, user_ids, org_id).await?;
    let first = lines.iter().map(|l| start_year(l, *years.start(), today)).min();
    let from = key_of(first.unwrap_or(*years.start()), 1, 1);
    let to = key_of(*years.end(), 12, 31);
    let people = load_day_contexts(db, zone, user_ids, org_id, from, to).await?;
    Ok(people.into_iter().zip(lines).map(|(person, lines)| LeaveAccount { person, lines }).collect())
}

impl LeaveAccount {
    /// The ledger of `year` (`leave.balance`, FR-007).
    pub fn balance(&self, year: i32, today: Date, swap: &LeaveSwap<'_>) -> YearBalance {
        let ctx = swap.apply(&self.person.ctx);
        let from = key_of(start_year(&self.lines, year, today), 1, 1);
        compute_balance(&BalanceInput {
            year,
            contracts: &ctx.contracts,
            days: &cost_days(from, key_of(year, 12, 31), &ctx),
            years: &self.lines.years,
            adjustments: &self.lines.adjustments,
            carryover_until: &self.person.carryover_until,
            today_key: today,
        })
    }
}

/// The ledger of `year` for one person, as of `today`.
pub async fn load_balance(
    db: &Pool,
    zone: &Zone,
    user_id: &str,
    org_id: &str,
    year: i32,
    today: Date,
) -> Result<YearBalance> {
    let accounts = load_leave_accounts(db, zone, &[user_id.to_owned()], org_id, year..=year, today).await?;
    let account = accounts.first().ok_or_else(|| Error::fault("no leave account"))?;
    Ok(account.balance(year, today, &LeaveSwap::default()))
}
