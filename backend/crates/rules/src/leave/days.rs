//! What one calendar day costs a person (specs/010 D3): the share of the day
//! that is a working day, and how much of it holidays, sickness, closures and
//! leave take. The leave dialog, the balance, the calendar and the attendance
//! day all count with it.

use std::collections::HashMap;

use jiff::civil::Date;

use super::dates::{iso_weekday, year_of};
use super::entitlement::ContractPeriod;
use crate::agent::named;
use crate::worktime::mode::latest_on;

named! {
    pub enum SpecialDayKind {
        Holiday = "holiday",
        Closure = "closure",
    }
}

/// A special day of the organisation or of one person (D7).
#[derive(Clone, Debug, PartialEq)]
pub struct SpecialDayLike {
    pub id: String,
    /// `None` = everyone in the organisation.
    pub user_id: Option<String>,
    pub kind: SpecialDayKind,
    pub half_day: bool,
    pub date_from: Date,
    pub date_to: Date,
    /// The single date repeats every year from its own year on.
    pub yearly: bool,
    pub note: String,
}

named! {
    pub enum LeaveStatus {
        Requested = "requested",
        Approved = "approved",
        Declined = "declined",
        Withdrawn = "withdrawn",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LeaveLike {
    pub id: String,
    pub date_from: Date,
    pub date_to: Date,
    pub half_start: bool,
    pub half_end: bool,
    pub status: LeaveStatus,
    pub note: String,
}

named! {
    /// `work_absences.type` of a person; `Vacation` is leave from before ranges (D11).
    pub enum AbsenceType {
        Sick = "sick",
        Other = "other",
        Vacation = "vacation",
    }
}

/// A single-day absence.
#[derive(Clone, Debug, PartialEq)]
pub struct AbsenceLike {
    pub id: String,
    pub date: Date,
    pub r#type: AbsenceType,
    pub half_day: bool,
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DayContext {
    /// The person the days are for; selects person-specific special days.
    pub user_id: Option<String>,
    pub contracts: Vec<ContractPeriod>,
    pub org_work_days: Vec<i32>,
    pub special_days: Vec<SpecialDayLike>,
    /// Imported public holidays by day.
    pub imported_holidays: HashMap<Date, String>,
    pub absences: Vec<AbsenceLike>,
    pub leaves: Vec<LeaveLike>,
}

named! {
    pub enum HolidaySource {
        Imported = "imported",
        Organization = "organization",
        Person = "person",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayHoliday {
    pub half: bool,
    pub name: String,
    pub source: HolidaySource,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayClosure {
    pub id: String,
    pub half: bool,
    pub note: String,
    pub personal: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayAbsence {
    pub id: String,
    /// `Sick` or `Other`; old leave is in [`DayInput::leave`].
    pub r#type: AbsenceType,
    pub half: bool,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayLeave {
    pub id: String,
    pub half: bool,
    /// `Requested` or `Approved`.
    pub status: LeaveStatus,
    pub note: String,
    /// A single-day row of `work_absences` (D11).
    pub legacy: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DayInput {
    pub employed: bool,
    pub work_day: bool,
    pub holiday: Option<DayHoliday>,
    pub closure: Option<DayClosure>,
    pub absence: Option<DayAbsence>,
    pub leave: Option<DayLeave>,
}

impl DayInput {
    /// A request not decided yet covers nothing.
    pub fn leave_approved(&self) -> bool {
        self.leave.as_ref().is_some_and(|l| l.status == LeaveStatus::Approved)
    }
}

named! {
    pub enum DayReason {
        NotEmployed = "notEmployed",
        NonWorkDay = "nonWorkDay",
        Holiday = "holiday",
        Sick = "sick",
        Other = "other",
        Closure = "closure",
        Leave = "leave",
        Work = "work",
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DayCost {
    /// Share of the day that is to be worked: 1, ½ (half holiday) or 0.
    pub capacity: f64,
    /// Share taken by a holiday on a working day.
    pub holiday: f64,
    /// Share taken by sickness or another absence.
    pub absence: f64,
    pub closure: f64,
    pub leave: f64,
    pub reason: DayReason,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CostedDay {
    pub key: Date,
    pub input: DayInput,
    pub cost: DayCost,
}

/// Whether a special day falls on `key`.
pub fn special_day_on(day: &SpecialDayLike, key: Date) -> bool {
    if day.yearly {
        let from = day.date_from;
        return (key.month(), key.day()) == (from.month(), from.day()) && year_of(key) >= year_of(from);
    }
    day.date_from <= key && key <= day.date_to
}

pub fn day_input(key: Date, ctx: &DayContext) -> DayInput {
    let contract = latest_on(&ctx.contracts, key);
    let work_days = contract.and_then(|c| c.work_days.as_ref()).unwrap_or(&ctx.org_work_days);

    // Person-specific special days win over the organisation's (FR-013).
    let special = |kind: SpecialDayKind| {
        ctx.special_days
            .iter()
            .filter(|s| s.kind == kind && (s.user_id.is_none() || s.user_id == ctx.user_id))
            .filter(|s| special_day_on(s, key))
            .min_by_key(|s| s.user_id.is_none())
    };
    let holiday = match special(SpecialDayKind::Holiday) {
        Some(s) => Some(DayHoliday {
            half: s.half_day,
            name: s.note.clone(),
            source: if s.user_id.is_some() { HolidaySource::Person } else { HolidaySource::Organization },
        }),
        None => ctx.imported_holidays.get(&key).filter(|name| !name.is_empty()).map(|name| DayHoliday {
            half: false,
            name: name.clone(),
            source: HolidaySource::Imported,
        }),
    };
    let closure = special(SpecialDayKind::Closure).map(|s| DayClosure {
        id: s.id.clone(),
        half: s.half_day,
        note: s.note.clone(),
        personal: s.user_id.is_some(),
    });

    let stored = |vacation: bool| {
        ctx.absences.iter().find(|a| a.date == key && (a.r#type == AbsenceType::Vacation) == vacation)
    };
    let absence = stored(false).map(|a| DayAbsence {
        id: a.id.clone(),
        r#type: a.r#type,
        half: a.half_day,
        note: a.note.clone(),
    });
    let range = ctx.leaves.iter().find(|l| {
        matches!(l.status, LeaveStatus::Approved | LeaveStatus::Requested)
            && l.date_from <= key
            && key <= l.date_to
    });
    let leave = match range {
        Some(l) => Some(DayLeave {
            id: l.id.clone(),
            half: (l.half_start && key == l.date_from) || (l.half_end && key == l.date_to),
            status: l.status,
            note: l.note.clone(),
            legacy: false,
        }),
        None => stored(true).map(|a| DayLeave {
            id: a.id.clone(),
            half: a.half_day,
            status: LeaveStatus::Approved,
            note: a.note.clone(),
            legacy: true,
        }),
    };

    DayInput {
        employed: contract.is_some_and(|c| c.weekly_hours > 0.0),
        work_day: work_days.contains(&iso_weekday(key)),
        holiday,
        closure,
        absence,
        leave,
    }
}

/// The day's shares: holidays reduce what is to be worked; sickness takes the
/// rest first (§ 9 BUrlG), then a closure, then leave — so leave already
/// planned on a closure day is not counted twice (D3, D6).
pub fn day_cost(input: &DayInput) -> DayCost {
    let nothing =
        |reason| DayCost { capacity: 0.0, holiday: 0.0, absence: 0.0, closure: 0.0, leave: 0.0, reason };
    if !input.employed {
        return nothing(DayReason::NotEmployed);
    }
    if !input.work_day {
        return nothing(DayReason::NonWorkDay);
    }

    let holiday = input.holiday.as_ref().map_or(0.0, |h| if h.half { 0.5 } else { 1.0 });
    let capacity = 1.0 - holiday;
    let mut rest: f64 = capacity;
    let mut take = |half: Option<bool>| {
        let share = match half {
            None => 0.0,
            Some(true) => rest.min(0.5),
            Some(false) => rest,
        };
        rest -= share;
        share
    };
    let absence = take(input.absence.as_ref().map(|a| a.half));
    let closure = take(input.closure.as_ref().map(|c| c.half));
    let leave = take(input.leave.as_ref().map(|l| l.half));

    let reason = match &input.absence {
        Some(a) if absence > 0.0 && a.r#type == AbsenceType::Sick => DayReason::Sick,
        Some(_) if absence > 0.0 => DayReason::Other,
        _ if closure > 0.0 => DayReason::Closure,
        _ if leave > 0.0 => DayReason::Leave,
        _ if capacity == 0.0 => DayReason::Holiday,
        _ => DayReason::Work,
    };
    DayCost { capacity, holiday, absence, closure, leave, reason }
}

/// Every day from `from` to `to` (both included) with its cost.
pub fn cost_days(from: Date, to: Date, ctx: &DayContext) -> Vec<CostedDay> {
    std::iter::successors(Some(from), |day| day.tomorrow().ok())
        .take_while(|&key| key <= to)
        .map(|key| {
            let input = day_input(key, ctx);
            CostedDay { key, cost: day_cost(&input), input }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leave::fixtures::*;

    fn total(days: &[CostedDay]) -> f64 {
        days.iter().map(|day| day.cost.leave).sum()
    }

    #[test]
    fn r13_leave_21_12_to_01_01_with_half_days_and_holidays_costs_7() {
        let ctx =
            DayContext { leaves: vec![leave("lv-1", "2026-12-21", "2027-01-01")], ..december_context() };
        let days = cost_days(d("2026-12-21"), d("2027-01-01"), &ctx);
        let by = |key: &str| days.iter().find(|day| day.key == d(key)).unwrap().cost;
        assert_eq!((by("2026-12-21").leave, by("2026-12-21").reason), (1.0, DayReason::Leave));
        assert_eq!((by("2026-12-24").capacity, by("2026-12-24").leave), (0.5, 0.5));
        assert_eq!((by("2026-12-25").leave, by("2026-12-25").reason), (0.0, DayReason::Holiday));
        assert_eq!((by("2026-12-26").leave, by("2026-12-26").reason), (0.0, DayReason::NonWorkDay));
        assert_eq!(by("2026-12-31").leave, 0.5);
        assert_eq!((by("2027-01-01").leave, by("2027-01-01").reason), (0.0, DayReason::Holiday));
        assert_eq!(total(&days), 7.0);
    }

    #[test]
    fn half_first_and_last_day_and_half_leave_on_a_half_day_costs_a_half() {
        let half =
            LeaveLike { half_start: true, half_end: true, ..leave("lv-2", "2026-12-22", "2026-12-24") };
        let ctx = DayContext { leaves: vec![half], ..december_context() };
        let days = cost_days(d("2026-12-22"), d("2026-12-24"), &ctx);
        assert_eq!(days.iter().map(|day| day.cost.leave).collect::<Vec<_>>(), [0.5, 1.0, 0.5]);
    }

    #[test]
    fn r14_ten_days_of_leave_three_of_them_sick_with_a_certificate_cost_7() {
        let sick = |date: &str| AbsenceLike {
            id: format!("abs-{date}"),
            date: d(date),
            r#type: AbsenceType::Sick,
            half_day: false,
            note: String::new(),
        };
        let ctx = DayContext {
            leaves: vec![leave("lv-3", "2026-03-02", "2026-03-13")],
            absences: ["2026-03-04", "2026-03-05", "2026-03-06"].map(sick).to_vec(),
            ..plain_context()
        };
        let days = cost_days(d("2026-03-02"), d("2026-03-13"), &ctx);
        assert_eq!(total(&days), 7.0);
        let cost = days.iter().find(|day| day.key == d("2026-03-04")).unwrap().cost;
        assert_eq!((cost.absence, cost.leave, cost.reason), (1.0, 0.0, DayReason::Sick));
    }

    #[test]
    fn the_contract_decides_not_employed_and_its_own_working_days_cost_nothing() {
        let four_days = ContractPeriod { work_days: Some(vec![1, 2, 3, 4]), ..contract("2026-03-04", 30.0) };
        let ctx = DayContext {
            contracts: vec![four_days],
            leaves: vec![leave("lv-4", "2026-03-02", "2026-03-06")],
            ..plain_context()
        };
        let days = cost_days(d("2026-03-02"), d("2026-03-06"), &ctx);
        use DayReason::{Leave, NonWorkDay, NotEmployed};
        assert_eq!(
            days.iter().map(|day| day.cost.reason).collect::<Vec<_>>(),
            // Friday is not a working day of this contract.
            [NotEmployed, NotEmployed, Leave, Leave, NonWorkDay]
        );
        assert_eq!(total(&days), 2.0);
    }

    #[test]
    fn a_closure_takes_the_day_first_and_leave_on_it_is_not_counted_twice() {
        let ctx = DayContext {
            special_days: vec![closure_december()],
            leaves: vec![leave("lv-5", "2026-12-28", "2026-12-28")],
            ..december_context()
        };
        let days = cost_days(d("2026-12-28"), d("2026-12-30"), &ctx);
        assert_eq!(
            days.iter().map(|day| (day.cost.closure, day.cost.leave)).collect::<Vec<_>>(),
            [(1.0, 0.0); 3]
        );
    }

    #[test]
    fn a_person_specific_special_day_applies_to_that_person_only() {
        let day = SpecialDayLike {
            user_id: Some("u-other".into()),
            ..special("sd-p", SpecialDayKind::Holiday, "2026-03-03", "2026-03-03", "Feiertag am Wohnort")
        };
        let capacity = |user: &str| {
            let ctx =
                DayContext { user_id: Some(user.into()), special_days: vec![day.clone()], ..plain_context() };
            cost_days(d("2026-03-03"), d("2026-03-03"), &ctx)[0].cost.capacity
        };
        assert_eq!(capacity("u-me"), 1.0);
        assert_eq!(capacity("u-other"), 0.0);
    }

    #[test]
    fn sickness_on_a_half_day_off_takes_what_is_left_of_it() {
        let cost = day_cost(&DayInput {
            employed: true,
            work_day: true,
            holiday: Some(DayHoliday {
                half: true,
                name: "Heiligabend".into(),
                source: HolidaySource::Organization,
            }),
            absence: Some(DayAbsence {
                id: "a".into(),
                r#type: AbsenceType::Sick,
                half: false,
                note: String::new(),
            }),
            ..DayInput::default()
        });
        assert_eq!(
            cost,
            DayCost {
                capacity: 0.5,
                holiday: 0.5,
                absence: 0.5,
                closure: 0.0,
                leave: 0.0,
                reason: DayReason::Sick
            }
        );
    }
}
