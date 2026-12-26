//! Working time (specs/012): how a day is recorded, what a working day is made
//! of, the segments of the timer, what a new contract row starts with. Instants
//! are epoch milliseconds; the bounds of a day are its two local midnights, so
//! the day the clock changes has its 23 or 25 hours.

pub mod contract_defaults;
pub mod day;
pub mod intervals;
pub mod mode;
pub mod segments;

#[cfg(test)]
pub(crate) mod fixtures {
    use super::intervals::Interval;

    pub const MIN: i64 = 60_000;
    pub const HOUR: i64 = 60 * MIN;
    /// Monday, 7 December 2026, midnight in Berlin.
    pub const DAY_START: i64 = 1_796_598_000_000;
    pub const DAY_END: i64 = DAY_START + 24 * HOUR;

    pub fn at(h: i64, m: i64) -> i64 {
        DAY_START + h * HOUR + m * MIN
    }

    pub fn span(h1: i64, m1: i64, h2: i64, m2: i64) -> Interval {
        (at(h1, m1), at(h2, m2))
    }
}
