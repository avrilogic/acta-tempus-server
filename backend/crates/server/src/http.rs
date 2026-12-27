//! Every address of the service.

use std::time::Duration;

use acta_platform::access::Access;
use acta_platform::db;
use acta_platform::{App, host, language};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use connectrpc::{ConnectRpcService, Limits};
use tower::ServiceExt;

use crate::access::{Gate, sign_in};
use crate::webui;

/// Bytes of one call at most; files go through addresses of their own.
const MAX_CALL: usize = 2 << 20;

/// The tables of all areas.
const ACCESS: [&Access; 7] = [
    acta_accounts::rpc::ACCESS,
    acta_agents::rpc::ACCESS,
    acta_entries::rpc::ACCESS,
    acta_files::rpc::ACCESS,
    acta_leave::rpc::ACCESS,
    acta_signup::rpc::ACCESS,
    acta_worktime::rpc::ACCESS,
];

pub fn router(app: &App) -> Router {
    let gate = Gate::new(&ACCESS);
    let register = [
        acta_agents::rpc::register,
        acta_entries::rpc::register,
        acta_files::rpc::register,
        acta_leave::rpc::register,
        acta_signup::rpc::register,
        acta_worktime::rpc::register,
    ];
    let rpc = acta_accounts::rpc::register(app, connectrpc::Router::new(), |tx, org, by| {
        Box::pin(acta_entries::default_activities::seed_default_activities(tx, org, by))
    });
    let rpc = register.iter().fold(rpc, |router, register| register(app, router));
    let limits = Limits::default().with_max_request_body_size(MAX_CALL).with_max_message_size(MAX_CALL);
    let rpc = ConnectRpcService::new(rpc).with_limits(limits).with_interceptor(gate);

    let site_hosts = app.config.site_hosts.clone();
    // Everything with a cookie: the calls and the files.
    let signed_in = acta_files::http::routes(app)
        .merge(acta_accounts::http::routes(app))
        .fallback_service(rpc)
        .layer(middleware::from_fn(language::listen))
        .layer(middleware::from_fn_with_state(app.clone(), sign_in))
        .layer(middleware::from_fn_with_state(app.clone(), same_origin));

    let uploads = acta_mcp::Uploads {
        max_body: acta_files::http::MAX_BODY,
        store: |app, u| Box::pin(acta_files::http::attach(app, u.user, u.key_id, u.entry_id, u.request)),
    };

    Router::new()
        // Liveness: no look at the database, whose failure must make pods
        // unready and not restart them all.
        .route("/healthz", get(|| async { "ok" }))
        .route("/readyz", get(ready).with_state(app.clone()))
        // Agents come with an API key, never with a cookie.
        .merge(acta_mcp::routes(app, uploads))
        // Everything else is the web app; its files are for everybody and ask
        // for no session.
        .fallback(move |req: Request| async move {
            let path = req.uri().path();
            if path.starts_with("/acta.") || path.starts_with("/api/") {
                return signed_in.oneshot(req).await.unwrap_or_else(|e| match e {});
            }
            webui::serve(&req, &site_hosts)
        })
}

async fn ready(State(app): State<App>) -> Response {
    let answer = |status: StatusCode, body: serde_json::Value| (status, Json(body)).into_response();
    if app.is_shutting_down() {
        return answer(StatusCode::SERVICE_UNAVAILABLE, serde_json::json!({ "status": "draining" }));
    }
    let ping = db::query("select 1").execute(&app.db);
    // Longer than a slow connect: a probe that gives up earlier drops the
    // connection it was about to get, and the pod never becomes ready.
    match tokio::time::timeout(Duration::from_secs(4), ping).await {
        Ok(Ok(_)) => answer(StatusCode::OK, serde_json::json!({ "status": "ready", "db": "up" })),
        _ => {
            answer(StatusCode::SERVICE_UNAVAILABLE, serde_json::json!({ "status": "unready", "db": "down" }))
        }
    }
}

/// A page of another site cannot use the session cookie: a browser's
/// cross-origin request that could change something is refused. Requests
/// without these headers do not come from a browser.
async fn same_origin(State(app): State<App>, req: Request, next: Next) -> Response {
    if !allowed(&app, &req) {
        return (StatusCode::FORBIDDEN, "Cross-site request forbidden").into_response();
    }
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    if !headers.contains_key(header::X_CONTENT_TYPE_OPTIONS) {
        headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    }
    res
}

fn allowed(app: &App, req: &Request) -> bool {
    if matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        return true;
    }
    let text = |name: header::HeaderName| req.headers().get(name).and_then(|v| v.to_str().ok());
    let Some(origin) = text(header::ORIGIN) else { return true };
    if origin == app.config.origin || app.config.trusted_origins.iter().any(|o| o == origin) {
        return true;
    }
    let host = host::authority(req.headers(), req.uri());
    // Behind a proxy that renames the host only ORIGIN counts.
    app.config.origin.is_empty() && origin.split_once("://").is_some_and(|(_, h)| h == host)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    /// A call without a line in a table is refused for everybody, a line
    /// without a call is a typo.
    #[test]
    fn every_call_of_the_contract_has_its_line() {
        let proto = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../proto/acta");
        let mut calls = BTreeSet::new();
        for area in std::fs::read_dir(proto).unwrap() {
            for file in std::fs::read_dir(area.unwrap().path().join("v1")).unwrap() {
                let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
                let (mut package, mut service) = ("", "");
                for line in text.lines() {
                    let mut words = line.split_whitespace();
                    match (words.next(), words.next()) {
                        (Some("package"), Some(name)) => package = name.trim_end_matches(';'),
                        (Some("service"), Some(name)) => service = name,
                        (Some("rpc"), Some(call)) => {
                            let call = call.split('(').next().unwrap();
                            calls.insert(format!("{package}.{service}/{call}"));
                        }
                        _ => {}
                    }
                }
            }
        }
        let lines: BTreeSet<String> =
            ACCESS.iter().flat_map(|t| t.iter()).map(|(c, _)| (*c).to_owned()).collect();
        assert_eq!(calls.symmetric_difference(&lines).collect::<Vec<_>>(), Vec::<&String>::new());
        assert!(calls.contains(crate::access::WHO_AM_I.trim_start_matches('/')));
    }
}
