//! The schedule of the holiday import. The settings take any cron expression,
//! so this reads what the old backend's `cron-parser` read: five fields, or six
//! with seconds first, lists, ranges, steps, names, `L`, `#` and `@daily` and
//! the like. Only `H` (a random value) is refused: with it the slot was another
//! one at every tick.

use acta_platform::zone::Zone;
use jiff::civil::Date;

const MINUTE_MS: i64 = 60_000;

const MACROS: [(&str, &str); 10] = [
    ("@yearly", "0 0 0 1 1 *"),
    ("@annually", "0 0 0 1 1 *"),
    ("@monthly", "0 0 0 1 * *"),
    ("@weekly", "0 0 0 * * 0"),
    ("@daily", "0 0 0 * * *"),
    ("@hourly", "0 0 * * * *"),
    ("@minutely", "0 * * * * *"),
    ("@secondly", "* * * * * *"),
    ("@weekdays", "0 0 0 * * 1-5"),
    ("@weekends", "0 0 0 * * 0,6"),
];
const MONTHS: [&str; 12] =
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// The values of a field, one bit each.
#[derive(Clone, Copy, Debug, Default)]
struct Field {
    values: u64,
    /// `*`: does not restrict the day.
    any: bool,
    /// `L`: the last day of the month; `5L` in a weekday: its last Friday.
    last: bool,
    last_weekdays: u64,
}

