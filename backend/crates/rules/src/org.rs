//! The attendance day: target, credit and balance from the
//! contract and the day cost, worked time from the recording mode.

use jiff::civil::Date;

use crate::agent::named;
use crate::leave::dates::js_round;
use crate::leave::days::{AbsenceType, CostedDay, DayCost, DayInput};
use crate::leave::entitlement::ContractPeriod;
use crate::worktime::day::{DayHint, WorkingDay};
use crate::worktime::intervals::{Interval, round_sec};
use crate::worktime::mode::{Dated, ModeSource, RecordingMode, latest_on};

/// The organisation's working days (`organizations.work_days`, JSON) as ISO
/// weekdays, each once; Monday to Friday when the text is broken.
pub fn parse_work_days(json: &str) -> Vec<i32> {
    let mut days: Vec<i32> = serde_json::from_str(json).unwrap_or_else(|_| vec![1, 2, 3, 4, 5]);
    days.sort_unstable();
    days.dedup();
    days
}

/// The contract that applies on `day`; `None` before joining. For any row that
/// says from when it applies.
pub fn active_contract<T: Dated>(contracts: &[T], day: Date) -> Option<&T> {
    latest_on(contracts, day)
}

/// The daily hours of the contract valid on `day`, spread over its working days
/// (specs/010 FR-003), else over the organisation's. No contract (before
/// joining) or 0 hours (left): no target.
pub fn daily_base_sec(contracts: &[ContractPeriod], org_work_days: &[i32], day: Date) -> i32 {
    let Some(contract) = active_contract(contracts, day).filter(|c| c.weekly_hours != 0.0) else {
        return 0;
    };
    let own = contract.work_days.as_ref().map_or(0, Vec::len);
    let count = match (own, org_work_days.len()) {
        (0, 0) => 5,
        (0, org) => org,
        (own, _) => own,
    };
    whole_sec(contract.weekly_hours / count as f64 * 3600.0)
}

fn whole_sec(sec: f64) -> i32 {
    js_round(sec) as i32
}

named! {
    pub enum WorkAbsenceType {
        Vacation = "vacation",
        Holiday = "holiday",
        Sick = "sick",
        Other = "other",
    }
}

/// The absence shown on a day.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkAbsence {
    pub id: String,
    pub org_id: String,
    /// `None` = organisation-wide: the person cannot delete it.
    pub user_id: Option<String>,
    pub date: Date,
    pub r#type: WorkAbsenceType,
    /// `kind: 'closure'`: leave from a company closure (specs/010 D6).
    pub closure: bool,
    pub half_day: bool,
    pub note: String,
}

/// The person a day belongs to.
#[derive(Clone, Copy, Debug)]
pub struct Ids<'a> {
    pub org_id: &'a str,
    pub user_id: &'a str,
}

/// The absence shown for a day: sickness or "other" first, then leave, a
/// closure, a holiday. Leave and closures only where they take part of the
/// day (not on the weekend inside a range). Closures and holidays have no
/// `user_id`, so the person cannot delete them from the attendance page.
pub fn display_absence(input: &DayInput, cost: &DayCost, ids: Ids<'_>, date: Date) -> Option<WorkAbsence> {
    let row = |id: String, own: bool, r#type, half_day, note: &str| WorkAbsence {
        id,
        org_id: ids.org_id.to_owned(),
        user_id: own.then(|| ids.user_id.to_owned()),
        date,
        r#type,
        closure: false,
        half_day,
        note: note.to_owned(),
    };
    if let Some(a) = &input.absence {
        let r#type = match a.r#type {
            AbsenceType::Sick => WorkAbsenceType::Sick,
            AbsenceType::Other => WorkAbsenceType::Other,
            AbsenceType::Vacation => WorkAbsenceType::Vacation,
        };
        return Some(row(a.id.clone(), true, r#type, a.half, &a.note));
    }
    if let Some(l) = input.leave.as_ref().filter(|_| cost.leave > 0.0) {
        return Some(row(l.id.clone(), true, WorkAbsenceType::Vacation, l.half, &l.note));
    }
    if let Some(c) = input.closure.as_ref().filter(|_| cost.closure > 0.0) {
        let id = format!("closure-{}-{date}", c.id);
        return Some(WorkAbsence {
            closure: true,
            ..row(id, false, WorkAbsenceType::Vacation, c.half, &c.note)
        });
    }
    let holiday = input.holiday.as_ref()?;
    let id = format!("holiday-{}-{date}", ids.org_id);
    Some(row(id, false, WorkAbsenceType::Holiday, holiday.half, &holiday.name))
}

