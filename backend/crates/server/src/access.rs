//! Who may call: finds the person behind the cookie, then holds the call
//! against the tables of the areas.

use std::collections::HashMap;
use std::sync::Arc;

use acta_platform::access::{Access, Need};
use acta_platform::session::{Actor, SESSION_COOKIE, validate_session};
use acta_platform::{App, cookies, rpc::to_connect};
use axum::extract::{Request, State};
use axum::http::header;
use axum::middleware::Next;
use axum::response::Response;
use connectrpc::interceptor::RequestHead;
use connectrpc::{ConnectError, ErrorCode, Interceptor};

/// What the web app asks first and after every change.
pub const WHO_AM_I: &str = "/acta.accounts.v1.SessionService/Me";

/// Puts the person and the session into the request's extensions; both stay
/// away without a valid cookie. A renewed session renews the cookie; so does
/// [`WHO_AM_I`], because the answer that renewed it may never have arrived.
pub async fn sign_in(State(app): State<App>, mut req: Request, next: Next) -> Response {
    let Some(token) = cookies::get(req.headers(), SESSION_COOKIE).map(str::to_owned) else {
        return next.run(req).await;
    };
    let mut renewed = None;
    match validate_session(&app.db, &token).await {
        Ok(Some((actor, session))) => {
            if session.renewed || req.uri().path() == WHO_AM_I {
                renewed = cookies::keep_session(&app.config, &token, session.expires_at);
            }
            req.extensions_mut().insert(actor);
            req.extensions_mut().insert(session);
        }
        Ok(None) => {}
        Err(e) => {
            // Not "signed out": the browser would drop a page that is fine.
            tracing::error!(error = %e, "session lookup failed");
            let mut res = Response::new("database unavailable".into());
            *res.status_mut() = axum::http::StatusCode::SERVICE_UNAVAILABLE;
            return res;
        }
    }
    let mut res = next.run(req).await;
    // A call that sets this cookie itself (sign-in, sign-out) has the last word.
    let own = format!("{SESSION_COOKIE}=");
    let set =
        res.headers().get_all(header::SET_COOKIE).iter().any(|c| c.as_bytes().starts_with(own.as_bytes()));
    if let Some(cookie) = renewed
        && !set
    {
        res.headers_mut().append(header::SET_COOKIE, cookie);
    }
    res
}

#[derive(Clone)]
pub struct Gate(Arc<HashMap<&'static str, Need>>);

impl Gate {
    pub fn new(tables: &[&Access]) -> Self {
        Self(Arc::new(tables.iter().flat_map(|t| t.iter().copied()).collect()))
    }
}

#[connectrpc::async_trait]
impl Interceptor for Gate {
    async fn intercept_head(&self, head: &mut RequestHead<'_>) -> Result<(), ConnectError> {
        let call = head.path().trim_start_matches('/').to_owned();
        let Some(need) = self.0.get(call.as_str()).copied() else {
            tracing::error!(call, "call without a line in the access table");
            return Err(ConnectError::new(ErrorCode::PermissionDenied, ""));
        };
        if need == Need::Public {
            return Ok(());
        }
        let Some(actor) = head.extensions_mut().get::<Actor>() else {
            return Err(ConnectError::new(ErrorCode::Unauthenticated, ""));
        };
        match need {
            Need::Can(ability) => actor.require(ability).map_err(to_connect),
            Need::Account => actor.whole().map_err(to_connect),
            Need::Public | Need::SignedIn => Ok(()),
        }
    }
}
