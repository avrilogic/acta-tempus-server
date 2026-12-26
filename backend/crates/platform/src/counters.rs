//! Counters with an expiry, shared by all replicas: failed sign-ins and the
//! limits of `/mcp`. An unlogged table; a lost counter costs nothing.

use crate::db::{self, Pool};
use crate::{Result, now_ms};

/// The count of `key`, 0 when its window is over.
pub async fn read(db: &Pool, key: &str) -> Result<i32> {
    let row: Option<(i32,)> =
        db::query_as("select count from rate_counters where key = $1 and expires_at > $2")
            .bind(key)
            .bind(now_ms())
            .fetch_optional(db)
            .await?;
    Ok(row.map_or(0, |r| r.0))
}

/// Counts one more and returns the new count. The window opens with the first
/// hit and starts again when `restart_at` is reached.
pub async fn bump(db: &Pool, key: &str, window_sec: i64, restart_at: Option<i32>) -> Result<i32> {
    let now = now_ms();
    let (count,): (i32,) = db::query_as(
        "insert into rate_counters as c (key, count, expires_at) values ($1, 1, $3)
         on conflict (key) do update set
           count = case when c.expires_at <= $2 then 1 else c.count + 1 end,
           expires_at = case when c.expires_at <= $2 or c.count + 1 = $4 then $3 else c.expires_at end
         returning count",
    )
    .bind(key)
    .bind(now)
    .bind(now + window_sec * 1000)
    .bind(restart_at)
    .fetch_one(db)
    .await?;
    Ok(count)
}

pub async fn clear(db: &Pool, key: &str) -> Result<()> {
    db::query("delete from rate_counters where key = $1").bind(key).execute(db).await?;
    Ok(())
}

/// Removes what has expired; the scheduler calls it.
pub async fn prune(db: &Pool) -> Result<()> {
    db::query("delete from rate_counters where expires_at <= $1").bind(now_ms()).execute(db).await?;
    Ok(())
}
