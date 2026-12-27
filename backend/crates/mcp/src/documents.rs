//! A file for an entry (`POST /mcp/entries/{id}/documents`, form field `file`).
//! It is no tool: a file has no place in the JSON of a call. The gates are those
//! of `/mcp`, the rules those of a write; the files themselves are kept by an
//! area that this one does not know.

use acta_agents::api_keys::ApiKeyScope;
use acta_entries::rule;
use acta_platform::language::speaking;
use acta_platform::session::load_actor;
use acta_platform::{Actor, App, Error, Result};
use acta_rules::agent::AgentReason;
use acta_rules::i18n::{AppLocale, Text, t};
use acta_rules::permissions::Role;
use axum::Json;
use axum::extract::{Path, Request, State};
use axum::response::{IntoResponse, Response};
use futures::future::BoxFuture;
use http::StatusCode;
use serde_json::json;

use crate::handler::{Caller, enter, failed};
use crate::shape::refusal;
use crate::tools::Call;

/// A file on its way to an entry.
pub struct Upload {
    /// The person, in the organisation of their key.
    pub user: Actor,
    pub key_id: String,
    pub entry_id: String,
    /// With the file still unread.
    pub request: Request,
}

pub type Store = fn(App, Upload) -> BoxFuture<'static, Response>;

#[derive(Clone, Copy)]
pub struct Uploads {
    /// Bytes of a request at most.
    pub max_body: usize,
    pub store: Store,
}

pub async fn handle(
    State((app, uploads)): State<(App, Uploads)>,
    Path(entry_id): Path<String>,
    request: Request,
) -> Response {
    let (head, body) = request.into_parts();
    let admitted = async {
        let caller = match enter(&app, &head, uploads.max_body).await? {
            Ok(caller) => caller,
            Err(answer) => return Ok(Err(answer)),
        };
        admit(&app, caller, &entry_id).await
    };
    match admitted.await {
        Ok(Ok((user, key_id, locale))) => {
            let request = Request::from_parts(head, body);
            speaking(locale, (uploads.store)(app, Upload { user, key_id, entry_id, request })).await
        }
        Ok(Err(answer)) => answer,
        Err(e) => failed(e),
    }
}

/// The person, their key and their language, when the key may change the entry.
async fn admit(
    app: &App,
    caller: Caller,
    entry_id: &str,
) -> Result<Result<(Actor, String, AppLocale), Response>> {
    let p = caller.principal;
    let refuse = |status: StatusCode, reason: &str, message: &str| {
        Ok(Err((status, Json(json!({ "error": reason, "message": message }))).into_response()))
    };
    if !p.may(ApiKeyScope::Book) {
        return refuse(StatusCode::FORBIDDEN, "forbidden", &t(p.locale, "mcp.noBooking", &[]));
    }
    let call = Call { app, p: &p, via: String::new() };
    if let Err(e) = call.check_entry(entry_id).await {
        let Some(broken) = rule(&e) else { return Err(e) };
        let missing = broken.reason == AgentReason::NotFound;
        let status = if missing { StatusCode::NOT_FOUND } else { StatusCode::FORBIDDEN };
        let message = refusal(&p, broken, None)["message"].take();
        return refuse(status, broken.reason.as_str(), message.as_str().unwrap_or_default());
    }
    let account =
        load_actor(&app.db, p.user_id()).await?.ok_or_else(|| Error::unauthenticated(Text::NONE))?;
    // The organisation is the key's; an admin's rights never come this way.
    let user = Actor {
        org_id: Some(p.org_id().to_owned()),
        solo: p.personal,
        role: Role::Member,
        is_superadmin: false,
        ..account
    };
    Ok(Ok((user, p.key.id, p.locale)))
}
