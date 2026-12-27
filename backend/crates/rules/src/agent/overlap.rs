//! No entry of an agent lies over another one or over the running timer.

use super::{AgentReason, AgentRuleError};
use crate::i18n::Text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryInterval {
    pub id: String,
    pub started_at: i64,
    pub duration_sec: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeInterval {
    pub start: i64,
    pub end: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlap<'a> {
    Entry(&'a str),
    Timer,
}

/// The first entry (or the running timer) the interval overlaps; touching is
/// fine. `ignore` leaves out the entry being moved (specs/013 FR-051).
pub fn find_overlap<'a>(
    interval: TimeInterval,
    entries: &'a [EntryInterval],
    timer: Option<TimeInterval>,
    ignore: &[&str],
) -> Option<Overlap<'a>> {
    let hits = |start: i64, end: i64| interval.start < end && start < interval.end;
    entries
        .iter()
        .find(|e| {
            !ignore.contains(&e.id.as_str()) && hits(e.started_at, e.started_at + e.duration_sec * 1000)
        })
        .map(|e| Overlap::Entry(&e.id))
        .or_else(|| timer.filter(|t| hits(t.start, t.end)).map(|_| Overlap::Timer))
}

pub fn assert_no_overlap(
    interval: TimeInterval,
    entries: &[EntryInterval],
    timer: Option<TimeInterval>,
    ignore: &[&str],
) -> Result<(), AgentRuleError> {
    let refuse = |message: Text, with: &str| {
        Err(AgentRuleError::new(AgentReason::Overlap, message).with("with", with))
    };
    match find_overlap(interval, entries, timer, ignore) {
        Some(Overlap::Timer) => refuse(
            Text::new("Überschneidet sich mit dem laufenden Timer.", "Overlaps with the running timer."),
            "timer",
        ),
        Some(Overlap::Entry(id)) => refuse(
            Text::new("Überschneidet sich mit einem anderen Eintrag.", "Overlaps with another entry."),
            id,
        ),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touching_is_fine_an_overlapping_entry_or_the_timer_is_named() {
        const HOUR: i64 = 3_600_000;
        let span = |from: i64, to: i64| TimeInterval { start: from * HOUR, end: to * HOUR };
        let entry = |id: &str, from: i64, hours: i64| EntryInterval {
            id: id.into(),
            started_at: from * HOUR,
            duration_sec: hours * 3600,
        };
        let entries = [entry("a", 8, 2), entry("b", 13, 1)];
        // 10–13 touches both ends.
        assert_eq!(find_overlap(span(10, 13), &entries, None, &[]), None);
        assert_eq!(find_overlap(span(9, 11), &entries, None, &[]), Some(Overlap::Entry("a")));
        assert_eq!(find_overlap(span(12, 14), &entries, None, &[]), Some(Overlap::Entry("b")));
        // An entry does not overlap itself (a move).
        assert_eq!(find_overlap(span(9, 11), &entries, None, &["a"]), None);
        // The running timer counts up to now.
        let timer = Some(span(15, 16));
        assert_eq!(find_overlap(span(15, 17), &entries, timer, &[]), Some(Overlap::Timer));
        assert_eq!(find_overlap(span(14, 15), &entries, timer, &[]), None);

        let named = |i| assert_no_overlap(i, &entries, timer, &[]).unwrap_err().detail["with"].clone();
        assert_eq!((named(span(9, 11)), named(span(15, 17))), ("a".into(), "timer".into()));
    }
}
