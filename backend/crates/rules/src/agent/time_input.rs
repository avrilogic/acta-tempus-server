//! Instants for agents (specs/013 R9): out as ISO 8601 with the offset of the
//! server's zone, in as ISO with offset or as local time in that zone.

use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

use super::text::trim;
use super::{AgentReason, AgentRuleError};
use crate::text;

/// Milliseconds outside jiff's range (±9999 years) end at its limits.
pub(super) fn zoned(ms: i64, zone: &TimeZone) -> ZonedDateTime {
    Timestamp::from_millisecond(ms)
        .unwrap_or(if ms < 0 { Timestamp::MIN } else { Timestamp::MAX })
        .to_zoned_datetime(zone.clone())
}

/// Minutes the zone is ahead of UTC at that instant.
fn offset_minutes(ms: i64, zone: &TimeZone) -> i64 {
    (i64::from(zoned(ms, zone).offset().seconds()) + 30).div_euclid(60)
}

/// A wall clock's numbers read as UTC, by the rules of `Date.UTC`: a day the
/// month does not have rolls over, a year below 100 is one of the 1900s.
fn date_utc(year: i16, month: i8, day: i64, seconds: i64) -> Option<i64> {
    let year = if (0..100).contains(&year) { year + 1900 } else { year };
    let first = Date::new(year, month, 1).ok()?;
    let days = date(1970, 1, 1).until(first).ok()?.get_days();
    Some(((i64::from(days) + day - 1) * 86_400 + seconds) * 1000)
}

/// The instant of a wall-clock time in the zone, given as if it were UTC. Two
/// guesses, the earlier one wins. Not `Zone::ms_of`: the two differ in the
/// hours around a change of the clocks, and agents get what they got before.
fn local_to_instant(wall: i64, zone: &TimeZone) -> i64 {
    let first = wall - offset_minutes(wall, zone) * 60_000;
    let second = wall - offset_minutes(first, zone) * 60_000;
    first.min(second)
}

/// `2026-12-08T09:00:00+01:00`
pub fn format_instant(ms: i64, zone: &TimeZone) -> String {
    let t = zoned(ms, zone);
    let offset = offset_minutes(ms, zone);
    let sign = if offset < 0 { '-' } else { '+' };
    let offset = offset.abs();
    format!(
        "{}T{:02}:{:02}:{:02}{sign}{:02}:{:02}",
        t.date(),
        t.hour(),
        t.minute(),
        t.second(),
        offset / 60,
        offset % 60
    )
}

/// The local day of an instant.
pub fn day_key_of(ms: i64, zone: &TimeZone) -> Date {
    zoned(ms, zone).date()
}

/// Midnight of a local day as an instant.
pub fn day_start(day: Date, zone: &TimeZone) -> i64 {
    // Only days near the year 9999 have no answer.
    date_utc(day.year(), day.month(), i64::from(day.day()), 0)
        .map_or(Timestamp::MAX.as_millisecond(), |wall| local_to_instant(wall, zone))
}

/// `HH:MM` of a duration; hours may exceed 24.
pub fn format_duration(sec: i64) -> String {
    let minutes = (sec + 30).div_euclid(60);
    format!("{:02}:{:02}", minutes.div_euclid(60), minutes % 60)
}

/// Reads a fixed form from the front of a text.
struct Scan<'a>(&'a str);

impl Scan<'_> {
    fn digits(&mut self, n: usize) -> Option<i64> {
        let head = self.0.get(..n).filter(|h| h.bytes().all(|b| b.is_ascii_digit()))?;
        self.0 = &self.0[n..];
        head.parse().ok()
    }

    fn one_of(&mut self, set: &str) -> Option<char> {
        let c = self.0.chars().next().filter(|c| set.contains(*c))?;
        self.0 = &self.0[c.len_utf8()..];
        Some(c)
    }

    /// `YYYY-MM-DD`
    fn day(&mut self) -> Option<(i16, i8, i8)> {
        let year = self.digits(4)?;
        self.one_of("-")?;
        let month = self.digits(2)?;
        self.one_of("-")?;
        let day = self.digits(2)?;
        Some((i16::try_from(year).ok()?, i8::try_from(month).ok()?, i8::try_from(day).ok()?))
    }
}

struct Wall {
    day: (i16, i8, i8),
    hour: i64,
    minute: i64,
    second: i64,
    /// Minutes ahead of UTC, when the text says so.
    offset: Option<i64>,
}

