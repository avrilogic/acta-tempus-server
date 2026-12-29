//! The PostgreSQL side: the pool and the migrations (`migrations/`, plain SQL). A
//! file that is in `main` never changes again; a new one must work with the
//! previous release's code, because both run at the same time during a rollout.

use std::time::Duration;

use acta_rules::i18n::Text;
use sqlx::migrate::{Migrate, Migrator};
use sqlx::postgres::{PgConnectOptions, PgListener, PgPoolOptions};
use sqlx::{Connection, PgConnection, PgPool};

use crate::{Error, Result};

pub(super) fn options(url: &str) -> Result<PgConnectOptions> {
    url.parse().map_err(|_| Error::invalid(Text::same("DATABASE_URL is not a PostgreSQL address")))
}

/// The pool; it connects with the first query, so a start does not depend on
/// the database (readiness reports it).
pub fn pool(url: &str, max: u32) -> Result<PgPool> {
    Ok(PgPoolOptions::new()
        .max_connections(max)
        .acquire_timeout(Duration::from_secs(5))
        // sqlx asks "are you there?" before every use, a round trip per query.
        // Only a connection that lay idle may have died unnoticed.
        .test_before_acquire(false)
        .before_acquire(|conn, meta| {
            Box::pin(async move { Ok(meta.idle_for < Duration::from_secs(30) || conn.ping().await.is_ok()) })
        })
        .connect_lazy_with(options(url)?))
}

/// A connection that holds the advisory lock of `key`; `None` when another does.
pub async fn process_lock(pool: &PgPool, key: &str) -> Result<Option<PgConnection>> {
    let mut conn = PgConnection::connect_with(&pool.connect_options()).await?;
    let got: bool = sqlx::query_scalar("select pg_try_advisory_lock(hashtext($1))")
        .bind(key)
        .fetch_one(&mut conn)
        .await?;
    if !got {
        conn.close().await?;
        return Ok(None);
    }
    Ok(Some(conn))
}

