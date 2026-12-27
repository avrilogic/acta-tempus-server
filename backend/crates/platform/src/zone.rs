//! Days in the zone of `TZ`. The tables hold a calendar day as the instant of
//! its local midnight (`timestamptz`), written by a process in this zone; all
//! replicas have the same one. The rules (`acta-rules`) get [`Date`]s and never
//! ask for the zone or the clock.

use acta_rules::i18n::Text;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, ZonedDateTime};

use crate::{Error, Result, now_ms};

#[derive(Clone, Debug)]
pub struct Zone(TimeZone);

/// A day as the tables hold it: epoch milliseconds of local midnight. Bind and
/// read such columns with it (`timestamptz`, on SQLite an integer).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Midnight(pub i64);

impl Zone {
    pub fn new(name: &str) -> Result<Self> {
        TimeZone::get(name)
            .map(Self)
            .map_err(|_| Error::invalid(Text::fixed(format!("TZ \"{name}\" is not a valid IANA time zone"))))
    }

    pub fn tz(&self) -> &TimeZone {
        &self.0
    }

    /// The instant in this zone; milliseconds outside jiff's range (±9999
    /// years) end at its limits.
    pub fn at(&self, ms: i64) -> ZonedDateTime {
        let t =
            Timestamp::from_millisecond(ms).unwrap_or(if ms < 0 { Timestamp::MIN } else { Timestamp::MAX });
        t.to_zoned_datetime(self.0.clone())
    }

    /// The local day of an instant (`localDateKey`).
    pub fn date_of(&self, ms: i64) -> Date {
        self.at(ms).date()
    }

    /// Epoch milliseconds of a local wall-clock time. A time the change to
    /// summer time skips moves forward, one that comes twice is the first, as
    /// `new Date(y, m, d, h, min)` has it.
    pub fn ms_of(&self, wall: DateTime) -> i64 {
        self.0.to_ambiguous_timestamp(wall).compatible().map_or(0, |t| t.as_millisecond())
    }

    /// Local midnight at the start of a day.
    pub fn start_of(&self, day: Date) -> i64 {
        self.ms_of(day.to_datetime(jiff::civil::Time::midnight()))
    }

    /// Local midnight of the instant's day (`midnight(date)`).
    pub fn midnight(&self, ms: i64) -> Midnight {
        Midnight(self.start_of(self.date_of(ms)))
    }

    pub fn midnight_of(&self, day: Date) -> Midnight {
        Midnight(self.start_of(day))
    }

    /// The day after. Never add 24 hours: a day has 23 or 25 of them twice a year.
    pub fn next(day: Date) -> Date {
        day.checked_add(1.day()).unwrap_or(day)
    }

    pub fn today(&self) -> Date {
        self.date_of(now_ms())
    }
}

/// ISO day `YYYY-MM-DD` of a request.
pub fn parse_date(s: &str) -> Result<Date> {
    let iso = s.len() == 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-';
    s.parse::<Date>()
        .ok()
        .filter(|_| iso)
        .ok_or_else(|| Error::invalid(Text::new("Ungültiges Datum.", "Invalid date.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn days_follow_the_zone_across_the_clock_change() {
        let z = Zone::new("Europe/Berlin").unwrap();
        // 2026-03-29 has 23 hours, 2026-10-25 has 25.
        for (day, hours) in [(date(2026, 3, 29), 23), (date(2026, 10, 25), 25), (date(2026, 12, 25), 24)] {
            assert_eq!(z.start_of(Zone::next(day)) - z.start_of(day), hours * 3_600_000);
            assert_eq!(z.date_of(z.start_of(day)), day);
            assert_eq!(z.date_of(z.start_of(day) - 1), day.yesterday().unwrap());
        }
        assert!(Zone::new("Europe/Nowhere").is_err());
    }

    #[test]
    fn only_iso_days() {
        assert_eq!(parse_date("2026-12-25").unwrap(), date(2026, 12, 25));
        for bad in ["2026-02-30", "20261225", "2026-12-25T00:00", ""] {
            assert!(parse_date(bad).is_err(), "{bad}");
        }
    }
}
