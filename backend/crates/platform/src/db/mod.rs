//! The port to the database (specs/021). Areas know this module and none of the
//! drivers behind it: PostgreSQL for one or several replicas, SQLite in a file
//! for a single process.
//!
//! A statement is written once, in PostgreSQL's words; `dialect` says the few
//! that sound different to SQLite. What SQLite cannot do in one statement has a
//! second text ([`sql`]) or a function of its own beside the first
//! ([`Pool::is_sqlite`]).

mod dialect;
pub(crate) mod postgres;
mod query;
pub mod sqlite;
pub mod transfer;
mod value;

use std::collections::BTreeSet;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use sqlx::pool::PoolConnection;
use sqlx::{Connection as _, Postgres, Sqlite};

pub use query::{
    Builder, Fetched, Query, QueryAs, QueryScalar, Sql, ToSql, query, query_as, query_scalar, sql,
};
pub use sqlx::types::Json;
pub use sqlx::{AssertSqlSafe, FromRow};
/// For a type or a row of its own, on every database alike.
pub use sqlx::{Database, Decode, Row as AnyRow, Type, error::BoxDynError};
pub use value::{ToValue, flag};

use crate::Result;

/// What a statement of the database refused or a connection broke with.
pub type DbError = sqlx::Error;
type Done<T> = std::result::Result<T, DbError>;

/// A rule of the tables that refused a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The row would be there twice.
    Twice,
    /// The row is still referenced, or it names one that is not there.
    Reference,
}

pub fn refused(e: &DbError) -> Option<Refused> {
    let e = e.as_database_error()?;
    if e.is_unique_violation() {
        Some(Refused::Twice)
    } else {
        e.is_foreign_key_violation().then_some(Refused::Reference)
    }
}

/// Which database an address names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Postgres,
    Sqlite,
}

impl Kind {
    pub fn of(url: &str) -> Option<Self> {
        match url.split_once(':')?.0 {
            "postgres" | "postgresql" => Some(Self::Postgres),
            "sqlite" => Some(Self::Sqlite),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct Pool(Pools);

#[derive(Clone)]
enum Pools {
    Postgres(sqlx::PgPool),
    /// With the keys that are held; other processes there are none.
    Sqlite(sqlx::SqlitePool, Keys),
}

type Keys = Arc<Mutex<BTreeSet<String>>>;

/// The pool; it connects with the first query, so a start does not depend on
/// the database (readiness reports it).
pub fn pool(url: &str, max: u32) -> Result<Pool> {
    Ok(Pool(match Kind::of(url) {
        Some(Kind::Sqlite) => Pools::Sqlite(sqlite::pool(url, max)?, Keys::default()),
        _ => Pools::Postgres(postgres::pool(url, max)?),
    }))
}

/// Applies the migrations that are missing.
pub async fn migrate(url: &str) -> Result<()> {
    match Kind::of(url) {
        Some(Kind::Sqlite) => sqlite::migrate(url).await,
        _ => postgres::migrate(url).await,
    }
}

impl Pool {
    pub fn is_sqlite(&self) -> bool {
        matches!(self.0, Pools::Sqlite(..))
    }

    /// Begins a transaction; dropping it takes it back. On SQLite it is the only
    /// one that writes until it ends, so nothing in it may wait for a network.
    pub async fn begin(&self) -> Done<Transaction> {
        Ok(Transaction(Connection(match &self.0 {
            Pools::Postgres(p) => Conn::PostgresTx(p.begin().await?),
            // A deferred one could fail at its first write, when another wrote since.
            Pools::Sqlite(p, _) => Conn::SqliteTx(p.begin_with("begin immediate").await?),
        })))
    }

    /// One connection for several statements, without a transaction.
    pub async fn acquire(&self) -> Done<Connection> {
        Ok(Connection(match &self.0 {
            Pools::Postgres(p) => Conn::Postgres(p.acquire().await?),
            Pools::Sqlite(p, _) => Conn::Sqlite(p.acquire().await?),
        }))
    }

    pub async fn close(&self) {
        match &self.0 {
            Pools::Postgres(p) => p.close().await,
            Pools::Sqlite(p, _) => p.close().await,
        }
    }

    pub fn is_closed(&self) -> bool {
        match &self.0 {
            Pools::Postgres(p) => p.is_closed(),
            Pools::Sqlite(p, _) => p.is_closed(),
        }
    }

    /// Hands over what others send on a channel, until the pool is closed. On
    /// SQLite there are no others, and it ends at once.
    pub(crate) async fn listen(&self, channel: &str, heard: impl Fn(&str)) {
        if let Pools::Postgres(p) = &self.0 {
            postgres::listen(p, channel, heard).await;
        }
    }

    /// Asks the database whether it understands a statement, without running it.
    #[cfg(any(test, feature = "testdb"))]
    pub async fn prepare(&self, sql: &'static str) -> Done<()> {
        use sqlx::{Executor as _, SqlSafeStr, SqlStr};
        match &self.0 {
            Pools::Postgres(p) => p.prepare(SqlStr::from_static(sql)).await.map(|_| ()),
            Pools::Sqlite(p, _) => {
                let sql = AssertSqlSafe(dialect::cached(sql)).into_sql_str();
                p.prepare(sql).await.map(|_| ())
            }
        }
    }

    /// Runs a script of several statements without values.
    #[cfg(any(test, feature = "testdb"))]
    pub async fn script(&self, script: &str) -> Done<()> {
        match &self.0 {
            Pools::Postgres(p) => {
                sqlx::raw_sql(AssertSqlSafe(script.to_owned())).execute(p).await.map(|_| ())
            }
            Pools::Sqlite(p, _) => {
                sqlx::raw_sql(AssertSqlSafe(dialect::to_sqlite(script))).execute(p).await.map(|_| ())
            }
        }
    }
}

/// One connection, mostly the one of a [`Transaction`].
pub struct Connection(Conn);

enum Conn {
    Postgres(PoolConnection<Postgres>),
    PostgresTx(sqlx::Transaction<'static, Postgres>),
    Sqlite(PoolConnection<Sqlite>),
    SqliteTx(sqlx::Transaction<'static, Sqlite>),
}

impl Connection {
    pub fn is_sqlite(&self) -> bool {
        matches!(self.0, Conn::Sqlite(_) | Conn::SqliteTx(_))
    }

    /// A savepoint inside the transaction: what follows can be taken back alone.
    pub async fn begin(&mut self) -> Done<Savepoint<'_>> {
        query("savepoint step").execute(&mut *self).await?;
        Ok(Savepoint(self))
    }
}

/// Ends with [`Transaction::commit`]; dropped, it is taken back.
pub struct Transaction(Connection);

impl Transaction {
    pub async fn commit(self) -> Done<()> {
        match self.0.0 {
            Conn::PostgresTx(tx) => tx.commit().await,
            Conn::SqliteTx(tx) => tx.commit().await,
            Conn::Postgres(_) | Conn::Sqlite(_) => Ok(()),
        }
    }
}

impl Deref for Transaction {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.0
    }
}

impl DerefMut for Transaction {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.0
    }
}

/// Dropped without a word, its writes stay with the transaction: whoever
/// returns early drops that as well.
pub struct Savepoint<'c>(&'c mut Connection);

impl Savepoint<'_> {
    pub async fn commit(self) -> Done<()> {
        query("release savepoint step").execute(&mut *self.0).await?;
        Ok(())
    }