/// `LISTEN` until the pool is closed.
pub async fn listen(pool: &PgPool, channel: &str, heard: impl Fn(&str)) {
    loop {
        let run: Result<()> = async {
            let mut listener = PgListener::connect_with(pool).await?;
            listener.listen(channel).await?;
            // `recv` connects again by itself when the connection breaks.
            loop {
                heard(listener.recv().await?.payload());
            }
        }
        .await;
        if pool.is_closed() {
            return;
        }
        if let Err(e) = run {
            tracing::warn!(error = %e, "events: listening again in 2 s");
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Applies what is missing; several processes at once wait for each other. The
/// database may still be starting: tries for a minute.
pub async fn migrate(url: &str) -> Result<()> {
    let options = options(url)?;
    let mut attempt = 1;
    let mut conn = loop {
        match PgConnection::connect_with(&options).await {
            Ok(c) => break c,
            Err(e) if attempt >= 30 => return Err(e.into()),
            Err(e) => tracing::info!(error = %e, "database not reachable yet"),
        }
        attempt += 1;
        tokio::time::sleep(Duration::from_secs(2)).await;
    };
    // Held until the connection closes.
    sqlx::query("select pg_advisory_lock(hashtext('acta:migrate'))").execute(&mut conn).await?;
    let mut migrator = sqlx::migrate!("./migrations");
    // A pod of the previous release may start again while the next one rolls out.
    migrator.set_ignore_missing(true);
    adopt(&mut conn, &migrator).await?;
    migrator.run(&mut conn).await.map_err(|e| Error::fault(format!("migrations: {e}")))?;
    conn.close().await?;
    Ok(())
}

/// Databases of the releases up to 0.3 have Drizzle's list of migrations. Its
/// files are the first ones here, in the same order: what it applied counts.
async fn adopt(conn: &mut PgConnection, migrator: &Migrator) -> Result<()> {
    let old: bool = sqlx::query_scalar(
        "select to_regclass('_sqlx_migrations') is null
            and to_regclass('drizzle.__drizzle_migrations') is not null",
    )
    .fetch_one(&mut *conn)
    .await?;
    if !old {
        return Ok(());
    }
    let mut tx = conn.begin().await?;
    let applied: i64 =
        sqlx::query_scalar("select count(*) from drizzle.__drizzle_migrations").fetch_one(&mut *tx).await?;
    tx.ensure_migrations_table("_sqlx_migrations").await.map_err(|e| Error::fault(e.to_string()))?;
    for m in migrator.iter().take(usize::try_from(applied).unwrap_or(0)) {
        sqlx::query(
            "insert into _sqlx_migrations (version, description, success, checksum, execution_time)
             values ($1, $2, true, $3, 0)",
        )
        .bind(m.version)
        .bind(m.description.as_ref())
        .bind(m.checksum.as_ref())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    tracing::info!(applied, "took over the list of applied migrations");
    Ok(())
}

/// The server on which each test gets a database of its own.
#[cfg(any(test, feature = "testdb"))]
#[allow(clippy::unwrap_used, clippy::expect_used, reason = "test code: a panic is the failed test")]
pub struct Server {
    url: url::Url,
    conn: PgConnection,
}

#[cfg(any(test, feature = "testdb"))]
#[allow(clippy::unwrap_used, clippy::expect_used, reason = "test code: a panic is the failed test")]
impl Server {
    pub async fn connect(address: &str) -> Self {
        let mut url = url::Url::parse(address).expect("TEST_DATABASE_URL is an address");
        url.set_path("/postgres");
        let conn = tokio::time::timeout(Duration::from_secs(5), PgConnection::connect(url.as_str()));
        Self { conn: conn.await.expect("the test database answers").unwrap(), url }
    }

    /// The address of a new, empty database.
    pub async fn create(&mut self, name: &str) -> String {
        let sql = sqlx::AssertSqlSafe(format!("create database {name}"));
        sqlx::query(sql).execute(&mut self.conn).await.unwrap();
        self.url.set_path(name);
        self.url.to_string()
    }

    pub async fn drop(&mut self, name: &str) {
        let sql = sqlx::AssertSqlSafe(format!("drop database {name} with (force)"));
        sqlx::query(sql).execute(&mut self.conn).await.unwrap();
    }

    #[cfg(test)]
    pub async fn has(&mut self, name: &str) -> bool {
        let found = sqlx::query("select 1 from pg_database where datname = $1").bind(name);
        found.fetch_optional(&mut self.conn).await.unwrap().is_some()
    }
}

#[cfg(test)]
mod tests {
    use sqlx::Connection;

    #[tokio::test]
    async fn a_database_of_0_3_gets_only_what_is_missing() {
        crate::testdb::with(async |app| {
            if app.db.is_sqlite() {
                return;
            }
            // As 0.3 left it: 15 migrations in Drizzle's list and nothing of the later ones.
            app.db
                .script(
                    "drop table _sqlx_migrations; drop table rate_counters; drop table mail_codes; drop table tickets;
                     drop table former_memberships; drop table session_proofs; drop table identities; drop table org_providers;
                     drop table computers; drop table computer_questions;
                     alter table sessions drop column scope_org_id;
                     alter table documents drop column key_id;
                     alter table api_keys drop column program;
                     alter table organizations drop column seats;
                     alter table users drop column closed_at;
                     drop table mails;
                     alter table users drop column email_confirmed_at;
                     alter table notifications drop column mail;
                     alter table notifications drop column listed;
                     create schema drizzle;
                     create table drizzle.__drizzle_migrations (id serial primary key, hash text not null, created_at bigint);
                     insert into drizzle.__drizzle_migrations (hash, created_at) select 'x', n from generate_series(1, 15) n;",
                )
                .await
                .unwrap();
            let url = app.config.database_url.clone();
            super::migrate(&url).await.unwrap();
            super::migrate(&url).await.unwrap();
            let (rows, counters): (i64, bool) = sqlx::query_as(
                "select (select count(*) from _sqlx_migrations), to_regclass('rate_counters') is not null",
            )
            .fetch_one(&mut sqlx::PgConnection::connect(&url).await.unwrap())
            .await
            .unwrap();
            let all = i64::try_from(sqlx::migrate!("./migrations").iter().count()).unwrap();
            assert_eq!((rows, counters), (all, true));
        })
        .await;
    }
}
