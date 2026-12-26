//! Limits in front of the service (specs/013 R8), counted for all replicas.

use acta_platform::{App, Result, counters};
use sha2::{Digest, Sha256};

const FAILED_MAX: i32 = 20;
const FAILED_WINDOW_SEC: i64 = 15 * 60;
const MINUTE_SEC: i64 = 60;

pub const AUTH_RETRY_AFTER_SEC: i64 = FAILED_WINDOW_SEC;

fn counter(kind: &str, id: &str) -> String {
    let hash = hex::encode(Sha256::digest(id));
    format!("acta:rl:mcp:{kind}:{}", hash.get(..32).unwrap_or(&hash))
}

/// True while the client (address or key lookup) has too many failed attempts.
pub async fn auth_blocked(app: &App, id: &str) -> Result<bool> {
    Ok(counters::read(&app.db, &counter("auth", id)).await? >= FAILED_MAX)
}

pub async fn record_auth_failure(app: &App, id: &str) -> Result<()> {
    counters::bump(&app.db, &counter("auth", id), FAILED_WINDOW_SEC, None).await?;
    Ok(())
}

/// Counts one request of the key; false once the minute's budget is spent.
pub async fn take_request(app: &App, key_id: &str) -> Result<bool> {
    let count = counters::bump(&app.db, &counter("min", key_id), MINUTE_SEC, None).await?;
    Ok(count <= app.config.mcp_requests_per_minute)
}
