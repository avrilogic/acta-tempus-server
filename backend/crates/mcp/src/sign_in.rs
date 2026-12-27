//! How a program gets a key by itself (specs/024): the documents that lead it to the
//! page where the person says yes, and the calls before and after. The rules are in
//! [`acta_agents::programs`]; the page is part of the web app.
//!
//! None of these calls knows a cookie, so another site cannot do anything with them in
//! somebody's name.

use acta_agents::api_keys::ApiKeyScope;
use acta_agents::programs::{self, Fetch, PAGE, Refused};
use acta_platform::config::Config;
use acta_platform::platform_settings::get_platform_settings;
use acta_platform::{App, host};
use axum::extract::rejection::{FormRejection, JsonRejection};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Form, Json, Router};
use http::request::Parts;
use http::{HeaderMap, StatusCode, Uri, header};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::handler::{failed, not_found};

const RESOURCE: &str = "/.well-known/oauth-protected-resource";
const SERVER: &str = "/.well-known/oauth-authorization-server";
const MAX_BODY: usize = 64 << 10;

pub fn routes(app: &App) -> Router {
    Router::new()
        .route(RESOURCE, get(resource))
        .route(&format!("{RESOURCE}/mcp"), get(resource))
        .route(SERVER, get(server))
        // Not the web app: a program that looks for something else must not get HTML.
        .route("/.well-known/{*rest}", any(async || StatusCode::NOT_FOUND))
        .route("/oauth/register", post(register))
        .route("/oauth/token", post(token))
        .route("/oauth/revoke", post(revoke))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(app.clone(), while_on))
        .with_state(app.clone())
}

/// Nothing of this exists while the platform has `/mcp` switched off.
async fn while_on(State(app): State<App>, request: Request, next: Next) -> Response {
    let mut answer = match get_platform_settings(&app).await {
        Ok(settings) if settings.mcp_enabled => next.run(request).await,
        Ok(_) => not_found(),
        Err(e) => failed(e),
    };
    answer.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    answer
}

/// The host as the program knows it: it compares the address with the one it has.
fn asked_at(config: &Config, headers: &HeaderMap, uri: &Uri) -> String {
    let scheme = if config.origin.starts_with("https://") { "https" } else { "http" };
    format!("{scheme}://{}", host::authority(headers, uri))
}

pub fn metadata_url(config: &Config, request: &Parts) -> String {
    format!("{}{RESOURCE}/mcp", asked_at(config, &request.headers, &request.uri))
}

/// What `/mcp` is and who hands out keys for it (RFC 9728).
async fn resource(State(app): State<App>, uri: Uri, headers: HeaderMap) -> Response {
    if !app.config.mcp_hosts.contains(&host::name(&headers, &uri)) {
        return not_found();
    }
    Json(json!({
        "resource": format!("{}/mcp", asked_at(&app.config, &headers, &uri)),
        "resource_name": "ActaTempus",
        "authorization_servers": [programs::issuer(&app.config, &headers, &uri)],
        "scopes_supported": scopes(),
        "bearer_methods_supported": ["header"],
    }))
    .into_response()
}

/// The authorization server (RFC 8414).
async fn server(State(app): State<App>, uri: Uri, headers: HeaderMap) -> Json<Value> {
    let issuer = programs::issuer(&app.config, &headers, &uri);
    Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}{PAGE}"),
        "token_endpoint": format!("{issuer}/oauth/token"),
        "registration_endpoint": format!("{issuer}/oauth/register"),
        "revocation_endpoint": format!("{issuer}/oauth/revoke"),
        "scopes_supported": scopes(),
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "revocation_endpoint_auth_methods_supported": ["none"],
        "authorization_response_iss_parameter_supported": true,
    }))
}

fn scopes() -> [&'static str; 6] {
    ApiKeyScope::ALL.map(ApiKeyScope::as_str)
}

fn refuse(refused: &Refused) -> Response {
    let body = json!({ "error": refused.code, "error_description": refused.description });
    (StatusCode::BAD_REQUEST, Json(body)).into_response()
}

fn unreadable(code: &'static str, why: &str) -> Response {
    refuse(&Refused { code, description: why.to_owned() })
}

#[derive(Deserialize)]
struct Introduction {
    #[serde(default)]
    client_name: String,
    #[serde(default)]
    redirect_uris: Vec<String>,
}

/// A program introduces itself (RFC 7591).
async fn register(body: Result<Json<Introduction>, JsonRejection>) -> Response {
    let Ok(Json(said)) = body else {
        return unreadable("invalid_client_metadata", "the body must be JSON with redirect_uris");
    };
    match programs::introduce(&said.client_name, said.redirect_uris) {
        Ok((id, client)) => {
            let body = json!({
                "client_id": id,
                "client_name": client.name,
                "redirect_uris": client.redirects,
                "token_endpoint_auth_method": "none",
                "grant_types": ["authorization_code"],
                "response_types": ["code"],
            });
            (StatusCode::CREATED, Json(body)).into_response()
        }
        Err(refused) => refuse(&refused),
    }
}

/// The code for the key.
async fn token(State(app): State<App>, body: Result<Form<Fetch>, FormRejection>) -> Response {
    let Ok(Form(fetch)) = body else { return unreadable("invalid_request", "the body must be a form") };
    match programs::fetch(&app, &fetch).await {
        Ok(Ok(granted)) => Json(granted).into_response(),
        Ok(Err(refused)) => refuse(&refused),
        Err(e) => failed(e),
    }
}

#[derive(Deserialize)]
struct Return {
    token: String,
}

/// A program gives its key back (RFC 7009): 200 also for one that is none.
async fn revoke(State(app): State<App>, body: Result<Form<Return>, FormRejection>) -> Response {
    let Ok(Form(Return { token })) = body else {
        return unreadable("invalid_request", "the body must be a form with a token");
    };
    match programs::give_back(&app, &token).await {
        Ok(()) => StatusCode::OK.into_response(),
        Err(e) => failed(e),
    }
}
