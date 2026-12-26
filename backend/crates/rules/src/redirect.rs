//! Where the login may send people (its twin: `webui/src/lib/safe-redirect.ts`).

/// A `redirectTo` value if it is a path of this app, never another origin
/// (open redirect). Browsers drop tabs and line breaks from an address and
/// read `\` as `/`, so `/<tab>/other.site` would leave the app too: no control
/// character and no backslash gets through.
pub fn safe_redirect(value: Option<&str>) -> Option<&str> {
    value.filter(|v| {
        v.starts_with('/') && !v.starts_with("//") && !v.contains(|c: char| c == '\\' || c.is_control())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_paths_of_this_app() {
        for path in ["/", "/time", "/join/abc123", "/reports?from=2026-12-01&to=2026-12-31#sum"] {
            assert_eq!(safe_redirect(Some(path)), Some(path));
        }
    }

    #[test]
    fn refuses_what_would_open_another_site() {
        for value in [
            "/\t/evil.test",
            "/\n/evil.test",
            "/\r/evil.test",
            "\t//evil.test",
            "/\\evil.test",
            "/\t\\evil.test",
            "\\\\evil.test",
            "//evil.test",
            "https://evil.test",
        ] {
            assert_eq!(safe_redirect(Some(value)), None, "{value:?}");
        }
    }

    #[test]
    fn refuses_every_other_control_character_an_empty_and_a_missing_value() {
        for c in ('\0'..' ').chain(['\u{7f}']) {
            assert_eq!(safe_redirect(Some(&format!("/time{c}"))), None, "{c:?}");
        }
        assert_eq!(safe_redirect(Some("")), None);
        assert_eq!(safe_redirect(None), None);
    }
}