    pub async fn rollback(self) -> Done<()> {
        query("rollback to savepoint step").execute(&mut *self.0).await?;
        query("release savepoint step").execute(&mut *self.0).await?;
        Ok(())
    }
}

impl Deref for Savepoint<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.0
    }
}

impl DerefMut for Savepoint<'_> {
    fn deref_mut(&mut self) -> &mut Connection {
        self.0
    }
}

/// Where a statement can run: `&Pool` or `&mut Connection`.
pub trait Executor<'c>: Send {
    fn target(self) -> Target<'c>;
    fn is_sqlite(&self) -> bool;
}

pub enum Target<'c> {
    Pool(&'c Pool),
    Connection(&'c mut Connection),
}

impl<'c> Executor<'c> for &'c Pool {
    fn target(self) -> Target<'c> {
        Target::Pool(self)
    }
    fn is_sqlite(&self) -> bool {
        Pool::is_sqlite(self)
    }
}

impl<'c> Executor<'c> for &'c mut Connection {
    fn target(self) -> Target<'c> {
        Target::Connection(self)
    }
    fn is_sqlite(&self) -> bool {
        Connection::is_sqlite(self)
    }
}

/// Waits until no other transaction holds one of these keys and keeps them until
/// this one ends. Sorted by the caller, so that two never wait for each other.
/// On SQLite this transaction is the only one that writes already.
pub async fn lock(tx: &mut Connection, keys: &[String]) -> Result<()> {
    if !tx.is_sqlite() {
        query("select pg_advisory_xact_lock(hashtext(k)) from unnest($1::text[]) k")
            .bind(keys)
            .execute(tx)
            .await?;
    }
    Ok(())
}

/// A key held while something slow runs, e.g. a call to another service, with a
/// connection for its writes. On PostgreSQL a transaction with the lock. On SQLite
/// that would keep everybody else from writing: there each write stands for
/// itself, and the pool knows the keys.
pub struct Held {
    conn: Connection,
    _key: Option<HeldKey>,
}

/// Among the keys until it is dropped.
struct HeldKey {
    keys: Keys,
    key: String,
}

impl HeldKey {
    fn take(keys: &Keys, key: &str) -> Option<Self> {
        let free = keys.lock().unwrap_or_else(PoisonError::into_inner).insert(key.to_owned());
        free.then(|| Self { keys: keys.clone(), key: key.to_owned() })
    }
}

impl Drop for HeldKey {
    fn drop(&mut self) {
        self.keys.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.key);
    }
}

