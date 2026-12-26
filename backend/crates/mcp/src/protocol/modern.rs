//! Revision 2026-07-28: every request says who asks and what it can do, and is
//! answered with one JSON body.

use axum::Json;
use axum::response::{IntoResponse, Response};
use http::{HeaderMap, StatusCode};
use serde_json::{Value, json};

use super::inbound::check_headers;
use super::{INVALID_PARAMS, MODERN, RpcError, UNSUPPORTED_VERSION, id_of, listen, method_not_found};
use crate::server::Server;

pub const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

pub async fn serve(server: &Server, headers: &HeaderMap, mut message: Value, revision: &str) -> Response {
    let id = id_of(&message);
    if revision != MODERN {
        return RpcError::new(UNSUPPORTED_VERSION, format!("Unsupported protocol version: {revision}"))
            .with(json!({ "supported": [MODERN], "requested": revision }))
            .response(StatusCode::BAD_REQUEST, id);
    }
    if message.get("id").is_none() {
        return StatusCode::ACCEPTED.into_response();
    }
    if let Err(error) = check_headers(headers, &message) {
        return error.response(StatusCode::BAD_REQUEST, id);
    }
    // Lists may be kept, by nobody but this client, and are stale at once.
    let mut cached = true;
    let result = match message["method"].as_str().unwrap_or_default() {
        "server/discover" => Ok(json!({
            "supportedVersions": [MODERN],
            "capabilities": server.capabilities(),
            "instructions": server.instructions(),
        })),
        "subscriptions/listen" => {
            return match listen::wanted(&message) {
                Some(wanted) => listen::serve(server, id, wanted),
                None => RpcError::new(
                    INVALID_PARAMS,
                    "Invalid params: 'notifications' is required and must be a valid SubscriptionFilter",
                )
                .response(StatusCode::OK, id),
            };
        }
        method => {
            cached = method != "tools/call";
            match super::tools(server, &mut message).await {
                Some(result) => result,
                None => return method_not_found().response(StatusCode::NOT_FOUND, id),
            }
        }
    };
    let mut result = match result {
        Ok(result) => result,
        Err(error) => return error.response(StatusCode::OK, id),
    };
    result["resultType"] = json!("complete");
    if cached {
        result["ttlMs"] = json!(0);
        result["cacheScope"] = json!("private");
    }
    result["_meta"] = json!({ SERVER_KEY: server.info() });
    Json(json!({ "result": result, "jsonrpc": "2.0", "id": id })).into_response()
}
