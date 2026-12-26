//! What the program says to the person who started it, in their language.

use std::sync::LazyLock;

/// The German text for people with a German computer, else the English one.
pub fn say<'a>(german: &'a str, english: &'a str) -> &'a str {
    static GERMAN: LazyLock<bool> =
        LazyLock::new(|| sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("de")));
    if *GERMAN { german } else { english }
}
