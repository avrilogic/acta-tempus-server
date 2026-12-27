//! The run segments of the stopwatch (specs/012 R1, R2). A pause closes a
//! segment; booking writes one entry per segment, so pauses stay breaks in the
//! calendar and the working day.

use std::fmt;

use super::intervals::total_ms;
use crate::agent::named;
use crate::i18n::Text;

/// `[startMs, endMs]`, also as JSON in `active_timers.segments` and `.undo`.
pub type Segment = (i64, i64);

named! {
    /// `active_timers.state`.
    pub enum RunState {
        Running = "running",
        Paused = "paused",
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimerLike<'a> {
    pub state: RunState,
    pub started_at: i64,
    pub segment_started_at: Option<i64>,
    pub accumulated_ms: i64,
    pub segments: &'a [Segment],
}

impl TimerLike<'_> {
    /// Start of the segment that runs now.
    fn running_since(&self) -> Option<i64> {
        self.segment_started_at.filter(|_| self.state == RunState::Running)
    }
}

/// A request the timer cannot follow; the call answers 400 with the message.
/// Deliberately no `std::error::Error`: `?` would turn it into a fault (500)
/// instead of `Error::invalid(e.0)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimerRuleError(pub Text);

impl fmt::Display for TimerRuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.de)
    }
}

const SECOND: i64 = 1000;

/// True when the segments describe the recorded time. A pause on a pod of the
/// previous release adds to `accumulated_ms` without a segment.
pub fn segments_consistent(t: &TimerLike) -> bool {
    total_ms(t.segments) == t.accumulated_ms
}

/// The segments to book when the timer ends at `end_at`: the finished ones plus
/// the running one, each at least a second long. When the segments do not add
/// up, one segment from the first start with all the recorded time (the
/// behaviour before segments). `keep_one` keeps a single segment even when all
/// are shorter than a second — stopping always books an entry.
pub fn booking_segments(t: &TimerLike, end_at: i64, keep_one: bool) -> Vec<Segment> {
    let running = t.running_since().map(|start| (start, start.max(end_at)));
    let recorded_ms = t.accumulated_ms + running.map_or(0, |(start, end)| end - start);
    let whole = (t.started_at, t.started_at + recorded_ms);
    if !segments_consistent(t) {
        return vec![whole];
    }
    let all = || t.segments.iter().copied().chain(running);
    let kept: Vec<Segment> = all().filter(|(start, end)| end - start >= SECOND).collect();
    if kept.is_empty() && keep_one {
        return vec![all().last().unwrap_or(whole)];
    }
    kept
}

/// Where a switch ends the running segment and starts the next timer: whole
/// seconds after the segment start, so the booked entry (whole seconds) ends
/// exactly where the next one begins (R1). A paused timer switches now.
pub fn switch_instant(t: &TimerLike, now: i64) -> i64 {
    match t.running_since() {
        Some(start) => start + ((now - start + SECOND / 2).div_euclid(SECOND)).max(0) * SECOND,
        None => now,
    }
}

/// The columns of a timer whose start moved.
#[derive(Clone, Debug, PartialEq)]
pub struct Shifted {
    pub started_at: i64,
    pub segment_started_at: Option<i64>,
    pub accumulated_ms: i64,
    pub segments: Vec<Segment>,
}

/// Moves the start of a timer without segments (specs/008 FR-002): the
/// recorded time changes by exactly the shift. A running timer moves its
/// current segment; when that would start in the future, the rest comes off
/// the finished time. Refused when less than nothing would be left.
fn shift_without_segments(t: &TimerLike, new_start: i64, now: i64) -> Result<Shifted, TimerRuleError> {
    let delta = t.started_at - new_start; // > 0: more time
    let running = t.running_since();
    let total = t.accumulated_ms + running.map_or(0, |start| now - start) + delta;
    if total < 0 {
        return Err(TimerRuleError(Text::new(
            "Die Startzeit liegt nach der bisher erfassten Zeit.",
            "The start time is after the time recorded so far.",
        )));
    }
    let (segment_started_at, accumulated_ms) = match running {
        Some(start) if start - delta <= now => (Some(start - delta), t.accumulated_ms),
        Some(_) => (Some(now), total),
        None => (t.segment_started_at, total),
    };
    Ok(Shifted { started_at: new_start, segment_started_at, accumulated_ms, segments: t.segments.to_vec() })
}

