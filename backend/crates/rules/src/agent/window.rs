//! The days an agent may write (specs/013 FR-031, specs/015 R1).

use jiff::ToSpan;
use jiff::civil::{Date, date};

use super::{AgentReason, AgentRuleError};
use crate::i18n::Text;
use crate::text;

pub const MAX_WINDOW_DAYS: i32 = 90;
/// Device and server clocks drift; an end this far ahead still counts as now.
pub const CLOCK_SKEW_MS: i64 = 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayRange {
    pub from: Date,
    pub to: Date,
}

/// No lower bound: the first day an unlimited window starts at.
pub const UNLIMITED_FROM: Date = date(1, 1, 1);

/// `days` before today up to today; `None` is the unlimited window of a
/// personal organisation (specs/015), still never after today.
pub fn window_range(today: Date, days: Option<i32>) -> DayRange {
    let from = match days {
        None => UNLIMITED_FROM,
        Some(days) => today.checked_sub(days.clamp(0, MAX_WINDOW_DAYS).days()).unwrap_or(UNLIMITED_FROM),
    };
    DayRange { from, to: today }
}

pub fn is_writable_day(day: Date, range: DayRange) -> bool {
    (range.from..=range.to).contains(&day)
}

/// Refuses a day outside the window.
pub fn assert_writable_day(day: Date, range: DayRange) -> Result<(), AgentRuleError> {
    if is_writable_day(day, range) {
        return Ok(());
    }
    let DayRange { from, to } = range;
    let unlimited = from == UNLIMITED_FROM;
    let message = if unlimited {
        text!("Der {day} liegt in der Zukunft.", "{day} is in the future.")
    } else {
        text!(
            "Der {day} liegt außerhalb des Schreibfensters ({from} bis {to}).",
            "{day} is outside the write window ({from} to {to})."
        )
    };
    Err(AgentRuleError::new(AgentReason::Window, message)
        .with("day", day.to_string())
        .with("from", if unlimited { "—".to_owned() } else { from.to_string() })
        .with("to", to.to_string()))
}

/// Refuses an interval that ends after now.
pub fn assert_not_future(started_at: i64, duration_sec: i64, now: i64) -> Result<(), AgentRuleError> {
    if started_at + duration_sec * 1000 > now + CLOCK_SKEW_MS {
        return Err(AgentRuleError::new(
            AgentReason::Invalid,
            Text::new("Der Eintrag würde in der Zukunft enden.", "The entry would end in the future."),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn today_and_the_days_back_are_writable_nothing_else() {
        let today = date(2026, 12, 8);
        let range = window_range(today, Some(14));
        assert_eq!(range, DayRange { from: date(2026, 11, 24), to: today });
        assert!(is_writable_day(today, range));
        assert!(is_writable_day(date(2026, 11, 24), range));
        assert!(!is_writable_day(date(2026, 11, 23), range));
        assert!(!is_writable_day(date(2026, 12, 9), range));
        // 0 = today only; the window never exceeds 90 days.
        assert_eq!(window_range(today, Some(0)), DayRange { from: today, to: today });
        assert_eq!(window_range(today, Some(400)).from, date(2026, 9, 9));
        // Both days of a move must lie inside.
        let refused = assert_writable_day(date(2026, 11, 20), range).unwrap_err();
        assert_eq!(refused.reason, AgentReason::Window);
        assert_eq!(
            refused.message.de,
            "Der 2026-11-20 liegt außerhalb des Schreibfensters (2026-11-24 bis 2026-12-08)."
        );
        assert!(assert_writable_day(date(2026, 12, 1), range).is_ok());
        // The future is refused, a minute of clock skew is not.
        let now = 1_796_731_200_000;
        assert!(assert_not_future(now - 3_600_000, 3600, now).is_ok());
        assert!(assert_not_future(now - 3_600_000, 3600 + 30, now).is_ok());
        assert_eq!(
            assert_not_future(now - 3_600_000, 3600 + 120, now).unwrap_err().reason,
            AgentReason::Invalid
        );
    }

    #[test]
    fn the_unlimited_window_reaches_every_past_day_never_the_future() {
        let today = date(2026, 12, 11);
        let range = window_range(today, None);
        assert_eq!(range.to, today);
        assert!(is_writable_day(date(2019, 3, 1), range));
        assert!(!is_writable_day(date(2026, 12, 12), range));
        let refused = assert_writable_day(date(2026, 12, 12), range).unwrap_err();
        assert_eq!(
            (refused.message, &refused.detail["from"]),
            (Text::new("Der 2026-12-12 liegt in der Zukunft.", "2026-12-12 is in the future."), &"—".into())
        );
        // A number keeps its ceiling of 90.
        assert_eq!(window_range(today, Some(500)).from, window_range(today, Some(90)).from);
    }
}
