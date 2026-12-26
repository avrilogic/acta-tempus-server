//! The rules of the constitution as a test. The crates draw most borders: an
//! area cannot use what its Cargo.toml does not name. This test guards those
//! lists and the tables with a single write path. A failing test means the code
//! is in the wrong place. Widening a rule is a change of the constitution, not
//! a fix.
#![allow(clippy::unwrap_used, reason = "test code: a panic is the failed test")]

use std::fs;
use std::path::{Path, PathBuf};

/// What the pure rules may depend on: nothing that does input or output.
const RULES: &[&str] = &["jiff", "serde", "serde_json", "url"];

/// What the rules get as a value from their caller instead.
const NOT_IN_RULES: &[&str] =
    &["Timestamp::now", "Zoned::now", "SystemTime", "Instant::now", "std::fs", "std::net", "std::env"];

/// Which areas an area may use, beside `rules` and `platform`.
const AREAS: &[(&str, &[&str])] = &[
    ("rules", &[]),
    ("platform", &[]),
    ("accounts", &[]),
    ("agents", &[]),
    ("entries", &["accounts"]),
    ("leave", &["accounts"]),
    ("worktime", &["accounts", "entries", "leave"]),
    ("files", &["accounts", "agents"]),
    ("signup", &["accounts", "entries"]),
    ("mcp", &["agents", "entries", "worktime"]),
    ("server", &["accounts", "agents", "entries", "files", "leave", "mcp", "signup", "worktime"]),
];

/// Tables with one write path (history, marker and undo hang on it), and the
/// files that may write them. The demo data stands before any history, and
/// deleting a person takes their rows along.
const WRITE_PATHS: &[(&[&str], &[&str])] = &[
    (
        &["time_entries", "entry_changes"],
        &["entries/src/entry_store.rs", "accounts/src/deletion.rs", "signup/src/demo.rs"],
    ),
    (
        &["customers", "projects", "activities", "master_data_changes"],
        &["entries/src/master_data.rs", "signup/src/demo.rs"],
    ),
    (&["sessions"], &["accounts/src/auth.rs", "accounts/src/account_lock.rs", "platform/src/session.rs"]),
];

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Every Rust file of the areas with its path below crates/, without comments
/// and without tests.
fn sources() -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut open: Vec<PathBuf> = AREAS.iter().map(|(area, _)| crates().join(area).join("src")).collect();
    while let Some(next) = open.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
                continue;
            }
            let name = path.strip_prefix(crates()).unwrap().to_string_lossy().replace('\\', "/");
            if !name.ends_with(".rs") || name.ends_with("/tests.rs") || name.ends_with("/testdb.rs") {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            let code: Vec<&str> = text
                .lines()
                .take_while(|l| l.trim() != "#[cfg(test)]")
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect();
            found.push((name, code.join("\n")));
        }
    }
    assert!(found.len() > 50, "the test looks in the wrong place");
    found
}

/// The names below `[dependencies]` in the Cargo.toml of an area.
fn dependencies(area: &str) -> Vec<String> {
    let manifest = fs::read_to_string(crates().join(area).join("Cargo.toml")).unwrap().replace("\r\n", "\n");
    let (_, rest) = manifest.split_once("\n[dependencies]\n").unwrap();
    rest.split("\n[")
        .next()
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split(['.', ' ', '=']).next().unwrap().to_owned())
        .collect()
}

/// Whether the code writes the table: SQL with its name after the verb.
fn writes(code: &str, table: &str) -> bool {
    let code = code.to_lowercase();
    let words: Vec<&str> =
        code.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).collect();
    words.windows(3).any(|w| match w {
        ["insert", "into", t] | ["delete", "from", t] => *t == table,
        ["update", t, "set" | "as" | "e" | "p"] => *t == table,
        _ => false,
    })
}

#[test]
fn the_rules_do_no_input_or_output() {
    for name in dependencies("rules") {
        assert!(RULES.contains(&name.as_str()), "acta-rules depends on {name}: hand the value in instead");
    }
    for (name, code) in sources().iter().filter(|(name, _)| name.starts_with("rules/")) {
        for word in NOT_IN_RULES {
            assert!(!code.contains(word), "{name} uses {word}: the caller hands it in");
        }
    }
}

#[test]
fn an_area_uses_only_the_areas_below_it() {
    let on_disk = fs::read_dir(crates()).unwrap().filter(|e| e.as_ref().unwrap().path().is_dir()).count();
    assert_eq!(on_disk, AREAS.len(), "a new crate needs its line in AREAS");
    for (area, allowed) in AREAS {
        for name in dependencies(area) {
            let Some(other) = name.strip_prefix("acta-") else { continue };
            let base = other == "rules" || (other == "platform" && *area != "rules");
            assert!(base || allowed.contains(&other), "acta-{area} depends on {name}");
        }
    }
}

#[test]
fn some_tables_have_one_write_path() {
    let sources = sources();
    let mut broken = Vec::new();
    for (tables, files) in WRITE_PATHS {
        for (name, code) in sources.iter().filter(|(name, _)| !files.contains(&name.as_str())) {
            broken.extend(tables.iter().filter(|t| writes(code, t)).map(|t| format!("{name} writes {t}")));
        }
    }
    assert!(broken.is_empty(), "\n{}", broken.join("\n"));
}

/// Areas talk to the port `platform/src/db/`, so that a statement goes to either
/// database. `#[sqlx(…)]` on a row only names its columns.
#[test]
fn only_the_port_knows_a_driver() {
    for (name, code) in sources().iter().filter(|(name, _)| !name.starts_with("platform/src/db/")) {
        // The name of a log target.
        let code = code.replace("sqlx::postgres::notice", "");
        assert!(!code.contains("sqlx::"), "{name} uses sqlx: call acta_platform::db instead");
    }
}

/// The search itself, so that nobody loosens it by accident.
#[test]
fn what_counts_as_writing() {
    assert!(writes("db::query(\"insert into time_entries (id)\")", "time_entries"));
    assert!(writes("\"UPDATE time_entries set x = 1\"", "time_entries"));
    assert!(writes("\"delete from\n   time_entries where id = $1\"", "time_entries"));
    assert!(!writes("\"select 1 from time_entries for update\"", "time_entries"));
    assert!(!writes("\"insert into time_entries_x (id)\"", "time_entries"));
}