/// Moves the first start of a timer (R2). With finished segments the new start
/// replaces the start of the first one and the recorded time changes by the
/// shift; a start after the end of the first segment is refused. Without
/// segments, or when they do not add up, as before.
pub fn shift_segments(t: &TimerLike, new_start: i64, now: i64) -> Result<Shifted, TimerRuleError> {
    let Some(&(first_start, first_end)) = t.segments.first().filter(|_| segments_consistent(t)) else {
        return shift_without_segments(t, new_start, now);
    };
    if new_start >= first_end {
        return Err(TimerRuleError(Text::new(
            "Die Startzeit liegt nach der ersten Pause.",
            "The start time is after the first break.",
        )));
    }
    let mut segments = t.segments.to_vec();
    segments[0].0 = new_start;
    Ok(Shifted {
        started_at: new_start,
        segment_started_at: t.segment_started_at,
        accumulated_ms: t.accumulated_ms + first_start - new_start,
        segments,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worktime::fixtures::{HOUR, at, span};
    use crate::worktime::intervals::round_sec;

    /// Nine to twelve, then paused.
    fn paused(segments: &[Segment]) -> TimerLike<'_> {
        TimerLike {
            state: RunState::Paused,
            started_at: at(9, 0),
            segment_started_at: None,
            accumulated_ms: 3 * HOUR,
            segments,
        }
    }

    /// Runs since nine.
    fn running() -> TimerLike<'static> {
        TimerLike {
            state: RunState::Running,
            started_at: at(9, 0),
            segment_started_at: Some(at(9, 0)),
            accumulated_ms: 0,
            segments: &[],
        }
    }

    #[test]
    fn w13_a_lunch_pause_books_two_segments_and_disagreeing_sums_book_one() {
        let morning = [span(9, 0, 12, 0)];
        let resumed =
            TimerLike { state: RunState::Running, segment_started_at: Some(at(12, 30)), ..paused(&morning) };
        assert_eq!(booking_segments(&resumed, at(17, 0), false), [span(9, 0, 12, 0), span(12, 30, 17, 0)]);
        // A pause on a pod of the previous release: no segment, more time.
        let legacy = TimerLike { segments: &[], ..resumed };
        assert_eq!(booking_segments(&legacy, at(17, 0), false), [(at(9, 0), at(9, 0) + 7 * HOUR + HOUR / 2)]);
        // Shorter than a second is dropped, but stopping keeps one entry.
        assert_eq!(booking_segments(&running(), at(9, 0) + 400, false), []);
        assert_eq!(booking_segments(&running(), at(9, 0) + 400, true), [(at(9, 0), at(9, 0) + 400)]);
    }

    #[test]
    fn w14_an_earlier_start_extends_the_first_segment_after_the_pause_refused() {
        let morning = [span(9, 0, 12, 0)];
        let paused = paused(&morning);
        let earlier = shift_segments(&paused, at(8, 30), at(13, 0)).unwrap();
        assert_eq!(earlier.started_at, at(8, 30));
        assert_eq!(earlier.segments, [span(8, 30, 12, 0)]);
        assert_eq!(earlier.accumulated_ms, 3 * HOUR + HOUR / 2);
        let later = shift_segments(&paused, at(10, 0), at(13, 0)).unwrap();
        assert_eq!(later.accumulated_ms, 2 * HOUR);
        assert!(shift_segments(&paused, at(12, 15), at(13, 0)).is_err());
        // Without segments as before: a running timer moves its segment.
        let moved = shift_segments(&running(), at(8, 50), at(10, 0)).unwrap();
        assert_eq!(moved.started_at, at(8, 50));
        assert_eq!(moved.segment_started_at, Some(at(8, 50)));
    }

    #[test]
    fn w15_the_switch_instant_makes_the_entries_touch_to_the_millisecond() {
        let now = at(10, 30) + 15_678;
        let switch_at = switch_instant(&running(), now);
        assert_eq!(switch_at, at(10, 30) + 16_000);
        let [(start, end)] = booking_segments(&running(), switch_at, false)[..] else {
            panic!("one segment")
        };
        assert_eq!(start + i64::from(round_sec(end - start)) * 1000, switch_at);
        assert_eq!(switch_instant(&paused(&[span(9, 0, 12, 0)]), now), now);
    }
}
