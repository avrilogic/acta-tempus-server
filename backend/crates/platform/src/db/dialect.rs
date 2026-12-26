//! PostgreSQL's words in SQLite's. A closed list: what is not here stays as it
//! is, and SQLite refuses it when `tests/statements.rs` prepares every statement
//! of the program.
//!
//! | PostgreSQL                          | SQLite                                    |
//! | ----------------------------------- | ----------------------------------------- |
//! | `x::text`, `$1::text[]`             | `x`, `$1` (values carry their type)       |
//! | `x = any($1)`                       | `x in (select value from json_each($1))`  |
//! | `unnest($1::text[], …) r (a, b)`    | `json_each` of each list, joined by place |
//! | `jsonb_build_object`, `jsonb_agg` … | `json_object`, `json_group_array` …       |
//! | `for update`, `for share` …         | nothing: only one transaction writes      |
//! | `greatest(a, b)`, `least(a, b)`     | `max(a, b)`, `min(a, b)`                  |
//! | `collate "C"`                       | `collate binary`                          |
//! | `limit $1`, null for all            | `limit coalesce($1, -1)`                  |
//!
//! `greatest` and `least` leave nulls out, `max` and `min` do not: their values
//! must not be null. A cast to a number with a fraction is not in the list,
//! because it changes the value: `cast(x as double precision)` is said alike in
//! both.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

/// Casts that only name the type.
const NAMES_ONLY: &[&str] =
    &["text", "int", "int4", "integer", "bigint", "int8", "bool", "boolean", "json", "jsonb", "timestamptz"];

/// Functions with another name; both take the same values.
const FUNCTIONS: &[(&str, &str)] = &[
    ("greatest(", "max("),
    ("least(", "min("),
    ("jsonb_build_object(", "json_object("),
    ("jsonb_agg(", "json_group_array("),
    ("jsonb_array_elements(", "json_each("),
    ("jsonb_array_elements_text(", "json_each("),
];

const ROW_LOCKS: &[&str] = &["for update", "for no key update", "for share", "for key share"];

/// The statement for SQLite; translated once and kept.
pub fn cached(sql: &str) -> Arc<str> {
    static KNOWN: LazyLock<RwLock<HashMap<Box<str>, Arc<str>>>> = LazyLock::new(RwLock::default);
    if let Some(known) = KNOWN.read().unwrap_or_else(PoisonError::into_inner).get(sql) {
        return known.clone();
    }
    let translated: Arc<str> = to_sqlite(sql).into();
    KNOWN.write().unwrap_or_else(PoisonError::into_inner).insert(sql.into(), translated.clone());
    translated
}

