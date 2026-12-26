//! Every statement that stands in the code as one text, asked of the database of
//! the tests: does it understand it, are the tables and columns there? On SQLite
//! this shows what `platform/src/db/dialect.rs` does not know yet. Statements put
//! together from pieces are left to the tests of their area.
#![allow(clippy::unwrap_used, reason = "test code: a panic is the failed test")]

use std::path::Path;

use acta_platform::testdb;

#[tokio::test]
async fn the_database_understands_every_statement() {
    let mut statements = vec![];
    collect(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/..")), &mut statements);
    assert!(statements.len() > 250, "only {} found: does the search still work?", statements.len());
    testdb::with(async |app| {
        let mut refused = vec![];
        for (file, sql) in statements {
            // Taken once per process and never given back: this is a test.
            if let Err(e) = app.db.prepare(String::leak(sql.clone())).await {
                refused.push(format!("{file}: {e}\n{sql}"));
            }
        }
        assert!(refused.is_empty(), "{} refused:\n\n{}", refused.len(), refused.join("\n\n"));
    })
    .await;
}

/// The statements of all crates but their tests and the drivers.
fn collect(folder: &Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            if !name.ends_with("/tests") && !name.ends_with("/src/db") {
                collect(&path, found);
            }
        } else if name.ends_with(".rs") && !name.ends_with("/tests.rs") && !name.ends_with("/testdb.rs") {
            let source = std::fs::read_to_string(&path).unwrap();
            let source = source.split("#[cfg(test)]").next().unwrap();
            let file = name.rsplit("/../").next().unwrap();
            found.extend(statements_in(source).into_iter().map(|sql| (file.to_owned(), sql)));
        }
    }
}

fn statements_in(source: &str) -> Vec<String> {
    let mut found = vec![];
    let mut rest = source;
    while let Some(start) = rest.find(['"', '\'', '/']) {
        let before = &rest[..start];
        let text = &rest[start..];
        if text.starts_with("//") {
            rest = text.split_once('\n').map_or("", |(_, after)| after);
            continue;
        }
        if !text.starts_with('"') {
            // A character like '"' or a lifetime.
            let len = if text.starts_with("'\"'") || text.starts_with("'/'") { 3 } else { 1 };
            rest = &text[len..];
            continue;
        }
        let (literal, after) = literal(&text[1..]);
        let whole = !before.trim_end().ends_with("concat!(") && !before.trim_end().ends_with("format!(");
        let verb = literal.split_whitespace().next().unwrap_or_default();
        let is_sql = matches!(verb, "select" | "insert" | "update" | "delete" | "with");
        // Pieces of a longer text, and what only PostgreSQL is asked.
        let piece = literal.ends_with([' ', ',']) || literal.contains('{') || literal.contains("pg_");
        if whole && is_sql && !piece && literal.contains(' ') {
            found.push(literal);
        }
        rest = after;
    }
    found
}

/// The value of a string literal after its opening quote, and what follows it.
fn literal(source: &str) -> (String, &str) {
    let mut value = String::new();
    let mut chars = source.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return (value, &source[i + 1..]),
            '\\' => match chars.next() {
                Some((_, 'n')) => value.push('\n'),
                Some((_, '\n')) => {}
                Some((_, c)) => value.push(c),
                None => {}
            },
            c => value.push(c),
        }
    }
    (value, "")
}
