//! The leave balance of a year as a ledger (specs/010 D5): entitlement (or the
//! year's override) + carry-over + adjustments − leave.

use jiff::civil::Date;

use super::dates::{parse_key, round2, year_of};
use super::days::{CostedDay, LeaveStatus};
use super::entitlement::{ContractPeriod, EntitlementResult, PreviousEmployerGrant, compute_entitlement};
use crate::agent::named;

named! {
    pub enum AdjustmentKind {
        PreviousEmployer = "previous_employer",
        Payout = "payout",
        Correction = "correction",
        Forfeiture = "forfeiture",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AdjustmentLike {
    pub id: String,
    pub year: i32,
    pub kind: AdjustmentKind,
    /// Signed change of the available days; for `PreviousEmployer` the days
    /// granted or paid out by previous employers (positive), deducted from the
    /// employment that `date` falls in (§ 6).
    pub days: f64,
    pub note: String,
    pub date: Option<Date>,
    pub created_by: Option<String>,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeaveYearLike {
    pub year: i32,
    pub override_days: Option<f64>,
    pub override_note: String,
    /// Deadline for the carry-over into this year; `None` = the organisation's.
    /// The column holds text: read it with [`parse_key`].
    pub carryover_until: Option<Date>,
    /// Carry-over set by hand (e.g. the first year in the app); `None` = computed.
    pub carry_in: Option<f64>,
    pub updated_by: Option<String>,
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Override {
    pub days: f64,
    pub note: String,
    pub by: Option<String>,
    pub at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct YearBalance {
    pub year: i32,
    /// `false`: no leave days on any contract and no override, no balance to show.
    pub has_account: bool,
    pub entitlement: EntitlementResult,
    pub r#override: Option<Override>,
    /// Override or computed entitlement after § 6.
    pub entitlement_days: f64,
    pub carry_in: f64,
    pub carry_in_manual: bool,
    /// Deadline of the carry-over; `None` = none.
    pub carry_until: Option<Date>,
    /// Leave up to the deadline that used the carry-over.
    pub carry_used: f64,
    /// Carry-over not used by the deadline (or so far).
    pub carry_left: f64,
    /// The deadline passed with a rest: marked, never removed (spec Q2).
    pub carry_expired: bool,
    pub adjustments: Vec<AdjustmentLike>,
    /// Sum of the adjustments except `PreviousEmployer` (inside the entitlement).
    pub adjustments_total: f64,
    /// Approved leave and closure days up to today.
    pub taken: f64,
    /// Approved leave and closure days after today.
    pub planned: f64,
    /// Requests not decided yet.
    pub requested: f64,
    /// Part of taken + planned from closures.
    pub closure_days: f64,
    pub available: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct BalanceInput<'a> {
    pub year: i32,
    pub contracts: &'a [ContractPeriod],
    /// Costed days of every year from the first tracked one to `year`, in order.
    pub days: &'a [CostedDay],
    pub years: &'a [LeaveYearLike],
    pub adjustments: &'a [AdjustmentLike],
    /// The organisation's `MM-DD`; empty = no deadline.
    pub carryover_until: &'a str,
    pub today_key: Date,
}

impl<'a> BalanceInput<'a> {
    fn row(&self, year: i32) -> Option<&'a LeaveYearLike> {
        self.years.iter().find(|y| y.year == year)
    }
    fn manual_carry(&self, year: i32) -> Option<f64> {
        self.row(year).and_then(|y| y.carry_in)
    }
}

/// The first year whose carry-in is computed from the year before: the app
/// knows nothing about leave before the person recorded any, so the chain
/// starts with the earliest recorded leave, leave-year row or adjustment, and
/// at the latest this year. Before it the carry-in is 0 unless set by hand.
/// Does not look at `input.year`.
pub fn first_tracked_year(input: &BalanceInput) -> i32 {
    let first_leave = input.days.iter().find(|d| d.input.leave.is_some() && d.cost.leave > 0.0);
    first_leave
        .map(|d| year_of(d.key))
        .into_iter()
        .chain(input.years.iter().map(|y| y.year))
        .chain(input.adjustments.iter().map(|a| a.year))
        .fold(year_of(input.today_key), i32::min)
}

fn deadline_for(year: i32, row: Option<&LeaveYearLike>, org_default: &str) -> Option<Date> {
    row.and_then(|r| r.carryover_until).or_else(|| parse_key(&format!("{year}-{org_default}")))
}

fn year_only(input: &BalanceInput, year: i32, carry_in: f64, carry_in_manual: bool) -> YearBalance {
    let row = input.row(year);
    let (previous, booked): (Vec<&AdjustmentLike>, Vec<&AdjustmentLike>) = input
        .adjustments
        .iter()
        .filter(|a| a.year == year)
        .partition(|a| a.kind == AdjustmentKind::PreviousEmployer);
    let grants: Vec<PreviousEmployerGrant> =
        previous.iter().map(|a| PreviousEmployerGrant { date: a.date, days: a.days }).collect();
    let entitlement = compute_entitlement(input.contracts, year, &grants);
    let r#override = row.and_then(|r| {
        Some(Override {
            days: r.override_days?,
            note: r.override_note.clone(),
            by: r.updated_by.clone(),
            at: r.updated_at,
        })
    });
    let entitlement_days = r#override.as_ref().map_or(entitlement.total, |o| o.days);
    let adjustments_total = round2(booked.iter().map(|a| a.days).sum());

    let carry_until = deadline_for(year, row, input.carryover_until);
    let mut taken = 0.0;
    let mut planned = 0.0;
    let mut requested = 0.0;
    let mut closure_days = 0.0;
    let mut used_by_deadline = 0.0;
    for d in input.days.iter().filter(|d| year_of(d.key) == year) {
        let status = d.input.leave.as_ref().map(|l| l.status);
        if status == Some(LeaveStatus::Requested) {
            requested += d.cost.leave;
        }
        let approved = if status == Some(LeaveStatus::Approved) { d.cost.leave } else { 0.0 };
        let used = approved + d.cost.closure;
        closure_days += d.cost.closure;
        if d.key <= input.today_key {
            taken += used;
        } else {
            planned += used;
        }
        if carry_until.is_none_or(|until| d.key <= until) {
            used_by_deadline += used;
        }
    }

    let positive_carry = carry_in.max(0.0);
    let carry_used = round2(positive_carry.min(used_by_deadline));
    let carry_left = round2(positive_carry - carry_used);
    let carry_until = carry_until.filter(|_| carry_in > 0.0);

    YearBalance {
        year,
        has_account: entitlement.has_account || r#override.is_some(),
        entitlement,
        r#override,
        entitlement_days,
        carry_in: round2(carry_in),
        carry_in_manual,
        carry_until,
        carry_used,
        carry_left,
        carry_expired: carry_until.is_some_and(|until| until < input.today_key) && carry_left > 0.0,
        adjustments: input.adjustments.iter().filter(|a| a.year == year).cloned().collect(),
        adjustments_total,
        taken: round2(taken),
        planned: round2(planned),
        requested: round2(requested),
        closure_days: round2(closure_days),
        available: round2(entitlement_days + carry_in + adjustments_total - taken - planned - requested),
    }
}

/// Balance of `input.year`, with the carry-over chained from the first tracked year.
pub fn compute_balance(input: &BalanceInput) -> YearBalance {
    let first = first_tracked_year(input).min(input.year);
    let set = input.manual_carry(first);
    let mut balance = year_only(input, first, set.unwrap_or(0.0), set.is_some());
    for year in first + 1..=input.year {
        let set = input.manual_carry(year);
        // An advance stays visible: a negative rest carries over too (D5). A year
        // without a leave account (no leave days, no override) carries nothing.
        let computed = if balance.has_account { balance.available } else { 0.0 };
        balance = year_only(input, year, set.unwrap_or(computed), set.is_some());
    }
    balance
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leave::days::{AbsenceLike, AbsenceType, DayContext, cost_days};
    use crate::leave::fixtures::*;

    fn input<'a>(ctx: &'a DayContext, days: &'a [CostedDay], year: i32, today: &str) -> BalanceInput<'a> {
        BalanceInput {
            year,
            contracts: &ctx.contracts,
            days,
            years: &[],
            adjustments: &[],
            carryover_until: "03-31",
            today_key: d(today),
        }
    }

    #[test]
    fn r12_a_closure_of_three_days_with_one_day_left_minus_2() {
        let ctx = DayContext { special_days: vec![closure_december()], ..december_context() };
        let days = cost_days(d("2026-01-01"), d("2026-12-31"), &ctx);
        let years = [LeaveYearLike {
            year: 2026,
            override_days: Some(1.0),
            override_note: "Rest 1 Tag".into(),
            ..LeaveYearLike::default()
        }];
        let balance =
            compute_balance(&BalanceInput { years: &years, ..input(&ctx, &days, 2026, "2026-12-01") });
        assert_eq!(balance.entitlement_days, 1.0);
        assert_eq!(balance.closure_days, 3.0);
        assert_eq!(balance.planned, 3.0);
        assert_eq!(balance.available, -2.0);
    }

    #[test]
    fn the_rest_of_last_year_is_used_first_and_keeps_its_deadline() {
        let ctx = DayContext {
            leaves: vec![
                // 27 days in 2026 (Mon 5 Jan … Tue 10 Feb, 5-day weeks): 3 left.
                leave("lv-a", "2026-01-05", "2026-02-10"),
                // Two days in January 2027.
                leave("lv-b", "2027-01-11", "2027-01-12"),
            ],
            ..plain_context()
        };
        let days = cost_days(d("2026-01-01"), d("2027-12-31"), &ctx);
        let y2026 = compute_balance(&input(&ctx, &days, 2026, "2027-02-01"));
        assert_eq!((y2026.taken, y2026.available), (27.0, 3.0));

        let y2027 = compute_balance(&input(&ctx, &days, 2027, "2027-02-01"));
        assert_eq!((y2027.carry_in, y2027.carry_until), (3.0, Some(d("2027-03-31"))));
        assert_eq!((y2027.carry_used, y2027.carry_left, y2027.carry_expired), (2.0, 1.0, false));
        assert_eq!((y2027.taken, y2027.available), (2.0, 31.0));
        // After the deadline the rest is marked, not removed (spec Q2).
        let late = compute_balance(&input(&ctx, &days, 2027, "2027-04-02"));
        assert_eq!((late.carry_left, late.carry_expired, late.available), (1.0, true, 31.0));
        // A booked forfeiture removes it.
        let forfeiture = [AdjustmentLike {
            id: "adj-1".into(),
            year: 2027,
            kind: AdjustmentKind::Forfeiture,
            days: -1.0,
            note: String::new(),
            date: None,
            created_by: None,
            created_at: 0,
        }];
        let forfeited = compute_balance(&BalanceInput {
            adjustments: &forfeiture,
            ..input(&ctx, &days, 2027, "2027-04-02")
        });
        assert_eq!(forfeited.available, 30.0);
    }

    #[test]
    fn a_year_without_leave_days_on_the_contract_carries_nothing_over() {
        let ctx = DayContext {
            contracts: vec![contract("2026-01-01", None), contract("2027-01-01", 30.0)],
            absences: vec![AbsenceLike {
                id: "abs-v".into(),
                date: d("2026-03-02"),
                r#type: AbsenceType::Vacation,
                half_day: false,
                note: String::new(),
            }],
            ..plain_context()
        };
        let days = cost_days(d("2026-01-01"), d("2027-12-31"), &ctx);
        assert!(!compute_balance(&input(&ctx, &days, 2026, "2027-06-01")).has_account);
        let y2027 = compute_balance(&input(&ctx, &days, 2027, "2027-06-01"));
        assert_eq!((y2027.carry_in, y2027.available), (0.0, 30.0));
    }
}
