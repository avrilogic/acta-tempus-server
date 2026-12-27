//! What the program keeps for somebody whom it sends to another page. They, or
//! that page, come back with a token and take it out, once. The table has only
//! the hash of the token, like the one of the sessions.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::db::{self, Pool};
use crate::session::session_id_of;
use crate::{Result, now_ms};

/// Keeps `content` and returns the token for it. One made for another purpose
/// does not open it.
pub async fn issue(db: &Pool, purpose: &str, content: &impl Serialize, valid: Duration) -> Result<String> {
    let token = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
    db::query("insert into tickets (id, purpose, content, expires_at) values ($1, $2, $3, $4)")
        .bind(session_id_of(&token))
        .bind(purpose)
        .bind(serde_json::to_string(content)?)
        .bind(now_ms() + i64::try_from(valid.as_millis())?)
        .execute(db)
        .await?;
    Ok(token)
}

/// Takes it out; `None` for a token that is unknown, too old or was used.
pub async fn redeem<T: DeserializeOwned>(db: &Pool, purpose: &str, token: &str) -> Result<Option<T>> {
    let content: Option<String> = db::query_scalar(
        "delete from tickets where id = $1 and purpose = $2 and expires_at > $3 returning content",
    )
    .bind(session_id_of(token))
    .bind(purpose)
    .bind(now_ms())
    .fetch_optional(db)
    .await?;
    // What another version of the program wrote may be unreadable.
    Ok(content.and_then(|text| serde_json::from_str(&text).ok()))
}

/// Looks at it and leaves it there.
pub async fn read<T: DeserializeOwned>(db: &Pool, purpose: &str, token: &str) -> Result<Option<T>> {
    let content: Option<String> =
        db::query_scalar("select content from tickets where id = $1 and purpose = $2 and expires_at > $3")
            .bind(session_id_of(token))
            .bind(purpose)
            .bind(now_ms())
            .fetch_optional(db)
            .await?;
    Ok(content.and_then(|text| serde_json::from_str(&text).ok()))
}

/// Removes what has expired; the scheduler calls it.
pub async fn prune(db: &Pool) -> Result<()> {
    db::query("delete from tickets where expires_at <= $1").bind(now_ms()).execute(db).await?;
    Ok(())
}
