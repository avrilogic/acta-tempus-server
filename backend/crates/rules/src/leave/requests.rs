//! Shapes of the leave dialog (specs/010 phase 3). Types only.

use jiff::civil::Date;

use super::days::{DayHoliday, LeaveStatus};
use crate::agent::named;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeaveRange {
    pub from: Date,
    pub to: Date,
    pub half_start: bool,
    pub half_end: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LeaveRow {
    pub id: String,
    pub user_id: String,
    pub range: LeaveRange,
    pub status: LeaveStatus,
    pub note: String,
    /// Reason of a decline (phase 4).
    pub decision_note: String,
    pub version: i32,
    pub created_at: i64,
    pub updated_at: i64,
}

named! {
    /// Why a day of the range costs what it costs (dialog list, FR-009).
    pub enum PreviewReason {
        Leave = "leave",
        NotEmployed = "notEmployed",
        NonWorkDay = "nonWorkDay",
        Holiday = "holiday",
        Sick = "sick",
        Other = "other",
        Closure = "closure",
        Overlap = "overlap",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreviewClosure {
    pub note: String,
    pub half: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreviewDay {
    pub key: Date,
    /// What this leave takes on the day: 0, ½ or 1.
    pub cost: f64,
    pub reason: PreviewReason,
    /// The leave itself is half on this day (first or last day).
    pub half_leave: bool,
    pub holiday: Option<DayHoliday>,
    pub closure: Option<PreviewClosure>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewYear {
    pub year: i32,
    pub cost: f64,
    pub has_account: bool,
    pub available_after: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Overlap {
    pub id: String,
    pub from: Date,
    pub to: Date,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Colleague {
    pub name: String,
    pub from: Date,
    pub to: Date,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LeavePreview {
    pub days: Vec<PreviewDay>,
    pub total: f64,
    pub years: Vec<PreviewYear>,
    pub overlaps: Vec<Overlap>,
    /// Members change only days from today on (FR-018).
    pub past_locked: bool,
    /// Saving makes a request the admins decide (D8).
    pub needs_approval: bool,
    /// Colleagues on leave on days of the range (US5 scenario 6).
    pub colleagues: Vec<Colleague>,
}
