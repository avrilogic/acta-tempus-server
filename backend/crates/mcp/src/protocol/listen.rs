//! `subscriptions/listen`: a stream for the notice that the tools changed. They
//! never do while a client listens, so it only stays open until somebody ends
//! it.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::body::Body;
use axum::response::Response;
use bytes::Bytes;
use futures::StreamExt;
use futures::stream;
use http::StatusCode;
use serde_json::{Value, json};
use tokio::sync::watch;

use super::modern::SERVER_KEY;
use super::{INTERNAL_ERROR, RpcError, event, event_stream};
use crate::schema::check;
use crate::server::Server;

const SUBSCRIPTION_KEY: &str = "io.modelcontextprotocol/subscriptionId";
const MAX_OPEN: usize = 1024;
/// So that no proxy takes the silence for the end.
const KEEP_ALIVE: Duration = Duration::from_secs(15);

static OPEN: AtomicUsize = AtomicUsize::new(0);

/// One of the open streams, until it is dropped.
struct Place;

impl Place {
    fn take() -> Option<Self> {
        let before = OPEN.fetch_add(1, Ordering::Relaxed);
        // One too many gives its place back by being dropped.
        let place = Self;
        (before < MAX_OPEN).then_some(place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Whether the client asks for changed tools; `None` when its filter is wrong.
pub fn wanted(message: &Value) -> Option<bool> {
    let flag = json!({ "type": "boolean" });
    let filter = json!({ "type": "object", "properties": {
        "toolsListChanged": flag, "promptsListChanged": flag, "resourcesListChanged": flag,
        "resourceSubscriptions": { "type": "array", "items": { "type": "string" } } } });
    let mut asked = message["params"].get("notifications").cloned();
    let valid = check(&filter, asked.as_mut(), &[]).is_empty();
    valid.then(|| asked.is_some_and(|a| a["toolsListChanged"] == true))
}

pub fn serve(server: &Server, id: Value, tools: bool) -> Response {
    let Some(place) = Place::take() else {
        return RpcError::new(INTERNAL_ERROR, "Subscription limit reached").response(StatusCode::OK, id);
    };
    let honoured = if tools { json!({ "toolsListChanged": true }) } else { json!({}) };
    let first = event(&json!({
        "jsonrpc": "2.0",
        "method": "notifications/subscriptions/acknowledged",
        "params": { "notifications": honoured, "_meta": { SUBSCRIPTION_KEY: id } },
    }));
    let last = event(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": { "resultType": "complete", "_meta": { SUBSCRIPTION_KEY: id, SERVER_KEY: server.info() } },
    }));
    if !tools {
        // Nothing of what it asks for ever comes.
        return event_stream(Body::from(first + &last));
    }
    let frame = |text: String| Ok::<_, std::convert::Infallible>(Bytes::from(text));
    let quiet =
        stream::unfold((server.app.shutdown.clone(), Some(last), place), |(mut stop, last, place)| async {
            let last = last?;
            let ended = tokio::time::timeout(KEEP_ALIVE, stopped(&mut stop)).await.is_ok();
            Some(match ended {
                true => (last, (stop, None, place)),
                false => (": keepalive\n\n".to_owned(), (stop, Some(last), place)),
            })
        });
    event_stream(Body::from_stream(stream::iter([first]).chain(quiet).map(frame)))
}

async fn stopped(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}
