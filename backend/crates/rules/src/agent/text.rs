//! Descriptions, and what JavaScript means by a text's length, its cut and its
//! white space: limits must come out the same for the browser and for rows the
//! old backend wrote.

use super::{AgentReason, AgentRuleError};
use crate::i18n::Text;
use crate::text;

/// Longest description an agent may write (specs/013 R15).
pub const MAX_DESCRIPTION: usize = 2000;

/// `string.length`: UTF-16 units.
pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// `string.slice(0, max)`, but never half a character.
pub fn cut(s: &str, max: usize) -> &str {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        units += c.len_utf16();
        if units > max {
            return &s[..i];
        }
    }
    s
}

/// `\s` of JavaScript: with the byte order mark, without U+0085.
pub fn is_space(c: char) -> bool {
    c == '\u{FEFF}' || (c != '\u{85}' && c.is_whitespace())
}

/// `string.trim()`.
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// `string.replace(/\s+/g, ' ')`.
pub fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_space = false;
    for c in s.chars() {
        let space = is_space(c);
        if !space {
            out.push(c);
        } else if !in_space {
            out.push(' ');
        }
        in_space = space;
    }
    out
}

/// Line breaks and tabs are text; every other control character is not.
pub fn has_control(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' | '\x7F'))
}

/// `String(number)`: whole numbers without a fraction, an exponent only from
/// 1e21 up and below 1e-6.
pub fn number(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return if x == 0.0 { "0".into() } else { x.to_string() };
    }
    // The shortest digits that read back as the same number, as in JavaScript.
    let shortest = format!("{:e}", x.abs());
    let (mantissa, exponent) = shortest.split_once('e').unwrap_or((&shortest, "0"));
    let digits = mantissa.replace('.', "");
    let point = exponent.parse::<i32>().unwrap_or(0) + 1;
    let zeros = |n: i32| "0".repeat(usize::try_from(n).unwrap_or(0));
    let len = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    let body = match point {
        22.. | ..=-6 => {
            let sign = if point > 0 { '+' } else { '-' };
            let (first, rest) = digits.split_at(1);
            let dot = if rest.is_empty() { "" } else { "." };
            format!("{first}{dot}{rest}e{sign}{}", (point - 1).abs())
        }
        p if p >= len => format!("{digits}{}", zeros(p - len)),
        p if p > 0 => {
            let (whole, fraction) = digits.split_at(usize::try_from(p).unwrap_or(0));
            format!("{whole}.{fraction}")
        }
        p => format!("0.{}{digits}", zeros(-p)),
    };
    if x < 0.0 { format!("-{body}") } else { body }
}

/// The description as it will be stored, or a refusal; never cut silently.
pub fn check_description(text: &str) -> Result<String, AgentRuleError> {
    let value = trim(text);
    let length = utf16_len(value);
    if length > MAX_DESCRIPTION {
        return Err(AgentRuleError::new(
            AgentReason::Invalid,
            text!(
                "Die Beschreibung ist länger als {MAX_DESCRIPTION} Zeichen.",
                "The description is longer than {MAX_DESCRIPTION} characters."
            ),
        )
        .with("max", MAX_DESCRIPTION)
        .with("length", length));
    }
    if has_control(value) {
        return Err(AgentRuleError::new(
            AgentReason::Invalid,
            Text::new(
                "Die Beschreibung enthält Steuerzeichen.",
                "The description contains control characters.",
            ),
        ));
    }
    Ok(value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trimmed_up_to_2000_characters_no_control_characters_but_line_breaks_and_tabs() {
        let reason = |s: &str| check_description(s).map_err(|e| e.reason);
        assert_eq!(reason("  Review MR !42\n\tTests  ").unwrap(), "Review MR !42\n\tTests");
        assert_eq!(utf16_len(&reason(&"x".repeat(MAX_DESCRIPTION)).unwrap()), MAX_DESCRIPTION);
        assert_eq!(reason(&"x".repeat(MAX_DESCRIPTION + 1)), Err(AgentReason::Invalid));
        assert_eq!(reason("bell\u{7}"), Err(AgentReason::Invalid));
        assert_eq!(reason("esc\u{1b}[31m"), Err(AgentReason::Invalid));
        assert_eq!(reason("").unwrap(), "");
    }

    #[test]
    fn lengths_and_white_space_are_those_of_javascript() {
        assert_eq!(utf16_len("a😀ü"), 4);
        assert_eq!((cut("a😀b", 1), cut("a😀b", 2), cut("a😀b", 3), cut("ab", 5)), ("a", "a", "a😀", "ab"));
        // 1001 emojis are 2002 units.
        assert!(check_description(&"😀".repeat(1000)).is_ok());
        assert!(check_description(&"😀".repeat(1001)).is_err());
        assert_eq!(trim("\u{FEFF}\u{A0}\u{2003} a\u{85}\u{3000}"), "a\u{85}");
        assert_eq!(collapse_spaces("a \t\u{A0}b\nc"), "a b c");
    }

    #[test]
    fn numbers_print_as_in_javascript() {
        for (x, s) in [
            (0.0, "0"),
            (-0.0, "0"),
            (120.0, "120"),
            (-2.5, "-2.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (0.000001, "0.000001"),
            (1.5e-7, "1.5e-7"),
            (123456789012345680000.0, "123456789012345680000"),
            (1e21, "1e+21"),
        ] {
            assert_eq!(number(x), s);
        }
    }
}
