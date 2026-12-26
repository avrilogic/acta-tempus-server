#![allow(clippy::unwrap_used, reason = "test code: a panic is the failed test")]

use std::fmt::Debug;
use std::path::PathBuf;

use super::*;
use crate::config::Storage;
use crate::db::{self, Fetched, Json, Pool, query, query_scalar};
use crate::{App, testdb};

/// A file with a row in every table, and an open pool on it.
async fn filled(app: &App) -> (PathBuf, Pool) {
    let Storage::Fs { path } = &app.config.storage else { panic!("files") };
    let file = path.join("move.db");
    let url = format!("sqlite:{}", file.display());
    db::migrate(&url).await.unwrap();
    let pool = db::pool(&url, 2).unwrap();
    pool.script(include_str!("rows.sql")).await.unwrap();
    (file, pool)
}

/// What can be seen without PostgreSQL: the address leads nowhere.
#[tokio::test]
async fn the_file_is_checked_before_the_target() {
    const NOWHERE: &str = "postgres://127.0.0.1:1/x";
    testdb::with(async |app| {
        let (file, pool) = filled(&app).await;
        for address in ["sqlite:move.db", "postgres://user:a/b@host/x", "host"] {
            let e = transfer(&file, address).await.unwrap_err();
            assert!(matches!(e, NotMoved::NoAddress), "{address}: {e:?}");
        }
        let used = transfer(&file, NOWHERE).await.unwrap_err();
        assert!(matches!(used, NotMoved::InUse), "{used:?}");
        pool.close().await;

        let free = transfer(&file, NOWHERE).await.unwrap_err();
        assert!(matches!(free, NotMoved::Failed(_)), "{free:?}");

        let mut from = sqlite::alone(&file).await.unwrap();
        let order = tables(&mut from).await.unwrap();
        assert!(order.len() > 30 && !order.iter().any(|name| name.starts_with('_')), "{order:?}");
        let place = |name: &str| order.iter().position(|table| table == name).unwrap();
        assert!(place("organizations") < place("users") && place("users") < place("time_entries"));
        assert!(place("api_keys") < place("documents"), "a column added later counts, too");
        assert!(sqlx::query("delete from rate_counters").execute(&mut from).await.is_err(), "only read");
        for table in &order {
            let filled = format!("select exists (select 1 from \"{table}\")");
            let filled: bool = sqlx::query_scalar(AssertSqlSafe(filled)).fetch_one(&mut from).await.unwrap();
            assert!(filled, "{table} needs a line in rows.sql");
        }
        from.close().await.unwrap();

        let pool = db::pool(&format!("sqlite:{}", file.display()), 1).unwrap();
        pool.script("delete from _sqlx_migrations where version > 1").await.unwrap();
        pool.close().await;
        let old = transfer(&file, NOWHERE).await.unwrap_err();
        assert!(matches!(old, NotMoved::OtherState { file: 1, .. }), "{old:?}");
    })
    .await;
}

