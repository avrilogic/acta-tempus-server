//! Leave (specs/010): entitlement by the Bundesurlaubsgesetz, what a day costs,
//! the balance of a year. The caller loads the rows and hands in today.

pub mod balance;
pub mod dates;
pub mod days;
pub mod entitlement;
pub mod format;
pub mod requests;

#[cfg(test)]
pub(crate) mod fixtures {
    use std::collections::HashMap;

    use jiff::civil::Date;

    use super::days::{DayContext, LeaveLike, LeaveStatus, SpecialDayKind, SpecialDayLike};
    use super::entitlement::ContractPeriod;

    pub fn d(key: &str) -> Date {
        key.parse().unwrap()
    }

    pub fn contract(valid_from: &str, leave_days_per_year: impl Into<Option<f64>>) -> ContractPeriod {
        ContractPeriod {
            valid_from: d(valid_from),
            weekly_hours: 40.0,
            leave_days_per_year: leave_days_per_year.into(),
            work_days: None,
            employer: String::new(),
        }
    }

    pub fn at_employer(valid_from: &str, days: f64, employer: &str) -> ContractPeriod {
        ContractPeriod { employer: employer.into(), ..contract(valid_from, days) }
    }

    pub fn exit(valid_from: &str, employer: &str) -> ContractPeriod {
        ContractPeriod { weekly_hours: 0.0, employer: employer.into(), ..contract(valid_from, None) }
    }

    pub fn special(id: &str, kind: SpecialDayKind, from: &str, to: &str, note: &str) -> SpecialDayLike {
        SpecialDayLike {
            id: id.into(),
            user_id: None,
            kind,
            half_day: false,
            date_from: d(from),
            date_to: d(to),
            yearly: false,
            note: note.into(),
        }
    }

    pub fn closure_december() -> SpecialDayLike {
        special("sd-cl", SpecialDayKind::Closure, "2026-12-28", "2026-12-30", "Betriebsurlaub")
    }

    pub fn leave(id: &str, from: &str, to: &str) -> LeaveLike {
        LeaveLike {
            id: id.into(),
            date_from: d(from),
            date_to: d(to),
            half_start: false,
            half_end: false,
            status: LeaveStatus::Approved,
            note: String::new(),
        }
    }

    /// Five days a week, 30 days of leave, no day off.
    pub fn plain_context() -> DayContext {
        DayContext {
            contracts: vec![contract("2020-01-01", 30.0)],
            org_work_days: vec![1, 2, 3, 4, 5],
            ..DayContext::default()
        }
    }

    /// A 2026 December: holidays 25./26.12., 01.01., half days 24./31.12.
    pub fn december_context() -> DayContext {
        let half = |id: &str, day: &str, note: &str| SpecialDayLike {
            half_day: true,
            yearly: true,
            ..special(id, SpecialDayKind::Holiday, day, day, note)
        };
        DayContext {
            special_days: vec![
                half("sd-24", "2020-12-24", "Heiligabend"),
                half("sd-31", "2020-12-31", "Silvester"),
            ],
            imported_holidays: HashMap::from([
                (d("2026-12-25"), "1. Weihnachtstag".to_owned()),
                (d("2026-12-26"), "2. Weihnachtstag".to_owned()),
                (d("2027-01-01"), "Neujahr".to_owned()),
            ]),
            ..plain_context()
        }
    }
}