pub fn to_sqlite(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len() + 32);
    let mut rest = sql;
    while let Some(c) = rest.chars().next() {
        let word_start = !out.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        if c == '\'' {
            // Text: up to the closing quote; a doubled one just starts the next text.
            let end = rest[1..].find('\'').map_or(rest.len(), |i| i + 2);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
        } else if let Some(after) = rest.strip_prefix("::").and_then(cast) {
            rest = after;
        } else if let Some((list, after)) = rest.strip_prefix("= any(").and_then(parameter) {
            out.push_str(&format!("in (select value from json_each({list}))"));
            rest = after;
        } else if let Some(after) = word_start.then(|| row_lock(rest)).flatten() {
            rest = after;
        } else if let Some((table, after)) = word_start.then(|| unnest(rest)).flatten() {
            out.push_str(&table);
            rest = after;
        } else if let Some((name, after)) = word_start.then(|| function(rest)).flatten() {
            out.push_str(name);
            rest = after;
        } else if let Some((name, after)) =
            word_start.then(|| rest.strip_prefix("limit ").and_then(value)).flatten()
        {
            out.push_str(&format!("limit coalesce({name}, -1)"));
            rest = after;
        } else if let Some(after) = rest.strip_prefix("collate \"C\"") {
            out.push_str("collate binary");
            rest = after;
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

fn word(sql: &str) -> (&str, &str) {
    let end = sql.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(sql.len());
    sql.split_at(end)
}

/// After the type of a cast that only names it.
fn cast(sql: &str) -> Option<&str> {
    let (name, after) = word(sql);
    NAMES_ONLY.contains(&name).then(|| after.strip_prefix("[]").unwrap_or(after))
}

fn function(sql: &str) -> Option<(&'static str, &str)> {
    FUNCTIONS.iter().find_map(|(postgres, sqlite)| Some((*sqlite, sql.strip_prefix(postgres)?)))
}

/// `$3::text[]` → `$3` and what follows.
fn value(sql: &str) -> Option<(&str, &str)> {
    let digits = sql.strip_prefix('$')?;
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    let (name, after) = sql.split_at(end + 1);
    Some((name, after.strip_prefix("::").and_then(cast).unwrap_or(after)))
}

/// The same with a closing bracket.
fn parameter(sql: &str) -> Option<(&str, &str)> {
    let (name, after) = value(sql)?;
    Some((name, after.strip_prefix(')')?))
}

/// `unnest($1::text[], $2::text[]) with ordinality r (id, name, n)`: the lists
/// as a table, one row per place. The columns have the names the statement gives.
fn unnest(sql: &str) -> Option<(String, &str)> {
    let mut rest = sql.strip_prefix("unnest(")?;
    let mut lists = Vec::new();
    loop {
        let (list, after) = value(rest)?;
        lists.push(list);
        if let Some(after) = after.strip_prefix(')') {
            rest = after;
            break;
        }
        rest = after.strip_prefix(',')?.trim_start();
    }
    let counted = rest.strip_prefix(" with ordinality");
    let named = counted.unwrap_or(rest).trim_start();
    let named = named.strip_prefix("as ").unwrap_or(named).trim_start();
    let (alias, after) = match word(named) {
        ("where" | "order" | "on" | "join", _) => ("", rest),
        found => found,
    };
    // The names in brackets; without them a single column is called like the table.
    let (columns, after) = match after.trim_start().strip_prefix('(').and_then(|names| names.split_once(')'))
    {
        Some((names, after)) if !alias.is_empty() => (names.split(',').map(str::trim).collect(), after),
        _ => (vec![alias; usize::from(!alias.is_empty())], after),
    };
    let mut table = String::from("(select ");
    for i in 0..lists.len() + usize::from(counted.is_some()) {
        let place = if i < lists.len() { format!("l{i}.value") } else { "l0.key + 1".to_owned() };
        let name = columns.get(i).map(|name| format!(" as {name}")).unwrap_or_default();
        table.push_str(&format!("{}{place}{name}", if i > 0 { ", " } else { "" }));
    }
    for (i, list) in lists.iter().enumerate() {
        table.push_str(&match i {
            0 => format!(" from json_each({list}) l0"),
            _ => format!(" join json_each({list}) l{i} on l{i}.key = l0.key"),
        });
    }
    table.push(')');
    if alias.is_empty() {
        return Some((table, rest));
    }
    table.push_str(&format!(" {alias}"));
    Some((table, after))
}

/// After `for update`, `for update of x` and the like.
fn row_lock(sql: &str) -> Option<&str> {
    let after = ROW_LOCKS.iter().find_map(|lock| sql.strip_prefix(lock))?;
    if after.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
        return None;
    }
    Some(after.strip_prefix(" of ").map_or(after, |table| word(table).1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_that_only_sound_different() {
        for (postgres, sqlite) in [
            ("select count(*)::int from t", "select count(*) from t"),
            (
                "where $1::text[] is null or id = any($1)",
                "where $1 is null or id in (select value from json_each($1))",
            ),
            ("where id = any($12::text[]) and x", "where id in (select value from json_each($12)) and x"),
            ("select * from t where id = $1 for update", "select * from t where id = $1 "),
            ("where i.token = $1 for update of i", "where i.token = $1 "),
            ("(select id from u for share) x", "(select id from u ) x"),
            ("greatest(a, 1) + least(b, 2)", "max(a, 1) + min(b, 2)"),
            ("order by id collate \"C\"", "order by id collate binary"),
            ("order by id limit $5 offset $6", "order by id limit coalesce($5, -1) offset $6"),
            ("order by id limit 1", "order by id limit 1"),
            ("jsonb_build_object('a', jsonb_agg(x))", "json_object('a', json_group_array(x))"),
            (
                "select k from unnest($1::text[]) k",
                "select k from (select l0.value as k from json_each($1) l0) k",
            ),
            (
                "from unnest($1::text[], $2) with ordinality as r (id, name, n) where",
                "from (select l0.value as id, l1.value as name, l0.key + 1 as n from json_each($1) l0 \
                 join json_each($2) l1 on l1.key = l0.key) r where",
            ),
        ] {
            assert_eq!(to_sqlite(postgres), sqlite);
        }
    }

    #[test]
    fn everything_else_stays() {
        for sql in [
            "select 'a::text for update', 'it''s = any($1)'",
            "select x::double precision",
            "select x::numeric",
            "update t as x set a = $1",
            "insert into t (note) values ('Größe — ok')",
        ] {
            assert_eq!(to_sqlite(sql), sql);
        }
    }
}
