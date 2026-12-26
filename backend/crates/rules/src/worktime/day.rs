//! A working day from time intervals (specs/012 R6), the same for both
//! recording modes: entries or clock records go in, the day's worked time,
//! span, breaks and hints come out. Target, credit and saldo stay with the day
//! cost of specs/010 ([`crate::org::build_attendance_day`]).

use std::iter;

use super::intervals::{Interval, clip_intervals, gaps_between, merge_intervals, round_sec, total_ms};
use super::mode::RecordingMode;
use crate::agent::named;

named! {
    pub enum DayHint {
        Break = "break",
        Continuous = "continuous",
        OpenTimer = "openTimer",
        ProjectsOverPresence = "projectsOverPresence",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkingDay {
    /// The merged intervals inside the day.
    pub blocks: Vec<Interval>,
    pub first_start: Option<i64>,
    pub last_end: Option<i64>,
    pub worked_sec: i32,
    /// Everything between first start and last end that is not worked.
    pub break_sec: i32,
    pub hints: Vec<DayHint>,
}

const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;
/// ArbZG § 4: a break may be split into parts of at least 15 minutes each.
pub const MIN_BREAK_PART_MS: i64 = 15 * MIN;
/// Slack for comparing two sources recorded by different clocks.
const CROSS_CHECK_SLACK_SEC: i32 = 60;

/// Break the law asks for after `worked_ms` of work (ArbZG § 4).
pub fn required_break_ms(worked_ms: i64) -> i64 {
    if worked_ms > 9 * HOUR {
        45 * MIN
    } else if worked_ms > 6 * HOUR {
        30 * MIN
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WorkingDayInput<'a> {
    /// Local midnight of the day and of the next one, not 24 hours later.
    pub day_start: i64,
    pub day_end: i64,
    pub intervals: &'a [Interval],
    pub mode: RecordingMode,
    /// Clock mode: the union of project entries, for the cross-check (FR-020).
    pub other_sec: Option<i32>,
    /// The running timer started on an earlier day.
    pub open_timer: bool,
}

pub fn working_day(input: &WorkingDayInput) -> WorkingDay {
    let blocks = merge_intervals(&clip_intervals(input.intervals, input.day_start, input.day_end));
    let worked_ms = total_ms(&blocks);
    let worked_sec = round_sec(worked_ms);
    let first_start = blocks.first().map(|b| b.0);
    let last_end = blocks.last().map(|b| b.1);

    let mut hints = Vec::new();
    let mut span_ms = 0;
    if let (Some(first), Some(last)) = (first_start, last_end) {
        span_ms = last - first;
        let counting: Vec<Interval> =
            gaps_between(&blocks).into_iter().filter(|(s, e)| e - s >= MIN_BREAK_PART_MS).collect();
        if total_ms(&counting) < required_break_ms(worked_ms) {
            hints.push(DayHint::Break);
        }
        // Stretches between counting breaks; short gaps do not interrupt them.
        let starts = iter::once(first).chain(counting.iter().map(|gap| gap.1));
        let ends = counting.iter().map(|gap| gap.0).chain(iter::once(last));
        if starts.zip(ends).any(|(start, end)| end - start > 6 * HOUR) {
            hints.push(DayHint::Continuous);
        }
    }
    if input.open_timer {
        hints.push(DayHint::OpenTimer);
    }
    if input.mode == RecordingMode::Clock
        && input.other_sec.is_some_and(|other| other > worked_sec.saturating_add(CROSS_CHECK_SLACK_SEC))
    {
        hints.push(DayHint::ProjectsOverPresence);
    }

    WorkingDay {
        blocks,
        first_start,
        last_end,
        worked_sec,
        break_sec: round_sec(span_ms - worked_ms).max(0),
        hints,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worktime::fixtures::{DAY_END, DAY_START, HOUR, at, span};

    const H: i32 = 3600;

    fn input(intervals: &[Interval]) -> WorkingDayInput<'_> {
        WorkingDayInput {
            day_start: DAY_START,
            day_end: DAY_END,
            intervals,
            mode: RecordingMode::Entries,
            other_sec: None,
            open_timer: false,
        }
    }

    fn day(intervals: &[Interval]) -> WorkingDay {
        working_day(&input(intervals))
    }

    #[test]
    fn w1_two_blocks_with_a_lunch_break() {
        let day = day(&[span(8, 0, 12, 0), span(12, 30, 16, 30)]);
        assert_eq!(day.worked_sec, 8 * H);
        assert_eq!(day.break_sec, 30 * 60);
        assert_eq!(day.first_start, Some(at(8, 0)));
        assert_eq!(day.last_end, Some(at(16, 30)));
        assert_eq!(day.hints, []);
    }

    #[test]
    fn w2_overlapping_entries_count_once() {
        let day = day(&[span(10, 0, 11, 0), span(10, 30, 11, 30)]);
        assert_eq!(day.worked_sec, 90 * 60);
        assert_eq!(day.blocks, [span(10, 0, 11, 30)]);
    }

    #[test]
    fn w3_an_entry_over_midnight_counts_on_each_day_for_its_part() {
        let night = [span(22, 0, 26, 0)];
        assert_eq!(day(&night).worked_sec, 2 * H);
        let next = working_day(&WorkingDayInput {
            day_start: DAY_END,
            day_end: DAY_END + 24 * HOUR,
            ..input(&night)
        });
        assert_eq!(next.worked_sec, 2 * H);
        assert_eq!(next.first_start, Some(DAY_END));
    }

    #[test]
    fn w4_seven_hours_with_a_20_minute_break_too_short() {
        let day = day(&[span(8, 0, 11, 30), span(11, 50, 15, 20)]);
        assert_eq!(day.worked_sec, 7 * H);
        assert!(day.hints.contains(&DayHint::Break));
        assert!(!day.hints.contains(&DayHint::Continuous));
    }

    #[test]
    fn w5_two_breaks_of_15_minutes_count() {
        let day = day(&[span(8, 0, 10, 0), span(10, 15, 13, 0), span(13, 15, 15, 30)]);
        assert_eq!(day.worked_sec, 7 * H);
        assert_eq!(day.hints, []);
    }

    #[test]
    fn w6_three_10_minute_gaps_are_no_break_at_all() {
        let day = day(&[span(8, 0, 10, 0), span(10, 10, 12, 0), span(12, 10, 14, 0), span(14, 10, 15, 10)]);
        assert_eq!(day.worked_sec, 6 * H + 40 * 60);
        assert_eq!(day.break_sec, 30 * 60);
        assert!(day.hints.contains(&DayHint::Break));
        assert!(day.hints.contains(&DayHint::Continuous));
    }

    #[test]
    fn w7_more_than_nine_hours_need_45_minutes() {
        let day = day(&[span(7, 0, 12, 0), span(12, 30, 17, 0)]);
        assert_eq!(day.worked_sec, 9 * H + 30 * 60);
        assert!(day.hints.contains(&DayHint::Break));
    }

    #[test]
    fn w8_six_and_a_half_hours_in_a_row_the_break_only_after() {
        assert_eq!(day(&[span(7, 0, 13, 30), span(14, 0, 15, 0)]).hints, [DayHint::Continuous]);
    }

    #[test]
    fn w9_clock_mode_more_project_time_than_presence() {
        let presence = [span(8, 0, 15, 0)];
        let with_other = |other_sec: i32| {
            working_day(&WorkingDayInput {
                mode: RecordingMode::Clock,
                other_sec: Some(other_sec),
                ..input(&presence)
            })
        };
        let over = with_other(7 * H + 30 * 60);
        assert_eq!(over.worked_sec, 7 * H);
        assert!(over.hints.contains(&DayHint::ProjectsOverPresence));
        assert!(!with_other(7 * H + 30).hints.contains(&DayHint::ProjectsOverPresence));
    }
}
