//! Leave entitlement per person, organisation and calendar year by the
//! Bundesurlaubsgesetz (specs/010 D4, reference cases R1–R11).

use jiff::civil::Date;

use super::dates::{add_days, days_between, days_in_month, key_of, month_period_end, round2};
use crate::agent::named;
use crate::worktime::mode::{Dated, latest_on};

/// One row of the contract timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct ContractPeriod {
    /// First day the row applies.
    pub valid_from: Date,
    /// 0 = left the organisation.
    pub weekly_hours: f64,
    /// Leave days per year for the row's working days; `None` = no leave account.
    pub leave_days_per_year: Option<f64>,
    /// ISO weekdays; `None` = the organisation's.
    pub work_days: Option<Vec<i32>>,
    /// Employer's name (personal organisations); empty in team organisations.
    pub employer: String,
}

impl Dated for ContractPeriod {
    fn valid_from(&self) -> Date {
        self.valid_from
    }
}

/// A run of contract rows with the same employer, from a start to an exit.
#[derive(Clone, Debug, PartialEq)]
pub struct Employment {
    pub start: Date,
    /// Last day; `None` = still employed.
    pub end: Option<Date>,
    pub employer: String,
    pub periods: Vec<ContractPeriod>,
}

/// Leave granted or paid out by previous employers (§ 6 BUrlG), from the ledger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviousEmployerGrant {
    /// A day of the employment the deduction belongs to.
    pub date: Option<Date>,
    pub days: f64,
}

named! {
    pub enum EntitlementRule {
        Full = "full",
        Twelfths = "twelfths",
    }
}

named! {
    pub enum TwelfthsReason {
        JoinedSecondHalf = "joinedSecondHalf",
        LeftBeforeWaiting = "leftBeforeWaiting",
        LeftFirstHalf = "leftFirstHalf",
    }
}