/// What a clock record counts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordLike {
    pub clocked_in: i64,
    pub clocked_out: Option<i64>,
    pub unresolved: bool,
}

/// Finished, resolved sessions of a day — the Stempeluhr's worked time before specs/012.
pub fn finished_records_sec(records: impl IntoIterator<Item = RecordLike>) -> i32 {
    records
        .into_iter()
        .filter(|r| !r.unresolved)
        .filter_map(|r| Some(round_sec(r.clocked_out? - r.clocked_in)))
        .sum()
}

/// What a day counts as worked, from the mode valid on it (specs/012 R6).
#[derive(Clone, Debug, PartialEq)]
pub struct CountedDay {
    pub mode: RecordingMode,
    pub mode_source: ModeSource,
    pub model_name: Option<String>,
    /// Clock records, as before specs/012: finished sessions, plus today's open one.
    pub presence_sec: i32,
    /// Union of the project entries in the day, plus the running timer.
    pub entries_sec: i32,
    /// The working day of the counted source.
    pub working: WorkingDay,
}

/// A day of the attendance page. Its clock records stay with the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct AttendanceDay {
    pub date: Date,
    pub absence: Option<WorkAbsence>,
    pub is_work_day: bool,
    /// Active work contract on this day.
    pub is_employed: bool,
    /// Daily target (0 on holidays and weekends, halved on half holidays).
    pub target_sec: i32,
    /// Part of the target covered by leave, sickness or another absence (specs/010).
    pub credit_sec: i32,
    /// Worked time of the day's mode (specs/012).
    pub actual_sec: i32,
    /// `actual_sec + credit_sec - target_sec`
    pub saldo_sec: i32,
    /// How the day was counted (specs/012 R4) and why.
    pub mode: RecordingMode,
    pub mode_source: ModeSource,
    pub model_name: Option<String>,
    pub presence_sec: i32,
    pub entries_sec: i32,
    /// The counted source as merged blocks.
    pub blocks: Vec<Interval>,
    pub first_start: Option<i64>,
    pub last_end: Option<i64>,
    pub break_sec: i32,
    pub hints: Vec<DayHint>,
}

/// Target, credit and balance of a day from its cost (specs/010 D1, D3): the
/// target is the contract's daily hours times the share to be worked (½ on a
/// half holiday); sickness, other absences, closures and approved leave cover
/// their share of it, so a fully covered day balances to 0. The worked time
/// comes from the day's recording mode: entries or the Stempeluhr (specs/012).
pub fn build_attendance_day(
    day: &CostedDay,
    contracts: &[ContractPeriod],
    org_work_days: &[i32],
    ids: Ids<'_>,
    counted: CountedDay,
) -> AttendanceDay {
    let CostedDay { key: date, input, cost } = day;
    let base = f64::from(daily_base_sec(contracts, org_work_days, *date));
    let actual_sec = match counted.mode {
        RecordingMode::Entries => counted.entries_sec,
        RecordingMode::Clock => counted.presence_sec,
    };
    // Not employed (before joining, after leaving) → actual time counts neither way.
    let employed = input.employed;
    let (mut target_sec, mut credit_sec) = (0, 0);
    if employed && input.work_day {
        target_sec = whole_sec(base * cost.capacity);
        // A request not decided yet does not cover the day.
        let leave = if input.leave_approved() { cost.leave } else { 0.0 };
        credit_sec = whole_sec(base * (cost.absence + cost.closure + leave));
    }

    let working = counted.working;
    AttendanceDay {
        date: *date,
        absence: display_absence(input, cost, ids, *date),
        is_work_day: input.work_day,
        is_employed: employed,
        target_sec,
        credit_sec,
        actual_sec,
        saldo_sec: if employed { actual_sec + credit_sec - target_sec } else { 0 },
        mode: counted.mode,
        mode_source: counted.mode_source,
        model_name: counted.model_name,
        presence_sec: counted.presence_sec,
        entries_sec: counted.entries_sec,
        blocks: working.blocks,
        first_start: working.first_start,
        last_end: working.last_end,
        break_sec: working.break_sec,
        hints: working.hints,
    }
}

/// Target still to be worked on an attendance day: the target less what leave,
/// sickness or another absence covers. Summed over days it equals actual −
/// balance (specs/010 FR-001).
pub fn remaining_target_sec(target_sec: i32, credit_sec: i32) -> i32 {
    (target_sec - credit_sec).max(0)
}