impl Held {
    /// `None` when somebody else holds the key.
    pub async fn take(db: &Pool, key: String) -> Result<Option<Self>> {
        if let Pools::Sqlite(_, keys) = &db.0 {
            let Some(key) = HeldKey::take(keys, &key) else { return Ok(None) };
            return Ok(Some(Self { conn: db.acquire().await?, _key: Some(key) }));
        }
        let mut tx = db.begin().await?;
        let got: bool = query_scalar("select pg_try_advisory_xact_lock(hashtext($1))")
            .bind(key)
            .fetch_one(&mut *tx)
            .await?;
        Ok(got.then_some(Self { conn: tx.0, _key: None }))
    }

    /// Keeps the writes; dropped, those of PostgreSQL are taken back.
    pub async fn finish(self) -> Done<()> {
        Transaction(self.conn).commit().await
    }
}

impl Deref for Held {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.conn
    }
}

impl DerefMut for Held {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

/// The right of one process among all replicas to do something, e.g. to read a
/// feed. On PostgreSQL it lives on a connection of its own and ends with it.
pub struct ProcessLock(Lock);

enum Lock {
    Connection(sqlx::PgConnection),
    Key(#[allow(dead_code, reason = "held until it is dropped")] HeldKey),
}

impl ProcessLock {
    /// `None` when another process has it.
    pub async fn take(db: &Pool, key: &str) -> Result<Option<Self>> {
        let lock = match &db.0 {
            Pools::Postgres(pool) => postgres::process_lock(pool, key).await?.map(Lock::Connection),
            Pools::Sqlite(_, keys) => HeldKey::take(keys, key).map(Lock::Key),
        };
        Ok(lock.map(Self))
    }

    /// Whether the connection that has it still lives.
    pub async fn is_held(&mut self) -> bool {
        match &mut self.0 {
            Lock::Connection(conn) => {
                matches!(tokio::time::timeout(Duration::from_secs(10), conn.ping()).await, Ok(Ok(())))
            }
            Lock::Key(_) => true,
        }
    }

    /// Another replica can take it at once instead of when the socket dies.
    pub async fn release(self) {
        if let Lock::Connection(conn) = self.0 {
            let _ = conn.close().await;
        }
    }
}

/// One round trip to see whether the database answers.
pub async fn ping(db: &Pool) -> Result<()> {
    query("select 1").execute(db).await?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code: a panic is the failed test")]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::config::Storage;

    type Lines = BTreeSet<String>;

    fn lines(rows: Vec<(String,)>) -> Lines {
        rows.into_iter().map(|(line,)| line).filter(|line| !line.starts_with("_sqlx")).collect()
    }

    fn missing(from: &Lines, here: &Lines) -> Vec<String> {
        here.difference(from).cloned().collect()
    }

    /// A change of the tables comes twice, in `migrations/` and in
    /// `migrations-sqlite/`. Compared are columns, `not null` and what happens
    /// to a row when the one it names is deleted.
    #[tokio::test]
    async fn both_databases_have_the_same_tables() {
        crate::testdb::with(async |app| {
            if app.db.is_sqlite() {
                return;
            }
            let Storage::Fs { path } = &app.config.storage else { panic!("files") };
            let url = format!("sqlite:{}", path.join("schema.db").display());
            migrate(&url).await.unwrap();
            let file = pool(&url, 1).unwrap();
            let (mut missing_there, mut only_there): (Vec<String>, Vec<String>) = (vec![], vec![]);
            for (server, own) in [
                (
                    "select table_name || '.' || column_name || case is_nullable when 'NO' then ' not null' else '' end
                     from information_schema.columns where table_schema = 'public'",
                    // SQLite does not say so of the number of a row, which is never null.
                    "select t.name || '.' || c.name ||
                            case when c.\"notnull\" or lower(c.type) = 'integer' and c.pk = 1 then ' not null' else '' end
                     from sqlite_master t, pragma_table_info(t.name) c
                     where t.type = 'table' and t.name not like 'sqlite_%'",
                ),
                (
                    "select k.table_name || '.' || k.column_name || ' -> ' || u.table_name || ' ' || r.delete_rule
                     from information_schema.referential_constraints r
                     join information_schema.key_column_usage k on k.constraint_name = r.constraint_name
                     join information_schema.constraint_column_usage u on u.constraint_name = r.constraint_name",
                    "select t.name || '.' || k.\"from\" || ' -> ' || k.\"table\" || ' ' || k.on_delete
                     from sqlite_master t, pragma_foreign_key_list(t.name) k where t.type = 'table'",
                ),
            ] {
                let server = lines(query_as(server).fetch_all(&app.db).await.unwrap());
                let own = lines(query_as(own).fetch_all(&file).await.unwrap());
                assert!(server.len() > 30, "the test looks in the wrong place");
                missing_there.extend(missing(&own, &server));
                only_there.extend(missing(&server, &own));
            }
            assert_eq!((missing_there, only_there), (vec![], vec![]), "missing and only in migrations-sqlite/");
            file.close().await;
        })
        .await;
    }
}
