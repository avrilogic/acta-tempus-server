//! The revisions before 2026-07-28: `initialize`, no envelope, batches, and
//! answers as events. No session: every request stands for itself.

use std::sync::LazyLock;

use axum::body::Body;
use axum::response::{IntoResponse, Response};
use http::{HeaderMap, StatusCode};
use serde_json::{Value, json};

use super::inbound::{CLIENT, Shape, header, shape_of};
use super::{INTERNAL_ERROR, INVALID_REQUEST, RpcError, TRANSPORT, check_params, method_not_found};
use crate::server::Server;

/// Newest first; a client that asks for another one gets the first.
const VERSIONS: [&str; 5] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05", "2024-10-07"];
const MAX_BATCH: usize = 100;

fn refuse(status: StatusCode, code: i32, message: impl Into<String>) -> Response {
    RpcError::new(code, message).response(status, Value::Null)
}

/// These clients must take both kinds of answer.
pub fn accepts(headers: &HeaderMap) -> Result<(), Box<Response>> {
    let accept = header(headers, "accept").unwrap_or_default();
    if accept.contains("application/json") && accept.contains("text/event-stream") {
        return Ok(());
    }
    let message = "Not Acceptable: Client must accept both application/json and text/event-stream";
    Err(Box::new(refuse(StatusCode::NOT_ACCEPTABLE, TRANSPORT, message)))
}

static INITIALIZE: LazyLock<Value> = LazyLock::new(|| {
    let (info, capabilities) = &*CLIENT;
    json!({ "type": "object", "required": ["protocolVersion", "capabilities", "clientInfo"], "properties": {
        "protocolVersion": { "type": "string" }, "capabilities": capabilities, "clientInfo": info } })
});

fn initialize_problem(message: &Value) -> Option<String> {
    check_params(&INITIALIZE, message.get("params").cloned().as_mut()).err()
}

pub async fn serve(server: &Server, headers: &HeaderMap, messages: Vec<Value>) -> Response {
    if let Err(response) = accepts(headers) {
        return *response;
    }
    if messages.len() > MAX_BATCH {
        let message = format!("Invalid Request: Batch must not exceed {MAX_BATCH} messages");
        return refuse(StatusCode::BAD_REQUEST, INVALID_REQUEST, message);
    }
    let signs_in = messages.iter().any(|m| m["method"] == "initialize" && initialize_problem(m).is_none());
    if signs_in && messages.len() > 1 {
        let message = "Invalid Request: Only one initialization request is allowed";
        return refuse(StatusCode::BAD_REQUEST, INVALID_REQUEST, message);
    }
    if !signs_in
        && let Some(version) =
            header(headers, "mcp-protocol-version").filter(|v| !VERSIONS.contains(&v.as_str()))
    {
        let message = format!(
            "Bad Request: Unsupported protocol version: {version} (supported versions: {})",
            VERSIONS.join(", ")
        );
        return refuse(StatusCode::BAD_REQUEST, TRANSPORT, message);
    }
    let mut events = String::new();
    for mut message in messages {
        if shape_of(&message) != Some(Shape::Request) {
            continue;
        }
        let id = super::id_of(&message);
        let answer = match answer(server, &mut message).await {
            Ok(result) => json!({ "result": result, "jsonrpc": "2.0", "id": id }),
            Err(error) => error.answer(id),
        };
        events.push_str(&super::event(&answer));
    }
    if events.is_empty() {
        return StatusCode::ACCEPTED.into_response();
    }
    super::event_stream(Body::from(events))
}

async fn answer(server: &Server, message: &mut Value) -> Result<Value, RpcError> {
    match message["method"].as_str().unwrap_or_default() {
        "initialize" => {
            if let Some(problem) = initialize_problem(message) {
                return Err(RpcError::new(INTERNAL_ERROR, problem));
            }
            let asked = message["params"]["protocolVersion"].as_str().unwrap_or_default();
            Ok(json!({
                "protocolVersion": VERSIONS.into_iter().find(|v| *v == asked).unwrap_or(VERSIONS[0]),
                "capabilities": server.capabilities(),
                "serverInfo": server.info(),
                "instructions": server.instructions(),
            }))
        }
        "ping" => Ok(json!({})),
        _ => super::tools(server, message).await.unwrap_or_else(|| Err(method_not_found())),
    }
}