impl Field {
    fn has(self, value: i64) -> bool {
        u32::try_from(value).is_ok_and(|v| v < 64 && self.values & (1 << v) != 0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Cron {
    second: Field,
    minute: Field,
    hour: Field,
    day: Field,
    month: Field,
    weekday: Field,
    /// `5#3`: the third Friday; 0 = every one.
    nth: i64,
}

fn number(text: &str) -> Option<u32> {
    text.parse().ok().filter(|_| text.bytes().all(|b| b.is_ascii_digit()))
}

fn field(text: &str, min: u32, max: u32, names: &[&str], weekday: bool) -> Option<Field> {
    let mut field = Field { any: text == "*" || text == "?", ..Field::default() };
    let mut text = text.to_ascii_lowercase().replace(['*', '?'], &format!("{min}-{max}"));
    for (i, name) in names.iter().enumerate() {
        // The first weekday is 0, the first month 1; so are the minima.
        text = text.replace(name, &(i + min as usize).to_string());
    }
    for atom in text.split(',') {
        if let Some(of) = atom.strip_suffix('l').filter(|_| max == 31 || weekday) {
            field.last = true;
            if weekday {
                field.last_weekdays |= 1 << (number(of).filter(|v| *v <= max)? % 7);
            }
            continue;
        }
        let (range, step) = match atom.split_once('/') {
            Some((range, step)) => (range, Some(number(step).filter(|s| *s > 0)?)),
            None => (atom, None),
        };
        let (from, to) = match range.split_once('-') {
            Some((from, to)) => (number(from)?, number(to)?),
            None => (number(range)?, if step.is_some() { max } else { number(range)? }),
        };
        if from < min || to > max || from > to {
            return None;
        }
        let mut values = 0;
        for value in (from..=to).step_by(step.unwrap_or(1) as usize) {
            // Sunday is 0 and 7.
            values |= 1u64 << if weekday { value % 7 } else { value };
        }
        // A value named twice is a mistake.
        if field.values & values != 0 {
            return None;
        }
        field.values |= values;
    }
    Some(field)
}

impl Cron {
    /// `None` also for a day that never comes, such as 31 February.
    pub fn parse(expression: &str) -> Option<Self> {
        let expression = MACROS.iter().find(|(name, _)| *name == expression).map_or(expression, |m| m.1);
        // An empty one is every minute, as it was.
        let expression = if expression.is_empty() { "0 * * * * *" } else { expression };
        let given: Vec<&str> = expression.split_whitespace().collect();
        let mut fields = ["0", "*", "*", "*", "*", "*"];
        let missing = fields.len().checked_sub(given.len()).filter(|_| !given.is_empty())?;
        fields[missing..].copy_from_slice(&given);
        let [second, minute, hour, day, month, weekday] = fields;

        let (weekday, nth) = match weekday.split_once('#') {
            Some((of, nth)) if !of.contains([',', '-', '/']) => {
                (of, i64::from(number(nth).filter(|n| (1..=5).contains(n))?))
            }
            Some(_) => return None,
            None => (weekday, 0),
        };
        let cron = Cron {
            second: field(second, 0, 59, &[], false)?,
            minute: field(minute, 0, 59, &[], false)?,
            hour: field(hour, 0, 23, &[], false)?,
            day: field(day, 1, 31, &[], false)?,
            month: field(month, 1, 12, &MONTHS, false)?,
            weekday: field(weekday, 0, 7, &WEEKDAYS, true)?,
            nth,
        };
        cron.comes().then_some(cron)
    }

    fn comes(&self) -> bool {
        const DAYS: [i64; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        !self.weekday.any
            || self.day.last
            || (1..=12)
                .zip(DAYS)
                .any(|(month, days)| self.month.has(month) && (1..=days).any(|day| self.day.has(day)))
    }

    fn on_day(&self, date: Date) -> bool {
        if !self.month.has(date.month().into()) {
            return false;
        }
        let (day, left) = (i64::from(date.day()), i64::from(date.days_in_month() - date.day()));
        let weekday = i64::from(date.weekday().to_sunday_zero_offset());
        let by_day = self.day.has(day) || (self.day.last && left == 0);
        let by_weekday = (self.weekday.has(weekday) && (self.nth == 0 || (day + 6) / 7 == self.nth))
            || (left < 7 && self.weekday.last_weekdays & (1 << weekday) != 0);
        match (self.day.any, self.weekday.any) {
            // Both restricted: either is enough.
            (false, false) => by_day || by_weekday,
            (true, false) => by_weekday,
            _ => by_day,
        }
    }

    /// The last slot before `now` that is no older than `reach_ms`. Walks real
    /// time back minute by minute: when the clock changes, an hour that comes
    /// twice has its slots twice and a skipped one has none, as in the old
    /// backend.
    pub fn latest_slot(&self, zone: &Zone, now: i64, reach_ms: i64) -> Option<i64> {
        let start = now - now.rem_euclid(MINUTE_MS);
        for back in 0..=reach_ms / MINUTE_MS {
            let minute = start - back * MINUTE_MS;
            let at = zone.at(minute);
            if !self.hour.has(at.hour().into())
                || !self.minute.has(at.minute().into())
                || !self.on_day(at.date())
            {
                continue;
            }
            let seconds = (0..60).rev().filter(|s| self.second.has(*s));
            if let Some(slot) = seconds.map(|s| minute + s * 1000).find(|slot| *slot < now) {
                return (now - slot <= reach_ms).then_some(slot);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY_MS: i64 = 24 * 60 * MINUTE_MS;

    fn latest(expression: &str, now: &str) -> Option<String> {
        let zone = Zone::new("Europe/Berlin").unwrap();
        let now = now.parse::<jiff::Timestamp>().unwrap().as_millisecond();
        let slot = Cron::parse(expression).unwrap().latest_slot(&zone, now, DAY_MS)?;
        Some(zone.at(slot).strftime("%m-%d %H:%M:%S%:z").to_string())
    }

    /// Expected values from `cron-parser` 5.10.1.
    #[test]
    fn what_can_be_set() {
        for good in [
            "0 2 * * 0",
            "*/15 1-5 * * mon-fri",
            "0 0 1,15 JAN,jul *",
            "30 0 2 * * 7",
            "@weekly",
            "0 0 L * *",
            "0 3 * * 5L",
            "0 3 * * 5#1",
            "0 0 31 2 1",
            "0 0 29 2 *",
            "0 0 ? * ?",
            "",
        ] {
            assert!(Cron::parse(good).is_some(), "{good}");
        }
        for bad in [
            "nope",
            "60 * * * *",
            "* 24 * * *",
            "0 0 31 2 *",
            "0 0 31 2,4 *",
            "0 0 0 * *",
            "0 0 * * 8",
            "1,1 * * * *",
            "5-1 * * * *",
            "*/0 * * * *",
            "0 0 * * 1-5#2",
            "0 0 * * L",
            "1 2 3 4 5 6 7",
            " ",
        ] {
            assert!(Cron::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_slot_before_now() {
        // Sunday, 6 December 2026, 02:00 in Berlin is 01:00 UTC.
        let weekly = "0 2 * * 0";
        assert_eq!(latest(weekly, "2026-12-06T01:00:00Z"), None, "not yet over");
        assert_eq!(latest(weekly, "2026-12-06T01:00:00.5Z").as_deref(), Some("12-06 02:00:00+01:00"));
        assert_eq!(latest(weekly, "2026-12-07T00:59:00Z").as_deref(), Some("12-06 02:00:00+01:00"));
        assert_eq!(latest(weekly, "2026-12-07T01:01:00Z"), None, "older than a day");
        assert_eq!(latest("30 */5 * * * *", "2026-12-06T10:05:10Z").as_deref(), Some("12-06 11:00:30+01:00"));
        assert_eq!(latest("0 0 L * *", "2026-11-30T10:00:00Z").as_deref(), Some("11-30 00:00:00+01:00"));
        assert_eq!(latest("0 3 * * 5L", "2026-12-25T10:00:00Z").as_deref(), Some("12-25 03:00:00+01:00"));
        assert_eq!(latest("0 3 * * 5#3", "2026-12-25T10:00:00Z"), None);
    }

    /// Both changes of the clock are on a Sunday at two, the default schedule.
    #[test]
    fn slots_when_the_clock_changes() {
        let weekly = "0 2 * * 0";
        assert_eq!(latest(weekly, "2026-03-29T05:00:00Z"), None);
        assert_eq!(latest(weekly, "2026-10-25T00:30:00Z").as_deref(), Some("10-25 02:00:00+02:00"));
        assert_eq!(latest(weekly, "2026-10-25T05:00:00Z").as_deref(), Some("10-25 02:00:00+01:00"));
    }
}
