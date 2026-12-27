//! The gates in front of the protocol, in the order of specs/013 R5: everything
//! that decides who may call happens here.

use std::net::SocketAddr;

use acta_agents::api_keys::{parse_key, touch_last_used, verify_key};
use acta_platform::config::Config;
use acta_platform::platform_settings::get_platform_settings;
use acta_platform::{App, Result};
use acta_platform::{client, host};
use axum::Json;
use axum::extract::{ConnectInfo, Request, State};
use axum::response::{IntoResponse, Response};
use http::request::Parts;
use http::{HeaderMap, Method, StatusCode, header};
use serde_json::json;

use crate::limits::{AUTH_RETRY_AFTER_SEC, auth_blocked, record_auth_failure, take_request};
use crate::principal::{Principal, load_principal};
use crate::protocol::{self, MAX_BODY};
use crate::server::Server;
use crate::sign_in;

pub async fn handle(State(app): State<App>, request: Request) -> Response {
    // A task of its own: a client that hangs up does not stop a write between
    // its commit and what follows from it.
    let served = tokio::spawn(async move { serve(app, request).await.unwrap_or_else(failed) });
    served.await.unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn serve(app: App, request: Request) -> Result<Response> {
    let (head, body) = request.into_parts();
    let Caller { principal, reports } = match enter(&app, &head, MAX_BODY).await? {
        Ok(caller) => caller,
        Err(answer) => return Ok(answer),
    };
    let user_agent = text(&head.headers, header::USER_AGENT).map(str::to_owned);
    let server = Server { app, principal, user_agent, reports };
    Ok(protocol::serve(&server, &head.headers, body).await)
}

#[allow(clippy::needless_pass_by_value, reason = "stands where the error is given away")]
pub fn failed(e: acta_platform::Error) -> Response {
    tracing::error!(error = %e, "request to /mcp failed");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

pub fn not_found() -> Response {
    (StatusCode::NOT_FOUND, [(header::CONTENT_TYPE, "text/plain")], "Not Found").into_response()
}

/// Says where a program can sign in (RFC 9728): it finds the rest by itself.
fn unauthorized(config: &Config, request: &Parts) -> Response {
    let body = json!({
        "error": "unauthorized",
        "message": "Sign in through the browser (OAuth) or with an ActaTempus API key (Bearer)."
    });
    let mut challenge = format!(
        r#"Bearer realm="acta-tempus", resource_metadata="{}""#,
        sign_in::metadata_url(config, request)
    );
    if request.headers.contains_key(header::AUTHORIZATION) {
        challenge.push_str(r#", error="invalid_token""#);
    }
    (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, challenge)], Json(body)).into_response()
}

fn too_many(retry_after_sec: i64) -> Response {
    let body = json!({ "error": "rate_limited", "message": "Too many requests." });
    let headers = [(header::RETRY_AFTER, retry_after_sec.to_string())];
    (StatusCode::TOO_MANY_REQUESTS, headers, Json(body)).into_response()
}

fn text(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok()
}

/// Gates 2 to 5: what the request itself tells, before anybody looks at its key.
fn refused(config: &Config, request: &Parts, max_body: usize) -> Option<Response> {
    // Invisible unless asked on an allowed host.
    if !config.mcp_hosts.contains(&host::name(&request.headers, &request.uri)) {
        return Some(not_found());
    }
    // A browser page of another origin cannot call (agents send no Origin).
    let origin = request.headers.get(header::ORIGIN).filter(|origin| !origin.is_empty());
    if origin.is_some_and(|o| !config.mcp_origins.iter().any(|allowed| allowed.as_bytes() == o.as_bytes())) {
        return Some((StatusCode::FORBIDDEN, "Forbidden").into_response());
    }
    if request.method != Method::POST {
        let headers = [(header::ALLOW, "POST")];
        return Some((StatusCode::METHOD_NOT_ALLOWED, headers, "Method Not Allowed").into_response());
    }
    let length = text(&request.headers, header::CONTENT_LENGTH).and_then(|v| v.parse::<u64>().ok());
    length.filter(|length| *length > max_body as u64).map(|_| {
        // The body stays unread, so the connection cannot carry another request.
        let headers = [(header::CONNECTION, "close")];
        (StatusCode::PAYLOAD_TOO_LARGE, headers, "Payload Too Large").into_response()
    })
}

/// Who came through the gates.
pub struct Caller {
    pub principal: Principal,
    /// Agents may report to the developers.
    pub reports: bool,
}

/// The gates 1 to 8. An inner `Err` is the answer for who may not come in.
pub async fn enter(app: &App, request: &Parts, max_body: usize) -> Result<Result<Caller, Response>> {
    // 1: invisible unless switched on. The other gates before the key are free,
    // so what they refuse asks the database for nothing but the switch.
    if let Some(refused) = refused(&app.config, request, max_body) {
        let on = get_platform_settings(app).await?.mcp_enabled;
        return Ok(Err(if on { refused } else { not_found() }));
    }

    // 6: failed attempts count per address behind a proxy that reports it, else
    // per presented key (a header that is no key costs no lookup).
    let parts = parse_key(text(&request.headers, header::AUTHORIZATION));
    let counter = match &app.config.address_header {
        Some(_) => {
            let peer = request.extensions.get::<ConnectInfo<SocketAddr>>().map(|peer| peer.0);
            Some(format!("addr:{}", client::address(&app.config, &request.headers, peer)))
        }
        None => parts.as_ref().map(|parts| format!("key:{}", parts.lookup)),
    };
    let blocked = async {
        match &counter {
            Some(counter) => auth_blocked(app, counter).await,
            None => Ok(false),
        }
    };
    let key = async {
        match &parts {
            Some(parts) => verify_key(app, parts).await,
            None => Ok(None),
        }
    };
    // Asked at the same time, answered in the order of the gates.
    let (settings, blocked, key) = tokio::try_join!(get_platform_settings(app), blocked, key)?;
    if !settings.mcp_enabled {
        return Ok(Err(not_found()));
    }
    if blocked {
        return Ok(Err(too_many(AUTH_RETRY_AFTER_SEC)));
    }

    // 7 and 8: who it is, and whether the key has requests left this minute.
    let (principal, within) = match key {
        Some(key) => {
            let id = key.id.clone();
            tokio::try_join!(load_principal(app, key), take_request(app, &id))?
        }
        None => (None, false),
    };
    let Some(principal) = principal else {
        if let Some(counter) = &counter {
            record_auth_failure(app, counter).await?;
        }
        return Ok(Err(unauthorized(&app.config, request)));
    };
    if !within {
        return Ok(Err(too_many(60)));
    }
    if let Err(e) = touch_last_used(app, &principal.key).await {
        tracing::warn!(error = %e, "last use of a key not noted");
    }
    Ok(Ok(Caller { principal, reports: settings.agent_reports_enabled }))
}
