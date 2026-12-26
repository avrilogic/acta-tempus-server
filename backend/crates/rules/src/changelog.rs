//! CHANGELOG.md (English) or CHANGELOG.de.md read into versions for the "Was
//! ist neu" page (its twin: `webui/src/lib/changelog.ts`). The files follow a small part of
//! Markdown: `## [version] – date`, `### Section`, list items `- text` with
//! indented continuation lines, and inside a text `**strong**` and `` `code` ``.
//! Anything else under a version is kept as a plain paragraph. Nothing here
//! produces HTML: the page renders the spans as text (docu/release.md).

use serde::Serialize;

use crate::agent::text::{is_space, trim};

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ChangelogSpan {
    pub text: String,
    #[serde(skip_serializing_if = "is_false")]
    pub strong: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub code: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ChangelogSection {
    /// Empty for text before the first `###` of a version.
    pub title: String,
    pub items: Vec<Vec<ChangelogSpan>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChangelogVersion {
    pub version: String,
    /// `YYYY-MM-DD`, or `None` when the heading has none.
    pub date: Option<String>,
    pub sections: Vec<ChangelogSection>,
}

/// Headings of the not yet released part; the page leaves it out.
const UNRELEASED: [&str; 2] = ["unveröffentlicht", "unreleased"];

/// Splits a text into plain, strong and code spans.
pub fn changelog_spans(text: &str) -> Vec<ChangelogSpan> {
    let mut parts = Vec::new();
    let (mut plain, mut at) = (0, 0);
    while at < text.len() {
        match marked(&text[at..]) {
            Some(len) => {
                parts.extend([&text[plain..at], &text[at..at + len]]);
                at += len;
                plain = at;
            }
            None => at += text[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    parts.push(&text[plain..]);
    parts.into_iter().filter(|part| !part.is_empty()).map(span).collect()
}

/// Length of a `**strong**` or `` `code` `` at the front.
fn marked(s: &str) -> Option<usize> {
    ["**", "`"].into_iter().find_map(|mark| {
        let inner = s.strip_prefix(mark)?;
        let len = inner.find(&mark[..1])?;
        (len > 0 && inner[len..].starts_with(mark)).then_some(len + 2 * mark.len())
    })
}

fn span(part: &str) -> ChangelogSpan {
    let within = |mark: &str| part.strip_prefix(mark)?.strip_suffix(mark).filter(|inner| !inner.is_empty());
    let (strong, code) = (within("**"), within("`"));
    ChangelogSpan {
        text: strong.or(code).unwrap_or(part).to_owned(),
        strong: strong.is_some(),
        code: strong.is_none() && code.is_some(),
    }
}

/// What follows a mark and at least one space.
fn after<'a>(line: &'a str, mark: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(mark)?;
    let text = rest.trim_start_matches(is_space);
    (text.len() < rest.len()).then_some(text)
}

/// `## [1.2.0] – 2026-12-20` → version and date.
fn version_heading(line: &str) -> Option<(&str, Option<&str>)> {
    let (version, rest) = after(line, "##")?.strip_prefix('[')?.split_once(']')?;
    let rest = trim(rest);
    let date = match rest.strip_prefix(['–', '—', '-']) {
        Some(date) => Some(trim(date)).filter(|d| is_iso_date(d)),
        None => None,
    };
    (!version.is_empty() && (rest.is_empty() || date.is_some())).then_some((trim(version), date))
}

fn is_iso_date(s: &str) -> bool {
    s.len() == 10
        && s.bytes().enumerate().all(|(i, b)| if matches!(i, 4 | 7) { b == b'-' } else { b.is_ascii_digit() })
}

/// Ends the item being read; text before the first `###` gets a section
/// without a title.
fn flush(versions: &mut [ChangelogVersion], item: &mut Option<String>) {
    let (Some(version), Some(text)) = (versions.last_mut(), item.take()) else { return };
    if version.sections.is_empty() {
        version.sections.push(ChangelogSection::default());
    }
    if let Some(section) = version.sections.last_mut() {
        section.items.push(changelog_spans(trim(&text)));
    }
}

/// The released versions of a changelog, newest first as written in the file.
pub fn parse_changelog(markdown: &str) -> Vec<ChangelogVersion> {
    let mut versions: Vec<ChangelogVersion> = Vec::new();
    let mut item: Option<String> = None;
    for line in markdown.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)) {
        if let Some((version, date)) = version_heading(line) {
            flush(&mut versions, &mut item);
            versions.push(ChangelogVersion {
                version: version.to_owned(),
                date: date.map(str::to_owned),
                sections: Vec::new(),
            });
            continue;
        }
        if versions.is_empty() {
            continue; // title and introduction of the file
        }
        if let Some(title) = after(line, "###").map(trim).filter(|title| !title.is_empty()) {
            let title = title.to_owned();
            flush(&mut versions, &mut item);
            if let Some(version) = versions.last_mut() {
                version.sections.push(ChangelogSection { title, items: Vec::new() });
            }
        } else if trim(line).is_empty() {
            flush(&mut versions, &mut item);
        } else if let Some(text) = after(line, "-").or_else(|| after(line, "*")) {
            flush(&mut versions, &mut item);
            item = Some(text.to_owned());
        } else if let Some(item) = &mut item {
            item.push(' ');
            item.push_str(trim(line));
        } else {
            item = Some(trim(line).to_owned());
        }
    }
    flush(&mut versions, &mut item);

    versions.retain(|v| !UNRELEASED.contains(&v.version.to_lowercase().as_str()));
    for version in &mut versions {
        version.sections.retain(|s| !s.items.is_empty());
    }
    versions
}

/// `0.2.0+2e3721d` → `0.2.0`: the release a build belongs to.
pub fn release_of(app_version: &str) -> &str {
    app_version.split('+').next().unwrap_or(app_version)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = include_str!("../../../../CHANGELOG.md");
    const FILE_DE: &str = include_str!("../../../../CHANGELOG.de.md");
    const PACKAGE: &str = include_str!("../../../../webui/package.json");

    fn plain(text: &str) -> ChangelogSpan {
        ChangelogSpan { text: text.into(), ..Default::default() }
    }

    #[test]
    fn reads_versions_sections_and_items_leaves_out_the_unreleased_part() {
        let versions = parse_changelog(
            &[
                "# Changelog",
                "Intro text.",
                "## [Unveröffentlicht]",
                "",
                "## [1.1.0] – 2026-12-20",
                "### Neu",
                "- **Agenten:** legen Kunden an,",
                "  auch mit `requestId`.",
                "- Zweiter Punkt",
                "### Behoben",
                "- Ein Fehler",
                "## [1.0.0] – 2026-12-01",
                "Erste Version.",
            ]
            .join("\r\n"),
        );
        let headings: Vec<_> = versions.iter().map(|v| (v.version.as_str(), v.date.as_deref())).collect();
        assert_eq!(headings, [("1.1.0", Some("2026-12-20")), ("1.0.0", Some("2026-12-01"))]);
        let sections: Vec<_> =
            versions[0].sections.iter().map(|s| (s.title.as_str(), s.items.len())).collect();
        assert_eq!(sections, [("Neu", 2), ("Behoben", 1)]);
        assert_eq!(
            versions[0].sections[0].items[0],
            [
                ChangelogSpan { strong: true, ..plain("Agenten:") },
                plain(" legen Kunden an, auch mit "),
                ChangelogSpan { code: true, ..plain("requestId") },
                plain("."),
            ]
        );
        assert_eq!(
            versions[1].sections,
            [ChangelogSection { title: String::new(), items: vec![vec![plain("Erste Version.")]] }]
        );
    }

    #[test]
    fn a_lone_asterisk_stays_text() {
        assert_eq!(changelog_spans("a * b ** c"), [plain("a * b ** c")]);
    }

    #[test]
    fn the_build_version_names_its_release() {
        assert_eq!(release_of("0.2.0+2e3721d"), "0.2.0");
        assert_eq!(release_of("0.2.0"), "0.2.0");
    }

    #[test]
    fn the_changelog_has_a_dated_section_for_the_version_in_package_json() {
        let package: serde_json::Value = serde_json::from_str(PACKAGE).unwrap();
        let versions = parse_changelog(FILE);
        let current = versions.iter().find(|v| v.version == package["version"]).unwrap();
        assert!(current.date.is_some() && !current.sections.is_empty());
    }

    #[test]
    fn the_english_and_the_german_changelog_have_the_same_versions_and_dates() {
        let versions = |text| -> Vec<_> {
            parse_changelog(text).into_iter().map(|v| (v.version, v.date, v.sections.len())).collect()
        };
        assert_eq!(versions(FILE_DE), versions(FILE));
        // Both keep a part for what is not released yet.
        assert!(FILE.lines().any(|line| line.starts_with("## [Unreleased]")));
        assert!(FILE_DE.lines().any(|line| line.starts_with("## [Unveröffentlicht]")));
    }
}
