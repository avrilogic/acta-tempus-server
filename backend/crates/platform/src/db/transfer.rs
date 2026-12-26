//! Copies everything from an SQLite file into an empty PostgreSQL database
//! (specs/022): all rows of all tables, or none. It knows no table by name. Their
//! order comes from the foreign keys of the file, the types from PostgreSQL.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use futures::TryStreamExt;
use sqlx::postgres::PgArguments;
use sqlx::sqlite::SqliteRow;
use sqlx::{
    Arguments, AssertSqlSafe, Connection as _, Decode, PgConnection, Row, Sqlite, SqliteConnection, Type,
};

use super::{DbError, Kind, postgres, sqlite};
use crate::Error;
use crate::zone::Midnight;

/// Rows that go over in one statement.
const ROWS: usize = 1000;

/// The list of sqlx; each database has its own.
const MIGRATIONS: &str = "_sqlx_migrations";

#[derive(Debug, PartialEq, Eq)]
pub struct Moved {
    pub tables: usize,
    pub rows: i64,
}

/// Why nothing moved.
#[derive(Debug)]
pub enum NotMoved {
    /// The target is no address of a PostgreSQL database.
    NoAddress,
    /// Somebody else has the file open.
    InUse,
    /// The last migration of the file is not the last one of this program; 0
    /// without any.
    OtherState {
        file: i64,
        program: i64,
    },
    /// The target has tables, but not those of this program.
    OtherTables,
    /// The target has rows in this table.
    NotEmpty(String),
    /// A row of this table could not be read or was refused.
    Refused {
        table: String,
        error: DbError,
    },
    /// Afterwards the target had another number of rows in this table.
    Incomplete {
        table: String,
        file: i64,
        target: i64,
    },
    Failed(Error),
}

impl From<Error> for NotMoved {
    fn from(e: Error) -> Self {
        Self::Failed(e)
    }
}

impl From<DbError> for NotMoved {
    fn from(e: DbError) -> Self {
        Self::Failed(e.into())
    }
}

type Done<T> = Result<T, NotMoved>;

/// `target` is an address. Checks the file before it touches the target, and the
/// target before it writes.
pub async fn transfer(file: &Path, target: &str) -> Done<Moved> {
    let address = Kind::of(target).filter(|kind| *kind == Kind::Postgres);
    let options = address.and_then(|_| postgres::options(target).ok()).ok_or(NotMoved::NoAddress)?;
    let in_use = |e: DbError| if is_busy(&e) { NotMoved::InUse } else { e.into() };
    let mut from = sqlite::alone(file).await.map_err(in_use)?;
    // The first statement that reads takes the lock of the file.
    let state = file_state(&mut from).await.map_err(in_use)?;
    if state != sqlite::newest() {
        return Err(NotMoved::OtherState { file: state, program: sqlite::newest() });
    }
    let tables = tables(&mut from).await?;

    let mut to = PgConnection::connect_with(&options).await?;
    prepare(&mut to, target, &tables, state).await?;
    let columns = columns(&mut to).await?;
    let mut tx = to.begin().await?;
    for table in &tables {
        let filled = format!("select exists (select 1 from public.\"{table}\")");
        if sqlx::query_scalar(AssertSqlSafe(filled)).fetch_one(&mut *tx).await? {
            return Err(NotMoved::NotEmpty(table.clone()));
        }
    }
    for table in &tables {
        let columns = columns.get(table).map(Vec::as_slice).unwrap_or_default();
        copy(&mut from, &mut tx, table, columns)
            .await
            .map_err(|error| NotMoved::Refused { table: table.clone(), error })?;
    }
    go_on_counting(&mut from, &mut tx, &columns).await?;
    let mut rows = 0;
    for table in &tables {
        let count = format!("select count(*) from \"{table}\"");
        let file: i64 = sqlx::query_scalar(AssertSqlSafe(count)).fetch_one(&mut from).await?;
        let count = format!("select count(*) from public.\"{table}\"");
        let target: i64 = sqlx::query_scalar(AssertSqlSafe(count)).fetch_one(&mut *tx).await?;
        if file != target {
            return Err(NotMoved::Incomplete { table: table.clone(), file, target });
        }
        rows += file;
    }
    tx.commit().await?;
    // Everything is there; how the connections end no longer counts.
    let _ = to.close().await;
    let _ = from.close().await;
    Ok(Moved { tables: tables.len(), rows })
}

