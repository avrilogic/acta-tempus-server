//! MCP over HTTP, stateless: one POST, one answer. Two generations of clients:
//! revision 2026-07-28 (JSON answers, everything in the request) and the older
//! ones with `initialize` (answers as an event stream).

mod inbound;
mod legacy;
mod listen;
mod modern;

use axum::Json;
use axum::body::Body;
use axum::response::{IntoResponse, Response};
use futures::StreamExt;
use http::{HeaderMap, StatusCode, header};
use serde_json::{Map, Value, json};

use crate::schema::{self, Issue, whole};
use crate::server::Server;
use inbound::Inbound;

pub use inbound::client_of;

/// The newest revision, which is also the first of its generation.
pub const MODERN: &str = "2026-07-28";
pub const MAX_BODY: usize = 256 * 1024;

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
pub const INVALID_PARAMS: i32 = -32602;
const INTERNAL_ERROR: i32 = -32603;
/// The SDK's code for whatever goes wrong before JSON-RPC.
const TRANSPORT: i32 = -32000;
const HEADER_MISMATCH: i32 = -32020;
const UNSUPPORTED_VERSION: i32 = -32022;

#[derive(Clone, Debug, PartialEq)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), data: None }
    }

    fn with(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    /// The message of an answer to `id`.
    fn answer(self, id: Value) -> Value {
        let mut error = json!({ "code": self.code, "message": self.message });
        if let Some(data) = self.data {
            error["data"] = data;
        }
        json!({ "jsonrpc": "2.0", "id": id, "error": error })
    }

    fn response(self, status: StatusCode, id: Value) -> Response {
        (status, Json(self.answer(id))).into_response()
    }
}

fn method_not_found() -> RpcError {
    RpcError::new(METHOD_NOT_FOUND, "Method not found")
}

/// The id to answer to when a message cannot be served.
fn id_of(message: &Value) -> Value {
    match &message["id"] {
        id if !message["method"].is_string() || !(id.is_string() || id.is_number()) => Value::Null,
        id => whole(id).map_or_else(|| id.clone(), Value::from),
    }
}

/// Whatever parameters come with it.
fn is_json(headers: &HeaderMap) -> bool {
    inbound::header(headers, "content-type").is_some_and(|value| {
        value.split(';').next().is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
    })
}

enum Unread {
    TooLarge,
    Broken,
}

async fn read(body: Body) -> Result<Vec<u8>, Unread> {
    let mut stream = body.into_data_stream();
    let mut bytes = vec![];
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| Unread::Broken)?;
        if bytes.len() + chunk.len() > MAX_BODY {
            return Err(Unread::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub async fn serve(server: &Server, headers: &HeaderMap, body: Body) -> Response {
    let refuse = |status, code, message: &str| RpcError::new(code, message).response(status, Value::Null);
    if !is_json(headers) {
        let message = "Unsupported Media Type: Content-Type must be application/json";
        return refuse(StatusCode::UNSUPPORTED_MEDIA_TYPE, TRANSPORT, message);
    }
    let bytes = match read(body).await {
        Ok(bytes) => bytes,
        Err(Unread::TooLarge) => {
            let message = format!("Payload Too Large: Request body must not exceed {MAX_BODY} bytes");
            return refuse(StatusCode::PAYLOAD_TOO_LARGE, TRANSPORT, &message);
        }
        Err(Unread::Broken) => {
            let message = "Parse error: the request body could not be read";
            return refuse(StatusCode::BAD_REQUEST, PARSE_ERROR, message);
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    let Ok(body) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        // Without JSON nobody can tell the generation; the older one answers.
        if let Err(response) = legacy::accepts(headers) {
            return *response;
        }
        return refuse(StatusCode::BAD_REQUEST, PARSE_ERROR, "Parse error: Invalid JSON");
    };
    let id = id_of(&body);
    match inbound::classify(headers, body) {
        Err(error) => {
            tracing::debug!(code = error.code, error.message, "refused a request to /mcp");
            error.response(StatusCode::BAD_REQUEST, id)
        }
        Ok(Inbound::Legacy(messages)) => legacy::serve(server, headers, messages).await,
        Ok(Inbound::Modern { message, revision }) => modern::serve(server, headers, message, &revision).await,
    }
}

/// `params` against the schema of a method. Whole numbers come back as such.
fn check_params(schema: &Value, params: Option<&mut Value>) -> Result<(), String> {
    let issues: Vec<Issue> = schema::check(schema, params, &[Value::from("params")]);
    if issues.is_empty() { Ok(()) } else { Err(schema::as_json(&issues)) }
}

/// The calls both generations have.
async fn tools(server: &Server, message: &mut Value) -> Option<Result<Value, RpcError>> {
    match message["method"].as_str()? {
        "tools/list" => {
            let page = json!({ "type": "object", "properties": { "cursor": { "type": "string" } } });
            if let Some(params) = message.get_mut("params")
                && let Err(problem) = check_params(&page, Some(params))
            {
                return Some(Err(RpcError::new(INTERNAL_ERROR, problem)));
            }
            Some(Ok(json!({ "tools": server.tools() })))
        }
        "tools/call" => Some(call(server, message).await),
        _ => None,
    }
}

async fn call(server: &Server, message: &mut Value) -> Result<Value, RpcError> {
    let schema = json!({ "type": "object", "required": ["name"], "properties": {
        "name": { "type": "string" },
        "arguments": { "type": "record", "values": {} },
        "task": { "type": "object", "properties": { "ttl": { "type": "number" } } } } });
    check_params(&schema, message.get_mut("params"))
        .map_err(|problem| RpcError::new(INVALID_PARAMS, format!("Invalid tools/call request: {problem}")))?;
    if message["params"].get("requestState").is_some_and(|state| !state.is_string()) {
        return Err(RpcError::new(INVALID_PARAMS, "Invalid or expired requestState")
            .with(json!({ "reason": "invalid_request_state" })));
    }
    let via = server.via(client_of(message));
    let params = &mut message["params"];
    let arguments = match params["arguments"].take() {
        Value::Object(arguments) => arguments,
        _ => Map::new(),
    };
    server.call(params["name"].as_str().unwrap_or_default(), arguments, via).await
}

fn event(message: &Value) -> String {
    format!("event: message\ndata: {message}\n\n")
}

/// An event stream, which no proxy may hold back.
fn event_stream(body: Body) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "text/event-stream"),
        (header::CACHE_CONTROL, "no-cache, no-transform"),
        (header::HeaderName::from_static("x-accel-buffering"), "no"),
    ];
    (headers, body).into_response()
}
