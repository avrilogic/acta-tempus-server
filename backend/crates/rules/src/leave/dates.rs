//! Arithmetic of calendar days and the rounding of the TypeScript. No instants
//! here: a day is a day, also where the clock changes. What would leave jiff's
//! years (±9999) ends at their limits.

use jiff::Span;
use jiff::civil::Date;

pub fn add_days(day: Date, days: i32) -> Date {
    match Span::new().try_days(days) {
        Ok(span) => day.saturating_add(span),
        Err(_) if days < 0 => Date::MIN,
        Err(_) => Date::MAX,
    }
}

/// ISO weekday: 1 = Monday … 7 = Sunday.
pub fn iso_weekday(day: Date) -> i32 {
    i32::from(day.weekday().to_monday_one_offset())
}

pub fn year_of(day: Date) -> i32 {
    i32::from(day.year())
}

pub fn days_in_month(year: i32, month: i32) -> i32 {
    i32::from(key_of(year, month, 1).days_in_month())
}

/// The day `year`-`month`-`day`; 30 February is the last of February.
pub fn key_of(year: i32, month: i32, day: i32) -> Date {
    let within = |value: i32, max: i8| i8::try_from(value.clamp(1, i32::from(max))).unwrap_or(1);
    let year = i16::try_from(year.clamp(-9999, 9999)).unwrap_or_default();
    let first = Date::new(year, within(month, 12), 1).unwrap_or_default();
    Date::new(year, first.month(), within(day, first.days_in_month())).unwrap_or(first)
}

/// `YYYY-MM-DD` of a text column. Forgives a day the month does not have: the
/// carry-over deadline of an organisation may be `02-30`, or `02-29` in any year.
/// (Input of a request goes through `platform::zone::parse_date`.)
pub fn parse_key(text: &str) -> Option<Date> {
    let mut parts = text.split('-').map(|p| p.parse::<i32>().ok());
    match (parts.next()??, parts.next()??, parts.next()??, parts.next()) {
        (year, month, day, None) => Some(key_of(year, month, day)),
        _ => None,
    }
}

/// Number of days from `from` to `to`, both included.
pub fn days_between(from: Date, to: Date) -> i32 {
    from.until(to).map_or(0, |span| span.get_days()) + 1
}

/// Last day of the `n`-th month of a period that starts on `start` (BGB § 188):
/// the day before the matching day `n` months later, or the end of that month
/// when it has no matching day. A period from 31 January ends on 28 February.
pub fn month_period_end(start: Date, n: i32) -> Date {
    let index = i32::from(start.month()) - 1 + n;
    let year = year_of(start) + index.div_euclid(12);
    let month = index.rem_euclid(12) + 1;
    let day = i32::from(start.day());
    let last = days_in_month(year, month);
    if day <= last { add_days(key_of(year, month, day), -1) } else { key_of(year, month, last) }
}

/// `Math.round`: half goes up, also below zero (−2.5 → −2), where `f64::round`
/// goes away from zero.
pub fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    // Not `(value + 0.5).floor()`: the sum rounds 0.49999999999999994 up to 1.
    if value - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// Two decimals, as leave days are kept (spec, edge cases).
pub fn round2(value: f64) -> f64 {
    // `+ 0.0` turns −0 into 0: the sum of an empty list is −0 in Rust, and
    // would be written "-0".
    js_round(value * 100.0) / 100.0 + 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leave::fixtures::d;

    #[test]
    fn periods_of_months_end_the_day_before() {
        assert_eq!(month_period_end(d("2026-01-31"), 1), d("2026-02-28"));
        assert_eq!(month_period_end(d("2026-05-01"), 6), d("2026-10-31"));
        assert_eq!(month_period_end(d("2026-08-15"), 5), d("2027-01-14"));
        // The clock changes on 29 March.
        assert_eq!(days_between(d("2026-03-28"), d("2026-03-30")), 3);
    }

    #[test]
    fn a_day_the_month_does_not_have_is_its_last() {
        assert_eq!(parse_key("2027-02-29"), Some(d("2027-02-28")));
        assert_eq!(parse_key("2027-03-31"), Some(d("2027-03-31")));
        assert_eq!(parse_key("2027-"), None);
    }

    #[test]
    fn rounds_like_javascript() {
        for (value, rounded) in [(2.5, 3.0), (-2.5, -2.0), (-2.51, -3.0), (0.49999999999999994, 0.0)] {
            assert_eq!(js_round(value), rounded, "{value}");
        }
        assert_eq!(round2(-0.125), -0.12);
        assert!(round2(Vec::<f64>::new().iter().sum()).is_sign_positive());
    }
}