/// Leave days per year valid from `from` to `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate {
    pub from: Date,
    pub to: Date,
    pub days: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EmploymentEntitlement {
    pub start: Date,
    pub end: Option<Date>,
    pub employer: String,
    pub has_account: bool,
    /// Last day of the six months of § 4.
    pub waiting_end: Date,
    pub rule: EntitlementRule,
    pub reason: Option<TwelfthsReason>,
    /// Full months of employment in the year for twelfths, 12 for the full year.
    pub months: i32,
    /// Leave days per year valid within the year, by period.
    pub rates: Vec<Rate>,
    /// Before rounding.
    pub raw: f64,
    /// § 5 (2): a fraction of at least one half was rounded up.
    pub rounded_up: bool,
    pub days: f64,
    /// Deducted under § 6 (at most `days`).
    pub previous_employer: f64,
    /// What this employment owes in the year.
    pub owed: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EntitlementResult {
    pub year: i32,
    pub has_account: bool,
    pub total: f64,
    pub employments: Vec<EmploymentEntitlement>,
}

fn same_employer(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Splits the contract rows into employments: a new one starts at the first
/// row, after an exit (0 hours) and when the employer changes (FR-019).
pub fn employments_of(contracts: &[ContractPeriod]) -> Vec<Employment> {
    let mut sorted: Vec<&ContractPeriod> = contracts.iter().collect();
    sorted.sort_by_key(|c| c.valid_from);
    let mut result: Vec<Employment> = Vec::new();
    for row in sorted {
        let exit = row.weekly_hours == 0.0;
        let mut current = result.last_mut().filter(|e| e.end.is_none());
        if let Some(e) = current.as_deref_mut()
            && (exit || !same_employer(&e.employer, &row.employer))
        {
            e.end = Some(add_days(row.valid_from, -1));
            current = None;
        }
        if exit {
            continue;
        }
        match current {
            Some(e) => e.periods.push(row.clone()),
            None => result.push(Employment {
                start: row.valid_from,
                end: None,
                employer: row.employer.trim().to_owned(),
                periods: vec![row.clone()],
            }),
        }
    }
    result
}

/// `from`…`to` cut where a row begins, each part with the leave days per year
/// of its row; before the first row, the first one counts.
fn segments(employment: &Employment, from: Date, to: Date) -> Vec<Rate> {
    let periods = &employment.periods;
    let mut parts = Vec::new();
    let mut cursor = from;
    while cursor <= to {
        let row = latest_on(periods, cursor).or(periods.first());
        let next = periods.iter().find(|p| p.valid_from > cursor);
        let end = next.map_or(to, |p| to.min(add_days(p.valid_from, -1)));
        let days = row.and_then(|p| p.leave_days_per_year).unwrap_or(0.0);
        parts.push(Rate { from: cursor, to: end, days });
        if end == to {
            break;
        }
        cursor = add_days(end, 1);
    }
    parts
}

/// Leave days per year averaged over `from`…`to` by days (a broken month, R8).
fn average_rate(employment: &Employment, from: Date, to: Date) -> f64 {
    let sum: f64 =
        segments(employment, from, to).iter().map(|s| s.days * f64::from(days_between(s.from, s.to))).sum();
    sum / f64::from(days_between(from, to))
}

fn rates_within(employment: &Employment, from: Date, to: Date) -> Vec<Rate> {
    let mut rates: Vec<Rate> = Vec::new();
    for part in segments(employment, from, to) {
        match rates.last_mut() {
            Some(last) if last.days == part.days => last.to = part.to,
            _ => rates.push(part),
        }
    }
    rates
}

fn entitlement_of(employment: &Employment, year: i32) -> EmploymentEntitlement {
    let year_start = key_of(year, 1, 1);
    let year_end = key_of(year, 12, 31);
    let end = employment.end;
    let waiting_end = month_period_end(employment.start, 6);
    let waiting_met = end.is_none_or(|e| e >= waiting_end);
    let joined = employment.start >= year_start;
    let left = end.is_some_and(|e| e <= year_end);

    // § 5 (1) a–c; otherwise the full year (§ 4).
    let reason = if left && !waiting_met {
        Some(TwelfthsReason::LeftBeforeWaiting)
    } else if joined && waiting_end > year_end {
        Some(TwelfthsReason::JoinedSecondHalf)
    } else if end.is_some_and(|e| e <= key_of(year, 6, 30)) {
        Some(TwelfthsReason::LeftFirstHalf)
    } else {
        None
    };

    let from = employment.start.max(year_start);
    let to = end.map_or(year_end, |e| e.min(year_end));
    // A leave account in this year: a row valid within it has leave days.
    let periods = &employment.periods;
    let has_account = periods.iter().enumerate().any(|(i, p)| {
        let period_start = if i == 0 { from } else { p.valid_from };
        let period_end = periods.get(i + 1).map_or(to, |next| add_days(next.valid_from, -1));
        p.leave_days_per_year.is_some() && period_start <= to && period_end >= from
    });

    let mut raw = 0.0;
    let mut months = 0;
    if reason.is_none() {
        // Each calendar month earns a twelfth of the rate valid in it (BAG 2015).
        for month in 1..=12 {
            let last = key_of(year, month, days_in_month(year, month));
            raw += average_rate(employment, key_of(year, month, 1), last) / 12.0;
        }
        months = 12;
    } else {
        // One twelfth per full month of employment, counted from the start day.
        for k in 0..12 {
            let month_start = if k == 0 { from } else { add_days(month_period_end(from, k), 1) };
            let month_end = month_period_end(from, k + 1);
            if month_end > to {
                break;
            }
            months += 1;
            raw += average_rate(employment, month_start, month_end) / 12.0;
        }
    }

    raw = round2(raw);
    // § 5 (2): only partial entitlements round, and only up.
    let rounded_up = reason.is_some() && raw - raw.floor() >= 0.5;
    let days = match (has_account, rounded_up) {
        (false, _) => 0.0,
        (true, true) => raw.ceil(),
        (true, false) => raw,
    };

    EmploymentEntitlement {
        start: employment.start,
        end,
        employer: employment.employer.clone(),
        has_account,
        waiting_end,
        rule: if reason.is_none() { EntitlementRule::Full } else { EntitlementRule::Twelfths },
        reason,
        months,
        rates: if reason.is_none() {
            rates_within(employment, year_start, year_end)
        } else {
            rates_within(employment, from, to)
        },
        raw,
        rounded_up,
        days,
        previous_employer: 0.0,
        owed: days,
    }
}

/// Entitlement of the year over all employments that touch it. `previous_employer`
/// holds leave granted or paid out elsewhere in the same year; each grant is
/// deducted from the employment its date falls in, at most down to 0 (§ 6, R9–R11).
pub fn compute_entitlement(
    contracts: &[ContractPeriod],
    year: i32,
    previous_employer: &[PreviousEmployerGrant],
) -> EntitlementResult {
    let year_start = key_of(year, 1, 1);
    let year_end = key_of(year, 12, 31);
    let mut list: Vec<EmploymentEntitlement> = employments_of(contracts)
        .iter()
        .filter(|e| e.start <= year_end && e.end.is_none_or(|end| end >= year_start))
        .map(|e| entitlement_of(e, year))
        .collect();

    for grant in previous_employer {
        let of_date = grant.date.and_then(|date| {
            list.iter().position(|e| e.start <= date && e.end.is_none_or(|end| date <= end))
        });
        // Without a matching employment, the last one.
        let Some(target) = of_date.or(list.len().checked_sub(1)).and_then(|i| list.get_mut(i)) else {
            continue;
        };
        let deducted = target.owed.min(grant.days.max(0.0));
        target.previous_employer = round2(target.previous_employer + deducted);
        target.owed = round2(target.owed - deducted);
    }

    EntitlementResult {
        year,
        has_account: list.iter().any(|e| e.has_account),
        total: round2(list.iter().map(|e| e.owed).sum()),
        employments: list,
    }
}

/// Statutory minimum for a full year (§ 3 BUrlG): 24 working days on a six-day
/// week, scaled to the working days per week (FR-006).
pub fn statutory_minimum(work_days_per_week: i32) -> f64 {
    round2(24.0 * f64::from(work_days_per_week) / 6.0)
}

/// Whether a new contract row starts an employment inside a year, so leave
/// granted by previous employers in that year may count against it (§ 6,
/// FR-019/FR-020): it has hours, does not start on 1 January, and is the first
/// row, follows an exit (0 hours) or names another employer than the row before.
pub fn starts_employment_mid_year(contracts: &[ContractPeriod], row: &ContractPeriod) -> bool {
    if row.weekly_hours <= 0.0 || (row.valid_from.month(), row.valid_from.day()) == (1, 1) {
        return false;
    }
    match latest_on(contracts, add_days(row.valid_from, -1)) {
        Some(before) => before.weekly_hours == 0.0 || !same_employer(&before.employer, &row.employer),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leave::fixtures::*;
    use EntitlementRule::{Full, Twelfths};
    use TwelfthsReason::*;

    fn of_2026(contracts: &[ContractPeriod]) -> EntitlementResult {
        compute_entitlement(contracts, 2026, &[])
    }

    fn granted(date: &str, days: f64) -> [PreviousEmployerGrant; 1] {
        [PreviousEmployerGrant { date: Some(d(date)), days }]
    }

    #[test]
    fn r1_employed_all_year_the_full_entitlement() {
        let e = of_2026(&[contract("2020-01-01", 30.0)]);
        assert_eq!(e.total, 30.0);
        assert_eq!((e.employments[0].rule, e.employments[0].reason), (Full, None));
    }

    #[test]
    fn r2_joins_1_may_the_six_months_end_in_the_year_full_year() {
        let e = of_2026(&[contract("2026-05-01", 30.0)]);
        assert_eq!(e.total, 30.0);
        assert_eq!((e.employments[0].rule, e.employments[0].waiting_end), (Full, d("2026-10-31")));
    }

    #[test]
    fn r2b_joins_1_july_the_six_months_end_on_31_december_still_the_full_year() {
        assert_eq!(of_2026(&[contract("2026-07-01", 30.0)]).total, 30.0);
        // One day later the six months reach into the next year: twelfths.
        let late = of_2026(&[contract("2026-07-02", 30.0)]);
        assert_eq!(
            (late.employments[0].rule, late.employments[0].reason),
            (Twelfths, Some(JoinedSecondHalf))
        );
        assert_eq!(late.employments[0].months, 5);
    }

    #[test]
    fn r3_joins_15_august_one_twelfth_per_full_month_4_to_10() {
        let e = of_2026(&[contract("2026-08-15", 30.0)]);
        let first = &e.employments[0];
        assert_eq!((first.rule, first.reason, first.months), (Twelfths, Some(JoinedSecondHalf), 4));
        assert_eq!(e.total, 10.0);
    }

    #[test]
    fn r4_joins_15_november_2_5_days_round_up_to_3() {
        let e = of_2026(&[contract("2026-11-15", 30.0)]);
        let first = &e.employments[0];
        assert_eq!((first.months, first.raw, first.rounded_up), (1, 2.5, true));
        assert_eq!(e.total, 3.0);
    }

    #[test]
    fn fractions_below_one_half_are_kept_exactly_never_rounded_down() {
        // 2 full months of 25 days: 4.1666… → 4.17
        let e = of_2026(&[contract("2026-10-15", 25.0)]);
        assert_eq!(e.employments[0].months, 2);
        assert_eq!(e.total, 4.17);
        assert!(!e.employments[0].rounded_up);
    }

    #[test]
    fn r5_employed_for_years_leaves_30_april_4_twelfths_10() {
        let e = of_2026(&[contract("2020-01-01", 30.0), exit("2026-05-01", "")]);
        let first = &e.employments[0];
        assert_eq!((first.rule, first.reason, first.months), (Twelfths, Some(LeftFirstHalf), 4));
        assert_eq!(first.end, Some(d("2026-04-30")));
        assert_eq!(e.total, 10.0);
    }

    #[test]
    fn r6_employed_for_years_leaves_31_august_the_full_year_stays() {
        let e = of_2026(&[contract("2020-01-01", 30.0), exit("2026-09-01", "")]);
        assert_eq!((e.employments[0].rule, e.employments[0].end), (Full, Some(d("2026-08-31"))));
        assert_eq!(e.total, 30.0);
    }

    #[test]
    fn r7_joins_1_february_leaves_31_may_before_the_six_months_4_twelfths_10() {
        let e = of_2026(&[contract("2026-02-01", 30.0), exit("2026-06-01", "")]);
        let first = &e.employments[0];
        assert_eq!((first.rule, first.reason, first.months), (Twelfths, Some(LeftBeforeWaiting), 4));
        assert_eq!(e.total, 10.0);
    }

    #[test]
    fn r8_30_days_on_five_days_24_on_four_from_1_july_27() {
        let four_days = ContractPeriod {
            work_days: Some(vec![1, 2, 3, 4]),
            weekly_hours: 32.0,
            ..contract("2026-07-01", 24.0)
        };
        let e = of_2026(&[contract("2020-01-01", 30.0), four_days]);
        assert_eq!(e.employments.len(), 1);
        assert_eq!(e.employments[0].rule, Full);
        assert_eq!(
            e.employments[0].rates,
            [
                Rate { from: d("2026-01-01"), to: d("2026-06-30"), days: 30.0 },
                Rate { from: d("2026-07-01"), to: d("2026-12-31"), days: 24.0 },
            ]
        );
        assert_eq!(e.total, 27.0);
    }

    #[test]
    fn a_change_in_the_middle_of_a_month_counts_that_month_by_its_days() {
        // 30 days until 15 April, 36 from 16 April: April earns (15×30 + 15×36)/30/12.
        let e = of_2026(&[contract("2020-01-01", 30.0), contract("2026-04-16", 36.0)]);
        let expected: f64 = (3.0 * 30.0 + (15.0 * 30.0 + 15.0 * 36.0) / 30.0 + 8.0 * 36.0) / 12.0;
        assert_eq!(e.total, (expected * 100.0).round() / 100.0);
    }

    #[test]
    fn r9_employer_a_24_days_until_30_april_b_30_days_from_1_may_8_granted_by_a() {
        let contracts = [at_employer("2020-01-01", 24.0, "A"), at_employer("2026-05-01", 30.0, "B")];
        let e = compute_entitlement(&contracts, 2026, &granted("2026-05-01", 8.0));
        let [a, b] = &e.employments[..] else { panic!("two employments") };
        assert_eq!((a.employer.as_str(), a.end, a.days), ("A", Some(d("2026-04-30")), 8.0));
        assert_eq!(a.reason, Some(LeftFirstHalf));
        assert_eq!((b.employer.as_str(), b.days, b.previous_employer, b.owed), ("B", 30.0, 8.0, 22.0));
        assert_eq!(e.total, 30.0);
    }

    #[test]
    fn r10_employer_a_30_days_until_30_june_b_24_days_from_1_july_15_granted_by_a() {
        let contracts = [at_employer("2020-01-01", 30.0, "A"), at_employer("2026-07-01", 24.0, "B")];
        let e = compute_entitlement(&contracts, 2026, &granted("2026-07-01", 15.0));
        let [a, b] = &e.employments[..] else { panic!("two employments") };
        assert_eq!(a.owed, 15.0);
        assert_eq!((b.rule, b.days, b.previous_employer, b.owed), (Full, 24.0, 15.0, 9.0));
        assert_eq!(e.total, 24.0);
    }

    #[test]
    fn r11_employer_a_granted_the_whole_year_b_owes_nothing_more() {
        let contracts = [at_employer("2020-01-01", 30.0, "A"), at_employer("2026-08-01", 24.0, "B")];
        // 20 taken at A, 10 paid out by A.
        let e = compute_entitlement(&contracts, 2026, &granted("2026-08-01", 30.0));
        let [a, b] = &e.employments[..] else { panic!("two employments") };
        assert_eq!((a.rule, a.owed), (Full, 30.0));
        assert_eq!((b.rule, b.months, b.days, b.previous_employer, b.owed), (Twelfths, 5, 10.0, 10.0, 0.0));
        assert_eq!(e.total, 30.0);
    }

    #[test]
    fn a_new_employment_after_an_exit_or_with_another_employer_not_on_a_change_of_hours() {
        let list = employments_of(&[
            at_employer("2020-01-01", 30.0, "A"),
            ContractPeriod { weekly_hours: 30.0, ..at_employer("2022-01-01", 30.0, "A") },
            at_employer("2023-01-01", 28.0, "B"),
            exit("2024-01-01", "B"),
            at_employer("2025-03-01", 30.0, "B"),
        ]);
        assert_eq!(
            list.iter().map(|e| (e.start, e.end, e.employer.as_str())).collect::<Vec<_>>(),
            [
                (d("2020-01-01"), Some(d("2022-12-31")), "A"),
                (d("2023-01-01"), Some(d("2023-12-31")), "B"),
                (d("2025-03-01"), None, "B"),
            ]
        );
    }

    #[test]
    fn no_leave_days_on_the_contract_no_leave_account() {
        let e = of_2026(&[contract("2020-01-01", None)]);
        assert!(!e.has_account);
        assert_eq!(e.total, 0.0);
    }

    #[test]
    fn statutory_minimum_24_days_on_six_20_on_five_16_on_four_working_days() {
        assert_eq!([6, 5, 4].map(statutory_minimum), [24.0, 20.0, 16.0]);
    }
}
