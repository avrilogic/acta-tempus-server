//! Every write over MCP carries a `requestId` (specs/013 R7): the first answer
//! is stored with it, and the same id with the same key gets that answer again
//! instead of a second write, also when the retry lands on another replica. The
//! rows also count the key's writes per 24 hours (R8).

use acta_platform::db::{self, Connection, Json};
use acta_platform::{App, Result, now_ms};
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::text;
use serde_json::{Value, json};

pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const KEEP_MS: i64 = 7 * DAY_MS;

/// Runs `write` once per (key, `request_id`): one transaction claims the id,
/// checks the daily budget, writes and stores the answer. A retry waits for the
/// first and returns its stored answer.
pub async fn once(
    app: &App,
    key_id: &str,
    request_id: &str,
    tool: &str,
    write: impl AsyncFnOnce(&mut Connection) -> Result<Value>,
) -> Result<Value> {
    let mut tx = app.db.begin().await?;
    // One write of a key at a time: the budget count and the claim agree.
    db::lock(&mut tx, &[format!("mcp:{key_id}")]).await?;
    let now = now_ms();
    let (done, result, writes): (bool, Option<Json<Value>>, i64) = db::query_as(
        "select exists (select 1 from mcp_requests where key_id = $1 and request_id = $2),
                (select result from mcp_requests where key_id = $1 and request_id = $2),
                (select count(*) from mcp_requests where key_id = $1 and created_at > $3)",
    )
    .bind(key_id)
    .bind(request_id)
    .bind(now - DAY_MS)
    .fetch_one(&mut *tx)
    .await?;
    if done {
        return Ok(result.map_or_else(|| json!({}), |result| result.0));
    }
    let limit = app.config.mcp_writes_per_day;
    if writes >= limit {
        let message = text!(
            "Höchstens {limit} Schreibvorgänge je Schlüssel in 24 Stunden.",
            "{limit} writes per key in 24 hours at most."
        );
        return Err(AgentRuleError::new(AgentReason::Limit, message).with("limit", limit).into());
    }
    db::query("delete from mcp_requests where key_id = $1 and created_at < $2")
        .bind(key_id)
        .bind(now - KEEP_MS)
        .execute(&mut *tx)
        .await?;
    db::query(
        "insert into mcp_requests (key_id, request_id, tool, result, created_at) values ($1, $2, $3, null, $4)",
    )
    .bind(key_id)
    .bind(request_id)
    .bind(tool)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    let result = write(&mut tx).await?;
    db::query("update mcp_requests set result = $3 where key_id = $1 and request_id = $2")
        .bind(key_id)
        .bind(request_id)
        .bind(Json(&result))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(result)
}
