//! One entry into several that follow each other (specs/013 US3).

use super::{AgentReason, AgentRuleError};
use crate::i18n::Text;
use crate::text;

pub const MIN_PART_SEC: i64 = 60;
pub const MAX_PARTS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartInterval {
    pub started_at: i64,
    pub duration_sec: i64,
}

/// The parts of a split, given by their durations, as contiguous intervals from
/// the entry's start (FR-027): 2–12 parts of at least a minute that add up to
/// the entry's duration exactly.
pub fn split_intervals(entry: PartInterval, parts: &[i64]) -> Result<Vec<PartInterval>, AgentRuleError> {
    if !(2..=MAX_PARTS).contains(&parts.len()) {
        return Err(AgentRuleError::new(
            AgentReason::Invalid,
            text!("Aufteilen braucht 2 bis {MAX_PARTS} Teile.", "A split needs 2 to {MAX_PARTS} parts."),
        ));
    }
    if parts.iter().any(|sec| *sec < MIN_PART_SEC) {
        return Err(AgentRuleError::new(
            AgentReason::Invalid,
            Text::new(
                "Jeder Teil muss mindestens eine Minute lang sein.",
                "Every part must last at least one minute.",
            ),
        ));
    }
    let sum = parts.iter().fold(0_i64, |total, sec| total.saturating_add(*sec));
    if sum != entry.duration_sec {
        return Err(AgentRuleError::new(
            AgentReason::Sum,
            text!(
                "Die Teile ergeben {sum} s, der Eintrag dauert {} s.",
                "The parts add up to {sum} s, the entry lasts {} s.",
                entry.duration_sec
            ),
        )
        .with("sum", sum)
        .with("durationSec", entry.duration_sec));
    }
    let mut start = entry.started_at;
    Ok(parts
        .iter()
        .map(|&duration_sec| {
            let part = PartInterval { started_at: start, duration_sec };
            start += duration_sec * 1000;
            part
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_follow_each_other_from_the_start_and_add_up_exactly() {
        let start = 1_796_716_800_000;
        let entry = PartInterval { started_at: start, duration_sec: 3 * 3600 };
        let part = |min: i64, duration_sec| PartInterval { started_at: start + min * 60_000, duration_sec };
        assert_eq!(
            split_intervals(entry, &[3600, 1800, 5400]).unwrap(),
            [part(0, 3600), part(60, 1800), part(90, 5400)]
        );
        let reason = |entry, parts: &[i64]| split_intervals(entry, parts).unwrap_err().reason;
        // The sum must equal the entry's duration.
        assert_eq!(reason(entry, &[3600, 3600]), AgentReason::Sum);
        // Each part at least a minute.
        assert_eq!(reason(entry, &[59, 3 * 3600 - 59]), AgentReason::Invalid);
        // 2 to 12 parts.
        assert_eq!(reason(entry, &[3 * 3600]), AgentReason::Invalid);
        let thirteen = PartInterval { started_at: 0, duration_sec: 60 * 13 };
        assert_eq!(reason(thirteen, &[60; MAX_PARTS + 1]), AgentReason::Invalid);
    }
}