#[tokio::test]
async fn everything_arrives_or_nothing() {
    testdb::with(async |app| {
        if app.db.is_sqlite() {
            return;
        }
        let target = &app.config.database_url;
        let (file, pool) = filled(&app).await;

        // Tables of something else, and none are added to them.
        app.db
            .script("drop schema public cascade; create schema public; create table other (id int)")
            .await
            .unwrap();
        pool.script("update customers set city = 'a' || char(0) || 'b'").await.unwrap();
        pool.close().await;
        let other = transfer(&file, target).await.unwrap_err();
        assert!(matches!(other, NotMoved::OtherTables), "{other:?}");
        let tables = "select count(*) from pg_tables where schemaname = 'public'";
        assert_eq!(query_scalar::<i64>(tables).fetch_one(&app.db).await.unwrap(), 1);

        // No tables: it makes them. A value that PostgreSQL has no text for takes all back.
        app.db.script("drop table other").await.unwrap();
        let refused = transfer(&file, target).await.unwrap_err();
        assert!(matches!(&refused, NotMoved::Refused { table, .. } if table == "customers"), "{refused:?}");
        let before = "select count(*) from organizations";
        assert_eq!(query_scalar::<i64>(before).fetch_one(&app.db).await.unwrap(), 0);

        // Tables without rows, and more rows than go over at once.
        let own = db::pool(&format!("sqlite:{}", file.display()), 1).unwrap();
        own.script(
            "update customers set city = 'ab';
             insert into rate_counters (key, count, expires_at)
             with recursive n (i) as (select 1 union all select i + 1 from n where i < 2500)
             select 'many-' || i, i, i from n",
        )
        .await
        .unwrap();
        let rows = every_row(&own).await;
        own.close().await;
        let moved = transfer(&file, target).await.unwrap();
        assert_eq!(moved.rows, rows);
        let own = db::pool(&format!("sqlite:{}", file.display()), 1).unwrap();
        assert_eq!(every_row(&own).await, rows, "the file stays");
        same_values(&own, &app.db).await;
        own.close().await;

        // The third change was deleted; its number is not given again.
        let next = "insert into entry_changes (op_id, entry_id, user_id, org_id, kind, at, via)
                    values ('op', 'e-1', 'u-1', 'org-1', 'updated', 1, 'web') returning seq";
        assert_eq!(query_scalar::<i64>(next).fetch_one(&app.db).await.unwrap(), 4);

        query("delete from entry_changes").execute(&app.db).await.unwrap();
        let again = transfer(&file, target).await.unwrap_err();
        assert!(matches!(&again, NotMoved::NotEmpty(_)), "{again:?}");
    })
    .await;
}

async fn every_row(file: &Pool) -> i64 {
    let names = "select name from sqlite_master where type = 'table' and name not like 'sqlite%' and name not like '_sqlx%'";
    let mut rows = 0;
    for table in query_scalar::<String>(names).fetch_all(file).await.unwrap() {
        let count = AssertSqlSafe(format!("select count(*) from \"{table}\""));
        rows += query_scalar::<i64>(count).fetch_one(file).await.unwrap();
    }
    rows
}

/// Column by column, read as the program reads them.
async fn same_values(file: &Pool, target: &Pool) {
    let columns =
        "select table_name::text, column_name::text, data_type::text from information_schema.columns
                   where table_schema = 'public' and table_name <> '_sqlx_migrations'";
    let columns: Vec<(String, String, String)> = db::query_as(columns).fetch_all(target).await.unwrap();
    assert!(columns.len() > 200, "the test looks in the wrong place");
    for (table, column, data_type) in &columns {
        let key = "select name from pragma_table_info($1) where pk > 0 order by pk";
        let key = query_scalar::<String>(key).bind(table).fetch_all(file).await.unwrap();
        let place = |name: &String| {
            let text = columns.iter().any(|c| c.0 == *table && c.1 == *name && c.2 == "text");
            format!("t.\"{name}\"{}", if text { " collate \"C\"" } else { "" })
        };
        let order = key.iter().map(place).collect::<Vec<_>>().join(", ");
        let sql = format!("select t.\"{column}\" from \"{table}\" t order by {order}");
        match data_type.as_str() {
            "text" => same::<String>(file, target, &sql).await,
            "jsonb" => same::<Json<serde_json::Value>>(file, target, &sql).await,
            "integer" => same::<i32>(file, target, &sql).await,
            "bigint" => same::<i64>(file, target, &sql).await,
            "double precision" => same::<f64>(file, target, &sql).await,
            "boolean" => same::<bool>(file, target, &sql).await,
            "timestamp with time zone" => same::<Midnight>(file, target, &sql).await,
            other => panic!("{table}.{column}: {other}"),
        }
    }
}

async fn same<T: Debug + PartialEq>(file: &Pool, target: &Pool, sql: &str)
where
    (Option<T>,): Fetched,
{
    let read = |db| query_scalar::<Option<T>>(AssertSqlSafe(sql.to_owned())).fetch_all(db);
    let (file, target) = (read(file).await.unwrap(), read(target).await.unwrap());
    assert!(!file.is_empty(), "{sql}");
    assert_eq!(file, target, "{sql}");
}