fn is_busy(e: &DbError) -> bool {
    const BUSY: i32 = 5;
    // The lower byte; above it stands what exactly was busy.
    let code = e.as_database_error().and_then(|e| e.code()?.parse::<i32>().ok());
    code.is_some_and(|code| code & 0xff == BUSY)
}

async fn file_state(from: &mut SqliteConnection) -> Result<i64, DbError> {
    let known: bool = sqlx::query_scalar("select exists (select 1 from sqlite_master where name = $1)")
        .bind(MIGRATIONS)
        .fetch_one(&mut *from)
        .await?;
    if !known {
        return Ok(0);
    }
    sqlx::query_scalar("select coalesce(max(version), 0) from _sqlx_migrations").fetch_one(from).await
}

/// The tables of the file, each behind those that its rows name.
async fn tables(from: &mut SqliteConnection) -> Done<Vec<String>> {
    let found: Vec<(String, Option<String>)> = sqlx::query_as(
        "select t.name, k.\"table\" from sqlite_master t left join pragma_foreign_key_list(t.name) k
         where t.type = 'table' and substr(t.name, 1, 7) <> 'sqlite_' and t.name <> $1 order by t.name",
    )
    .bind(MIGRATIONS)
    .fetch_all(from)
    .await?;
    let mut open: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (table, named) in found {
        let itself = named.as_ref() == Some(&table);
        open.entry(table).or_default().extend(named.filter(|_| !itself));
    }
    let mut ordered: Vec<String> = Vec::new();
    while !open.is_empty() {
        let next = open.iter().filter(|(_, named)| named.iter().all(|name| ordered.contains(name)));
        let next: Vec<String> = next.map(|(table, _)| table.clone()).collect();
        if next.is_empty() {
            return Err(Error::fault(format!("tables that name each other: {:?}", open.keys())).into());
        }
        open.retain(|table, _| !next.contains(table));
        ordered.extend(next);
    }
    Ok(ordered)
}

/// Gives an empty target its tables; one with tables must have those of the file.
async fn prepare(to: &mut PgConnection, target: &str, tables: &[String], file: i64) -> Done<()> {
    let there: Vec<String> =
        sqlx::query_scalar("select tablename::text from pg_tables where schemaname = 'public'")
            .fetch_all(&mut *to)
            .await?;
    let there: BTreeSet<&str> = there.iter().map(String::as_str).collect();
    if there.is_empty() {
        postgres::migrate(target).await?;
    } else if there != tables.iter().map(String::as_str).chain([MIGRATIONS]).collect() {
        return Err(NotMoved::OtherTables);
    }
    let state: Option<i64> =
        sqlx::query_scalar("select max(version) from public._sqlx_migrations").fetch_one(to).await?;
    if state == Some(file) { Ok(()) } else { Err(NotMoved::OtherTables) }
}

struct Column {
    name: String,
    /// As PostgreSQL calls it.
    data_type: String,
    /// Where its numbers come from.
    sequence: Option<String>,
}

type Columns = HashMap<String, Vec<Column>>;

async fn columns(to: &mut PgConnection) -> Done<Columns> {
    let found: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
        "select table_name::text, column_name::text, data_type::text,
                pg_get_serial_sequence('public.' || quote_ident(table_name::text), column_name::text)
         from information_schema.columns where table_schema = 'public' order by table_name, ordinal_position",
    )
    .fetch_all(to)
    .await?;
    let mut columns = Columns::new();
    for (table, name, data_type, sequence) in found {
        columns.entry(table).or_default().push(Column { name, data_type, sequence });
    }
    Ok(columns)
}

/// How the values of a column are read here and handed over there.
#[derive(Clone, Copy)]
enum Shape {
    /// Also JSON: PostgreSQL reads the text itself.
    Text,
    Whole,
    Fraction,
    Flag,
    Day,
}

