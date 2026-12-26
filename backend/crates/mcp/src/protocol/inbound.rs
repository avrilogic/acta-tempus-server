//! Which protocol a request speaks: the revision 2026-07-28 with its envelope
//! in every call, or the older one with the `initialize` handshake. Headers and
//! body must say the same.

use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use http::HeaderMap;
use serde_json::{Map, Value, json};

use super::{HEADER_MISMATCH, INVALID_PARAMS, INVALID_REQUEST, MODERN, RpcError};
use crate::schema::{self, check, whole};

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_KEY: &str = "io.modelcontextprotocol/clientInfo";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const RELATED_TASK_KEY: &str = "io.modelcontextprotocol/related-task";

pub enum Inbound {
    /// One or more messages of the older protocol.
    Legacy(Vec<Value>),
    Modern {
        message: Value,
        revision: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Request,
    Notification,
    /// A result or an error, which nobody asked the client for.
    Reply,
}

/// The shape of a JSON-RPC message, `None` when it is none.
pub fn shape_of(message: &Value) -> Option<Shape> {
    let fields = message.as_object().filter(|m| m.get("jsonrpc").is_some_and(|v| v == "2.0"))?;
    let only = |known: &[&str]| fields.keys().all(|k| known.contains(&k.as_str()));
    let id = || fields.get("id").is_some_and(|id| id.is_string() || whole(id).is_some());
    if fields.contains_key("method") {
        let request = fields.contains_key("id");
        let known = only(&["jsonrpc", "id", "method", "params"]);
        let valid = known && fields["method"].is_string() && fields.get("params").is_none_or(valid_params);
        (valid && (!request || id())).then_some(if request { Shape::Request } else { Shape::Notification })
    } else if let Some(result) = fields.get("result") {
        let meta = result.get("_meta");
        let valid = result.is_object() && meta.is_none_or(Value::is_object);
        (valid && id() && only(&["jsonrpc", "id", "result"])).then_some(Shape::Reply)
    } else {
        let error = fields.get("error")?;
        let valid = whole(&error["code"]).is_some() && error["message"].is_string();
        let named = !fields.contains_key("id") || id();
        (valid && named && only(&["jsonrpc", "id", "error"])).then_some(Shape::Reply)
    }
}

fn valid_params(params: &Value) -> bool {
    let Some(params) = params.as_object() else { return false };
    let Some(meta) = params.get("_meta") else { return true };
    meta.as_object().is_some_and(|meta| {
        meta.get("progressToken").is_none_or(|t| t.is_string() || whole(t).is_some())
            && meta.get(RELATED_TASK_KEY).is_none_or(|task| task["taskId"].is_string())
    })
}

/// A header as text, without the spaces around it.
pub fn header(headers: &HeaderMap, name: &str) -> Option<String> {
    let mut values = headers.get_all(name).iter().peekable();
    values.peek()?;
    // Bytes above ASCII are Latin-1, several headers of a name one list.
    let text = |bytes: &[u8]| bytes.iter().map(|b| char::from(*b)).collect::<String>();
    let all: Vec<String> = values.map(|v| text(v.as_bytes())).collect();
    Some(all.join(", ").trim_matches([' ', '\t']).to_owned())
}

fn is_modern(version: &str) -> bool {
    version >= MODERN
}

fn meta_of(message: &Value) -> Option<&Map<String, Value>> {
    message["params"]["_meta"].as_object()
}

/// The client's name in the envelope.
pub fn client_of(message: &Value) -> Option<&str> {
    meta_of(message)?.get(CLIENT_KEY)?["name"].as_str()
}

fn mismatch(header: &str, body: String) -> RpcError {
    RpcError::new(HEADER_MISMATCH, format!("Bad Request: the request headers and body disagree: {body}"))
        .with(json!({ "mismatch": { "header": header, "body": body } }))
}

/// What a client says about itself and can do. In the order in which problems
/// are named.
pub static CLIENT: LazyLock<(Value, Value)> = LazyLock::new(|| {
    let text = json!({ "type": "string" });
    let flag = json!({ "type": "boolean" });
    let any = json!({ "type": "record", "values": {} });
    let anys = json!({ "type": "record", "values": any });
    let info = json!({ "type": "object", "required": ["name", "version"], "properties": {
        "name": text, "title": text,
        "icons": { "type": "array", "items": { "type": "object", "required": ["src"], "properties": {
            "src": text, "mimeType": text, "sizes": { "type": "array", "items": text },
            "theme": { "enum": ["light", "dark"] } } } },
        "version": text, "websiteUrl": text, "description": text } });
    let capabilities = json!({ "type": "object", "properties": {
        "experimental": anys,
        "sampling": { "type": "object", "properties": { "context": any, "tools": any } },
        "elicitation": { "type": "object", "properties": {
            "form": { "type": "object", "properties": { "applyDefaults": flag } }, "url": any } },
        "roots": { "type": "object", "properties": { "listChanged": flag } },
        "extensions": anys } });
    (info, capabilities)
});

static ENVELOPE: LazyLock<Value> = LazyLock::new(|| {
    let (info, capabilities) = &*CLIENT;
    json!({ "type": "object", "required": [VERSION_KEY, CAPABILITIES_KEY], "properties": {
        VERSION_KEY: { "type": "string" },
        CLIENT_KEY: info,
        CAPABILITIES_KEY: capabilities,
        "io.modelcontextprotocol/logLevel": {
            "enum": ["debug", "info", "notice", "warning", "error", "critical", "alert", "emergency"] } } })
});

/// What is wrong with an envelope as (key, problem): missing keys first.
fn envelope_problems(meta: &Map<String, Value>) -> Vec<(String, String)> {
    let missing = |key: &str| !meta.contains_key(key);
    let mut problems: Vec<(String, String)> = [VERSION_KEY, CAPABILITIES_KEY]
        .into_iter()
        .filter(|key| missing(key))
        .map(|key| (key.to_owned(), "missing".to_owned()))
        .collect();
    let issues = check(&ENVELOPE, Some(&mut Value::Object(meta.clone())), &[]);
    let already = |i: &schema::Issue| i.path.len() == 1 && missing(&i.path());
    problems.extend(issues.iter().filter(|i| !already(i)).map(|i| (i.path(), i.message.clone())));
    problems
}

fn invalid_envelope((key, problem): &(String, String)) -> RpcError {
    let message = format!("Invalid _meta envelope for protocol revision {MODERN}: {key}: {problem}");
    RpcError::new(INVALID_PARAMS, message).with(json!({ "envelope": { "key": key, "problem": problem } }))
}

pub fn classify(headers: &HeaderMap, body: Value) -> Result<Inbound, RpcError> {
    let bad = |message: &str| Err(RpcError::new(INVALID_REQUEST, message));
    let body = match body {
        Value::Array(batch) => {
            if batch.is_empty() {
                return bad("Bad Request: empty JSON-RPC batch");
            }
            for element in &batch {
                if meta_of(element).is_some_and(|m| m.contains_key(VERSION_KEY)) {
                    return bad(
                        "Bad Request: JSON-RPC batches may not contain requests for protocol revision 2026-07-28 or later",
                    );
                }
                if shape_of(element).is_none() {
                    return bad("Bad Request: JSON-RPC batch contains an invalid message");
                }
            }
            return Ok(Inbound::Legacy(batch));
        }
        body => body,
    };
    let revision = match shape_of(&body) {
        None => return bad("Bad Request: the request body is not a valid JSON-RPC message"),
        Some(Shape::Reply) => None,
        Some(Shape::Request) => revision_of_request(headers, &body)?,
        Some(Shape::Notification) => revision_of_notification(headers, &body)?,
    };
    Ok(match revision {
        Some(revision) => Inbound::Modern { message: body, revision },
        None => Inbound::Legacy(vec![body]),
    })
}

/// The revision the envelope names, `None` for the older protocol.
fn revision_of_request(headers: &HeaderMap, body: &Value) -> Result<Option<String>, RpcError> {
    let method = body["method"].as_str().unwrap_or_default();
    let version = header(headers, "mcp-protocol-version");
    let modern_header = version.as_deref().filter(|v| is_modern(v));
    let meta = meta_of(body);
    let claim = meta.and_then(|m| Some((m, m.get(VERSION_KEY)?)));

    let signs_in = method == "initialize"
        && !claim
            .is_some_and(|(meta, v)| v.as_str().is_some_and(is_modern) && envelope_problems(meta).is_empty());
    if signs_in {
        return match modern_header {
            Some(version) => Err(mismatch(
                version,
                "an initialize request (legacy handshake) was sent with a modern MCP-Protocol-Version header"
                    .to_owned(),
            )),
            None => Ok(None),
        };
    }
    if let Some((meta, claimed)) = claim {
        if let Some(problem) = envelope_problems(meta).first() {
            return Err(invalid_envelope(problem));
        }
        let claimed = claimed.as_str().unwrap_or_default();
        if let Some(version) = version.filter(|v| v != claimed) {
            let body = format!(
                "the body envelope names protocol version {claimed} but the MCP-Protocol-Version header names {version}"
            );
            return Err(mismatch(&version, body));
        }
        if let Some(named) = header(headers, "mcp-method").filter(|m| m != method) {
            let body = format!("the body names method {method} but the Mcp-Method header names {named}");
            return Err(mismatch(&named, body));
        }
        return Ok(Some(claimed.to_owned()));
    }
    let Some(version) = modern_header else { return Ok(None) };
    let missing: Vec<String> = match meta {
        None => vec!["_meta".to_owned()],
        Some(meta) => envelope_problems(meta)
            .into_iter()
            .filter(|(_, problem)| problem == "missing")
            .map(|(key, _)| key)
            .collect(),
    };
    let message = format!(
        "Invalid params: the MCP-Protocol-Version header names protocol revision {version}, but the request is missing the required per-request envelope key(s): {}",
        missing.join(", ")
    );
    Err(RpcError::new(INVALID_PARAMS, message).with(json!({ "envelope": { "missing": missing } })))
}

fn revision_of_notification(headers: &HeaderMap, body: &Value) -> Result<Option<String>, RpcError> {
    let method = body["method"].as_str().unwrap_or_default();
    let version = header(headers, "mcp-protocol-version");
    let revision = match meta_of(body).and_then(|m| m.get(VERSION_KEY)) {
        Some(Value::String(claimed)) => {
            if let Some(version) = version.filter(|v| v != claimed) {
                let body = format!(
                    "the notification envelope names protocol version {claimed} but the MCP-Protocol-Version header names {version}"
                );
                return Err(mismatch(&version, body));
            }
            claimed.clone()
        }
        Some(other) => {
            let mut other = other.clone();
            let issues = check(&json!({ "type": "string" }), Some(&mut other), &[]);
            return Err(invalid_envelope(&(VERSION_KEY.to_owned(), schema::in_a_line(&issues))));
        }
        None => match version.filter(|v| is_modern(v)) {
            Some(version) => version,
            None => return Ok(None),
        },
    };
    let named = header(headers, "mcp-method").filter(|m| m != method && is_modern(&revision));
    match named {
        Some(named) => {
            let body = format!(
                "the notification body names method {method} but the Mcp-Method header names {named}"
            );
            Err(mismatch(&named, body))
        }
        None => Ok(Some(revision)),
    }
}

/// The headers the revision 2026-07-28 wants beside the envelope, so a proxy
/// can route without reading the body.
pub fn check_headers(headers: &HeaderMap, message: &Value) -> Result<(), RpcError> {
    let method = message["method"].as_str().unwrap_or_default();
    if header(headers, "mcp-protocol-version").is_none() {
        let claimed = meta_of(message).and_then(|m| m.get(VERSION_KEY)?.as_str()).unwrap_or_default();
        return Err(mismatch(
            "(missing)",
            format!(
                "the body envelope names protocol version {claimed} but the required MCP-Protocol-Version header is absent"
            ),
        ));
    }
    if header(headers, "mcp-method").is_none() {
        let body = format!("the body names method {method} but the required Mcp-Method header is absent");
        return Err(mismatch("(missing)", body));
    }
    let field = match method {
        "tools/call" | "prompts/get" => "name",
        "resources/read" => "uri",
        "tasks/get" | "tasks/update" | "tasks/cancel" => "taskId",
        _ => return Ok(()),
    };
    match (header(headers, "mcp-name"), message["params"][field].as_str()) {
        (None, Some(value)) => Err(mismatch(
            "(missing)",
            format!("the body carries params.{field}=\"{value}\" but the required Mcp-Name header is absent"),
        )),
        (None, None) => Ok(()),
        (Some(named), value) => match (decoded(&named), value) {
            (None, _) => {
                let body = "the Mcp-Name header carries an invalid Base64 sentinel value";
                Err(mismatch(&named, body.to_owned()))
            }
            (Some(name), Some(value)) if name != value => Err(mismatch(
                &named,
                format!(
                    "the body carries params.{field}=\"{value}\" but the Mcp-Name header names \"{name}\""
                ),
            )),
            _ => Ok(()),
        },
    }
}

/// A name that is no plain ASCII travels as `=?base64?…?=`.
fn decoded(name: &str) -> Option<String> {
    let Some(data) = name.strip_prefix("=?base64?").and_then(|rest| rest.strip_suffix("?=")) else {
        return Some(name.to_owned());
    };
    String::from_utf8(STANDARD.decode(data).ok()?).ok()
}
