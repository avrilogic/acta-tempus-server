//! Days and numbers of leave in the reader's notation, letter for letter what
//! `Intl` writes in the browser for `de` and `en`.

use jiff::civil::Date;

use crate::i18n::AppLocale;

/// Two-letter weekday labels, Monday first.
pub fn iso_weekday_labels(locale: AppLocale) -> [&'static str; 7] {
    match locale {
        AppLocale::De => ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"],
        AppLocale::En => ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"],
    }
}

/// "Mo–Fr", "Mo–Do", "Mo, Mi, Fr".
pub fn format_work_days(days: &[i32], locale: AppLocale) -> String {
    let labels = iso_weekday_labels(locale);
    let label = |day: i32| usize::try_from(day - 1).ok().and_then(|i| labels.get(i)).copied().unwrap_or("");
    let mut sorted = days.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let groups: Vec<String> = sorted
        .chunk_by(|a, b| a + 1 == *b)
        .map(|group| match group {
            [first, _, .., last] => format!("{}–{}", label(*first), label(*last)),
            _ => group.iter().map(|&day| label(day)).collect::<Vec<_>>().join(", "),
        })
        .collect();
    groups.join(", ")
}

/// Leave days with up to two decimals: 2,5 / 2.5.
pub fn format_days(value: f64, locale: AppLocale) -> String {
    let (group, decimal) = match locale {
        AppLocale::De => ('.', ','),
        AppLocale::En => (',', '.'),
    };
    // `Intl` rounds the shortest decimal form, half away from zero: 1.005 is 1.01.
    let text = value.abs().to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let digit = |i: usize| fraction.as_bytes().get(i).map_or(0, |b| u128::from(b.saturating_sub(b'0')));
    let hundredths = whole.parse::<u128>().unwrap_or(0).saturating_mul(100)
        + digit(0) * 10
        + digit(1)
        + u128::from(digit(2) >= 5);

    let mut out = String::new();
    if value.is_sign_negative() {
        out.push('-');
    }
    let whole = (hundredths / 100).to_string();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(group);
        }
        out.push(c);
    }
    let fraction = format!("{:02}", hundredths % 100);
    let fraction = fraction.trim_end_matches('0');
    if !fraction.is_empty() {
        out.push(decimal);
        out.push_str(fraction);
    }
    out
}

/// 24.12.2026 / 12/24/2026.
pub fn format_day_key(day: Date, locale: AppLocale) -> String {
    match locale {
        AppLocale::De => day.strftime("%d.%m.%Y").to_string(),
        AppLocale::En => day.strftime("%m/%d/%Y").to_string(),
    }
}

/// 24.12. / 12/24, without the year.
pub fn format_day_month(day: Date, locale: AppLocale) -> String {
    match locale {
        AppLocale::De => day.strftime("%d.%m.").to_string(),
        AppLocale::En => day.strftime("%m/%d").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::AppLocale::{De, En};
    use super::*;
    use crate::leave::fixtures::d;

    /// The expected texts are what Node's `Intl` printed.
    #[test]
    fn writes_what_intl_writes() {
        for (value, de, en) in [
            (2.5, "2,5", "2.5"),
            (0.125, "0,13", "0.13"),
            (1.005, "1,01", "1.01"),
            (1.00499, "1", "1"),
            (-1234.5, "-1.234,5", "-1,234.5"),
            (-0.001, "-0", "-0"),
            (4.17, "4,17", "4.17"),
            (1e6, "1.000.000", "1,000,000"),
            (30.0, "30", "30"),
        ] {
            assert_eq!((format_days(value, De).as_str(), format_days(value, En).as_str()), (de, en));
        }
        assert_eq!(format_day_key(d("2026-12-04"), De), "04.12.2026");
        assert_eq!(format_day_key(d("2026-12-04"), En), "12/04/2026");
        assert_eq!(format_day_month(d("2026-12-04"), De), "04.12.");
        assert_eq!(format_day_month(d("2026-12-04"), En), "12/04");
        assert_eq!(format_work_days(&[5, 1, 2, 3, 4], De), "Mo–Fr");
        assert_eq!(format_work_days(&[1, 2, 4, 7], En), "Mo, Tu, Th, Su");
    }
}
