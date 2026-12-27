//! The SQLite side: one file, one process. One transaction writes at a time;
//! readers go on beside it (write-ahead log).

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use acta_rules::i18n::Text;
use icu_collator::options::CollatorOptions;
use icu_collator::{Collator, CollatorBorrowed};
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqliteLockingMode, SqlitePoolOptions, SqliteSynchronous,
};
use sqlx::{ConnectOptions, Connection, SqliteConnection, SqlitePool};

use crate::{Error, Result};

/// How long a write waits for the one before it.
const WAIT: Duration = Duration::from_secs(10);

/// The file an address `sqlite:<path>` names; as sqlite.org has it, two slashes
/// may stand before it.
pub fn file(url: &str) -> Option<PathBuf> {
    let path = url.strip_prefix("sqlite:")?;
    let path = path.strip_prefix("//").unwrap_or(path);
    (!path.is_empty()).then(|| PathBuf::from(path))
}

fn options(url: &str) -> Result<SqliteConnectOptions> {
    let file = file(url).ok_or_else(|| Error::invalid(Text::same("DATABASE_URL sqlite: names no file")))?;
    Ok(SqliteConnectOptions::new()
        .filename(file)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        // What a transaction wrote is on the disk when it ends, also when the power fails.
        .synchronous(SqliteSynchronous::Full)
        .foreign_keys(true)
        .busy_timeout(WAIT)
        // `lower` knows ASCII only.
        .collation("nocase_unicode", |a, b| lower(a).cmp(lower(b)))
        // As PostgreSQL sorts text in a German or English database: Ärger, apfel, Zebra
        // are not in the order of their bytes. Equal is only what is the same text.
        .collation("names", |a, b| {
            static NAMES: LazyLock<Option<CollatorBorrowed<'static>>> =
                LazyLock::new(|| Collator::try_new(Default::default(), CollatorOptions::default()).ok());
            NAMES.as_ref().map_or(Ordering::Equal, |names| names.compare(a, b)).then_with(|| a.cmp(b))
        }))
}

fn lower(text: &str) -> impl Iterator<Item = char> {
    text.chars().flat_map(char::to_lowercase)
}

pub fn pool(url: &str, max: u32) -> Result<SqlitePool> {
    Ok(SqlitePoolOptions::new().max_connections(max).acquire_timeout(WAIT).connect_lazy_with(options(url)?))
}

/// Creates the file with its folder and applies what is missing.
pub async fn migrate(url: &str) -> Result<()> {
    if let Some(folder) = file(url).as_deref().and_then(Path::parent) {
        tokio::fs::create_dir_all(folder).await?;
    }
    let mut conn = options(url)?.connect().await?;
    sqlx::migrate!("./migrations-sqlite")
        .run(&mut conn)
        .await
        .map_err(|e| Error::fault(format!("migrations: {e}")))?;
    conn.close().await?;
    Ok(())
}

/// Whether the file has tables, but not all of today's.
pub async fn needs_migration(url: &str) -> Result<bool> {
    if !file(url).is_some_and(|f| f.exists()) {
        return Ok(false);
    }
    let mut conn = options(url)?.connect().await?;
    let known: bool =
        sqlx::query_scalar("select exists (select 1 from sqlite_master where name = '_sqlx_migrations')")
            .fetch_one(&mut conn)
            .await?;
    let applied: i64 = if known {
        sqlx::query_scalar("select count(*) from _sqlx_migrations").fetch_one(&mut conn).await?
    } else {
        0
    };
    conn.close().await?;
    let all = i64::try_from(sqlx::migrate!("./migrations-sqlite").iter().count())?;
    Ok(known && applied < all)
}

/// Opens the file to read it while nobody else has it open; refused as busy when
/// somebody has, also in another container.
pub(super) async fn alone(file: &Path) -> sqlx::Result<SqliteConnection> {
    let options = SqliteConnectOptions::new()
        .filename(file)
        .locking_mode(SqliteLockingMode::Exclusive)
        .busy_timeout(Duration::from_secs(1))
        .pragma("query_only", "on");
    options.connect().await
}

/// The number of this program's last migration.
pub(super) fn newest() -> i64 {
    sqlx::migrate!("./migrations-sqlite").iter().map(|m| m.version).max().unwrap_or(0)
}

/// Runs one statement for the browser tests and gives its rows as JSON.
#[cfg(any(test, feature = "testdb"))]
pub async fn rows(url: &str, sql: &str, values: &[serde_json::Value]) -> Result<Vec<serde_json::Value>> {
    use serde_json::{Map, Value, json};
    use sqlx::{Column as _, Row as _, TypeInfo as _, ValueRef as _};

    let sql = sqlx::AssertSqlSafe(super::dialect::to_sqlite(sql));
    let statement = values.iter().fold(sqlx::query(sql), |statement, value| match value {
        Value::Null => statement.bind(None::<String>),
        Value::Bool(b) => statement.bind(*b),
        Value::Number(n) => match n.as_i64() {
            Some(whole) => statement.bind(whole),
            None => statement.bind(n.as_f64()),
        },
        Value::String(text) => statement.bind(text.clone()),
        // A list, as the program itself hands it over.
        list => statement.bind(list.to_string()),
    });
    let mut conn = options(url)?.create_if_missing(false).connect().await?;
    let mut found = vec![];
    for row in statement.fetch_all(&mut conn).await? {
        let mut object = Map::new();
        for (i, column) in row.columns().iter().enumerate() {
            let raw = row.try_get_raw(i)?;
            let value = match (column.type_info().name(), raw.type_info().name()) {
                _ if raw.is_null() => Value::Null,
                ("BOOLEAN", _) => json!(row.try_get::<bool, _>(i)?),
                (_, "INTEGER") => json!(row.try_get::<i64, _>(i)?),
                (_, "REAL") => json!(row.try_get::<f64, _>(i)?),
                _ => {
                    let text: String = row.try_get(i)?;
                    // What is `jsonb` in PostgreSQL arrives as a value from there, too. The
                    // program writes it on one line; with line breaks it is a text for people.
                    let stored = text.starts_with(['{', '[']) && !text.contains('\n');
                    let json = stored.then(|| serde_json::from_str(&text).ok()).flatten();
                    json.unwrap_or(Value::String(text))
                }
            };
            object.insert(column.name().to_owned(), value);
        }
        found.push(Value::Object(object));
    }
    conn.close().await?;
    Ok(found)
}

/// Writes a copy of the database into a new file, while others go on working.
pub async fn copy(url: &str, to: &Path) -> Result<()> {
    let mut conn: SqliteConnection = options(url)?.create_if_missing(false).connect().await?;
    sqlx::query("vacuum into $1").bind(to.to_string_lossy().into_owned()).execute(&mut conn).await?;
    conn.close().await?;
    Ok(())
}