/// `YYYY-MM-DD[T ]HH:MM[:SS[.sss]][Z|±HH[:]MM]`
fn scan_instant(text: &str) -> Option<Wall> {
    let mut s = Scan(text);
    let day = s.day()?;
    s.one_of("T ")?;
    let hour = s.digits(2)?;
    s.one_of(":")?;
    let minute = s.digits(2)?;
    let mut second = 0;
    if s.one_of(":").is_some() {
        second = s.digits(2)?;
        if s.one_of(".").is_some() {
            s.digits(1)?;
            let _ = s.digits(1).and_then(|_| s.digits(1));
        }
    }
    let offset = match s.one_of("Z+-") {
        None => None,
        Some('Z') => Some(0),
        Some(sign) => {
            let hours = s.digits(2)?;
            s.one_of(":");
            let minutes = hours * 60 + s.digits(2)?;
            Some(if sign == '-' { -minutes } else { minutes })
        }
    };
    s.0.is_empty().then_some(Wall { day, hour, minute, second, offset })
}

/// A day, or a refusal.
pub fn parse_day(input: &str) -> Result<Date, AgentRuleError> {
    let mut s = Scan(trim(input));
    let Some((year, month, day)) = s.day().filter(|_| s.0.is_empty()) else {
        return Err(AgentRuleError::new(
            AgentReason::Invalid,
            text!(
                "\"{input}\" ist kein Tag im Format YYYY-MM-DD.",
                "\"{input}\" is no day in the format YYYY-MM-DD."
            ),
        ));
    };
    Date::new(year, month, day).map_err(|_| {
        AgentRuleError::new(
            AgentReason::Invalid,
            text!("\"{input}\" ist kein gültiger Tag.", "\"{input}\" is not a valid day."),
        )
    })
}

/// ISO with offset (or `Z`), or local time in `zone`. Fractions of a second
/// are dropped.
pub fn parse_instant(input: &str, zone: &TimeZone) -> Result<i64, AgentRuleError> {
    let Some(Wall { day: (year, month, day), hour, minute, second, offset }) = scan_instant(trim(input))
    else {
        return Err(AgentRuleError::new(
            AgentReason::Invalid,
            text!(
                "\"{input}\" ist keine Zeit im Format YYYY-MM-DDTHH:MM[:SS][±HH:MM].",
                "\"{input}\" is no time in the format YYYY-MM-DDTHH:MM[:SS][±HH:MM]."
            ),
        ));
    };
    let on_the_clock = (1..=31).contains(&day) && hour <= 23 && minute <= 59 && second <= 59;
    date_utc(year, month, i64::from(day), hour * 3600 + minute * 60 + second)
        .filter(|_| on_the_clock)
        .map(|wall| match offset {
            Some(minutes) => wall - minutes * 60_000,
            None => local_to_instant(wall, zone),
        })
        .ok_or_else(|| {
            AgentRuleError::new(
                AgentReason::Invalid,
                text!("\"{input}\" ist keine gültige Zeit.", "\"{input}\" is not a valid time."),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn berlin() -> TimeZone {
        TimeZone::get("Europe/Berlin").unwrap()
    }

    /// An instant by its UTC form.
    fn utc(s: &str) -> i64 {
        s.parse::<Timestamp>().unwrap().as_millisecond()
    }

    #[test]
    fn iso_with_offset_or_local_time_output_with_the_offset_of_the_day() {
        let zone = berlin();
        let read = |s: &str| parse_instant(s, &zone).unwrap();
        // With offset or Z.
        assert_eq!(read("2026-12-08T09:00:00+01:00"), utc("2026-12-08T08:00:00Z"));
        assert_eq!(read("2026-12-08T08:00Z"), utc("2026-12-08T08:00:00Z"));
        // Local time in the zone: winter +01:00, summer +02:00.
        assert_eq!(read("2026-12-08T09:00"), utc("2026-12-08T08:00:00Z"));
        assert_eq!(read("2026-07-08 09:00:30"), utc("2026-07-08T07:00:30Z"));
        // Invalid input is refused.
        for bad in ["8.12.2026 09:00", "2026-12-08T25:00"] {
            assert_eq!(parse_instant(bad, &zone).unwrap_err().reason, AgentReason::Invalid);
        }
        assert_eq!(parse_day("2026-02-30").unwrap_err().reason, AgentReason::Invalid);
        assert_eq!(parse_day("2026-02-28").unwrap(), date(2026, 2, 28));

        // Output across the change to summer time (29.03.2026, 02:00 → 03:00).
        assert_eq!(format_instant(utc("2026-03-29T00:30:00Z"), &zone), "2026-03-29T01:30:00+01:00");
        assert_eq!(format_instant(utc("2026-03-29T01:30:00Z"), &zone), "2026-03-29T03:30:00+02:00");
        assert_eq!(day_key_of(utc("2026-12-07T23:30:00Z"), &zone), date(2026, 12, 8));
        assert_eq!(format_duration(3 * 3600 + 25 * 60), "03:25");
        assert_eq!(format_duration(30 * 3600), "30:00");
    }
}