impl Shape {
    fn of(column: &Column) -> Result<Self, DbError> {
        Ok(match column.data_type.as_str() {
            "text" | "jsonb" => Self::Text,
            "integer" | "bigint" => Self::Whole,
            "double precision" => Self::Fraction,
            "boolean" => Self::Flag,
            "timestamp with time zone" => Self::Day,
            other => return Err(DbError::Protocol(format!("no way to copy {}: {other}", column.name))),
        })
    }

    fn list(self) -> &'static str {
        match self {
            Self::Text => "text[]",
            Self::Whole => "bigint[]",
            Self::Fraction => "double precision[]",
            Self::Flag => "boolean[]",
            Self::Day => "timestamptz[]",
        }
    }

    /// Adds the values of column `i` as one list.
    fn add(self, args: &mut PgArguments, rows: &[SqliteRow], i: usize) -> Result<(), DbError> {
        match self {
            Self::Text => args.add(values::<String>(rows, i)?),
            Self::Whole => args.add(values::<i64>(rows, i)?),
            Self::Fraction => args.add(values::<f64>(rows, i)?),
            Self::Flag => args.add(values::<bool>(rows, i)?),
            Self::Day => args.add(values::<Midnight>(rows, i)?),
        }
        .map_err(DbError::Encode)
    }
}

fn values<T>(rows: &[SqliteRow], i: usize) -> Result<Vec<Option<T>>, DbError>
where
    T: for<'r> Decode<'r, Sqlite> + Type<Sqlite>,
{
    rows.iter().map(|row| row.try_get(i)).collect()
}

/// `each(0, column), each(1, column), …`
fn joined(columns: &[Column], each: impl Fn(usize, &Column) -> String) -> String {
    columns.iter().enumerate().map(|(i, column)| each(i, column)).collect::<Vec<_>>().join(", ")
}

async fn copy(
    from: &mut SqliteConnection,
    to: &mut PgConnection,
    table: &str,
    columns: &[Column],
) -> Result<(), DbError> {
    let kinds = columns.iter().map(Shape::of).collect::<Result<Vec<_>, _>>()?;
    // With `t.` in front: alone, SQLite takes a name it does not know for a text.
    let read = format!("select {} from \"{table}\" t", joined(columns, |_, c| format!("t.\"{}\"", c.name)));
    let write = format!(
        "insert into public.\"{table}\" ({}) select {} from unnest({}) r ({})",
        joined(columns, |_, c| format!("\"{}\"", c.name)),
        joined(columns, |i, c| format!("c{i}::{}", c.data_type)),
        kinds
            .iter()
            .enumerate()
            .map(|(i, k)| format!("${}::{}", i + 1, k.list()))
            .collect::<Vec<_>>()
            .join(", "),
        joined(columns, |i, _| format!("c{i}")),
    );
    let mut chunks = sqlx::query(AssertSqlSafe(read)).fetch(from).try_chunks(ROWS);
    while let Some(rows) = chunks.try_next().await.map_err(|e| e.1)? {
        let mut args = PgArguments::default();
        for (i, kind) in kinds.iter().enumerate() {
            kind.add(&mut args, &rows, i)?;
        }
        sqlx::query_with(AssertSqlSafe(write.clone()), args).execute(&mut *to).await?;
    }
    Ok(())
}

/// The next number comes after the highest that the file ever gave, also when
/// its row is gone.
async fn go_on_counting(from: &mut SqliteConnection, to: &mut PgConnection, columns: &Columns) -> Done<()> {
    let given: Vec<(String, i64)> =
        sqlx::query_as("select name, seq from sqlite_sequence where seq > 0 order by name")
            .fetch_all(from)
            .await?;
    for (table, last) in given {
        let sequence = columns.get(&table).and_then(|c| c.iter().find_map(|c| c.sequence.as_deref()));
        let sequence = sequence.ok_or_else(|| Error::fault(format!("{table} has no sequence")))?;
        sqlx::query("select setval($1::text::regclass, $2)")
            .bind(sequence)
            .bind(last)
            .execute(&mut *to)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
