//! A statement with its values, and running it on either database. The methods
//! are those of sqlx.

use std::marker::PhantomData;
use std::sync::Arc;

use sqlx::error::BoxDynError;
use sqlx::postgres::PgRow;
use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, FromRow, SqlSafeStr, SqlStr};

use super::value::{ToValue, Value, to_postgres, to_sqlite};
use super::{Conn, Connection, DbError, Done, Executor, Pools, Target, dialect};

/// The text of a statement: one for both databases, or one for each.
#[derive(Clone)]
pub struct Sql {
    postgres: SqlStr,
    sqlite: Option<SqlStr>,
}

/// What [`query`] takes: a text in the program, or one put together from such
/// texts ([`AssertSqlSafe`]).
pub trait ToSql {
    fn to_sql(self) -> Sql;
}

impl ToSql for Sql {
    fn to_sql(self) -> Sql {
        self
    }
}

impl ToSql for &'static str {
    fn to_sql(self) -> Sql {
        Sql { postgres: self.into_sql_str(), sqlite: None }
    }
}

impl ToSql for AssertSqlSafe<String> {
    fn to_sql(self) -> Sql {
        Sql { postgres: self.into_sql_str(), sqlite: None }
    }
}

/// A statement that the two databases need in different words. Both get the same
/// values and give the same columns.
pub fn sql(postgres: impl SqlSafeStr, sqlite: impl SqlSafeStr) -> Sql {
    Sql { postgres: postgres.into_sql_str(), sqlite: Some(sqlite.into_sql_str()) }
}

impl Sql {
    fn for_sqlite(&self) -> SqlStr {
        match &self.sqlite {
            Some(own) => own.clone(),
            None => AssertSqlSafe(dialect::cached(self.postgres.as_str()) as Arc<str>).into_sql_str(),
        }
    }
}

/// What a row can become: read alike from both databases.
pub trait Fetched: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin {}
impl<T: for<'r> FromRow<'r, PgRow> + for<'r> FromRow<'r, SqliteRow> + Send + Unpin> Fetched for T {}

#[must_use = "a statement does nothing until it runs"]
pub struct Query {
    sql: Sql,
    values: Vec<Value>,
    /// The first value that could not be bound.
    broken: Option<BoxDynError>,
}

pub fn query(sql: impl ToSql) -> Query {
    Query { sql: sql.to_sql(), values: Vec::new(), broken: None }
}

pub fn query_as<T: Fetched>(sql: impl ToSql) -> QueryAs<T> {
    QueryAs { query: query(sql), row: PhantomData }
}

/// The first column of each row.
pub fn query_scalar<T>(sql: impl ToSql) -> QueryScalar<T>
where
    (T,): Fetched,
{
    QueryScalar { query: query_as(sql) }
}

/// Runs `$run` with a connection of the right driver and the statement with its
/// arguments for it.
macro_rules! run {
    ($query:expr, $target:expr, |$conn:ident, $sql:ident, $args:ident| $run:expr) => {{
        let Query { sql, values, broken } = $query;
        if let Some(e) = broken {
            return Err(DbError::Encode(e));
        }
        macro_rules! postgres {
            ($c:expr) => {{
                let ($sql, $args) = (sql.postgres, to_postgres(values).map_err(DbError::Encode)?);
                let $conn: &mut sqlx::PgConnection = $c;
                $run
            }};
        }
        macro_rules! sqlite {
            ($c:expr) => {{
                let ($sql, $args) = (sql.for_sqlite(), to_sqlite(values).map_err(DbError::Encode)?);
                let $conn: &mut sqlx::SqliteConnection = $c;
                $run
            }};
        }
        match $target {
            Target::Pool(pool) => match &pool.0 {
                Pools::Postgres(p) => postgres!(&mut *p.acquire().await?),
                Pools::Sqlite(p, _) => sqlite!(&mut *p.acquire().await?),
            },
            Target::Connection(Connection(c)) => match c {
                Conn::Postgres(c) => postgres!(&mut **c),
                Conn::PostgresTx(c) => postgres!(&mut **c),
                Conn::Sqlite(c) => sqlite!(&mut **c),
                Conn::SqliteTx(c) => sqlite!(&mut **c),
            },
        }
    }};
}

impl Query {
    pub fn bind(mut self, value: impl ToValue) -> Self {
        match value.value() {
            Ok(value) => self.values.push(value),
            Err(e) => {
                self.broken.get_or_insert(e);
            }
        }
        self
    }

    /// How many rows it wrote.
    pub async fn execute<'c>(self, db: impl Executor<'c>) -> Done<u64> {
        run!(self, db.target(), |conn, sql, args| {
            Ok(sqlx::query_with(sql, args).execute(conn).await?.rows_affected())
        })
    }
}

#[must_use = "a statement does nothing until it runs"]
pub struct QueryAs<T> {
    query: Query,
    row: PhantomData<fn() -> T>,
}

impl<T: Fetched> QueryAs<T> {
    pub fn bind(mut self, value: impl ToValue) -> Self {
        self.query = self.query.bind(value);
        self
    }

    pub async fn fetch_all<'c>(self, db: impl Executor<'c>) -> Done<Vec<T>> {
        run!(self.query, db.target(), |conn, sql, args| sqlx::query_as_with(sql, args).fetch_all(conn).await)
    }

    pub async fn fetch_optional<'c>(self, db: impl Executor<'c>) -> Done<Option<T>> {
        run!(self.query, db.target(), |conn, sql, args| {
            sqlx::query_as_with(sql, args).fetch_optional(conn).await
        })
    }

    pub async fn fetch_one<'c>(self, db: impl Executor<'c>) -> Done<T> {
        self.fetch_optional(db).await?.ok_or(DbError::RowNotFound)
    }
}

#[must_use = "a statement does nothing until it runs"]
pub struct QueryScalar<T> {
    query: QueryAs<(T,)>,
}

impl<T> QueryScalar<T>
where
    (T,): Fetched,
{
    pub fn bind(mut self, value: impl ToValue) -> Self {
        self.query = self.query.bind(value);
        self
    }

    pub async fn fetch_all<'c>(self, db: impl Executor<'c>) -> Done<Vec<T>> {
        Ok(self.query.fetch_all(db).await?.into_iter().map(|row| row.0).collect())
    }

    pub async fn fetch_optional<'c>(self, db: impl Executor<'c>) -> Done<Option<T>> {
        Ok(self.query.fetch_optional(db).await?.map(|row| row.0))
    }

    pub async fn fetch_one<'c>(self, db: impl Executor<'c>) -> Done<T> {
        Ok(self.query.fetch_one(db).await?.0)
    }
}

/// A statement put together from pieces, e.g. only the conditions that apply.
pub struct Builder {
    text: String,
    query: Query,
}

impl Builder {
    pub fn new(start: &'static str) -> Self {
        Self { text: start.to_owned(), query: query("") }
    }

    pub fn push(&mut self, piece: &'static str) -> &mut Self {
        self.text.push_str(piece);
        self
    }

    pub fn push_bind(&mut self, value: impl ToValue) -> &mut Self {
        let query = std::mem::replace(&mut self.query, query(""));
        self.query = query.bind(value);
        self.text.push_str(&format!("${}", self.query.values.len()));
        self
    }

    pub fn build_as<T: Fetched>(self) -> QueryAs<T> {
        let query = Query { sql: AssertSqlSafe(self.text).to_sql(), ..self.query };
        QueryAs { query, row: PhantomData }
    }
}
