//! What this area answers beside the calls of the contract: the way to the page
//! where seats are managed, and what that page asks (docu/seats.md).

use acta_platform::answer::{Refusal, refusals};
use acta_platform::{Actor, App, Error, Result};
use axum::extract::{Path, State};
use axum::response::Redirect;
use axum::routing::{get, post};
use axum::{Extension, Json, Router, middleware};
use http::{HeaderMap, header};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::seats_page::{self, Org, Visit};

type Answer<T> = Result<T, Refusal>;

/// To be put behind the sign-in of the server, which leaves the [`Actor`] in the
/// request's extensions.
pub fn routes(app: &App) -> Router {
    Router::new()
        .route("/api/seats/open", get(open_seats))
        .route("/api/seats/ticket", post(redeem_ticket))
        .route("/api/seats/orgs/{id}", get(org_seats).put(set_seats))
        .layer(middleware::from_fn(refusals))
        .with_state(app.clone())
}

async fn open_seats(State(app): State<App>, user: Option<Extension<Actor>>) -> Answer<Redirect> {
    let Some(Extension(user)) = user else { return Ok(Redirect::to("/login")) };
    Ok(Redirect::to(&seats_page::open(&app, &user).await?))
}

/// Whether the page of the operator asks. Its key is too long to be guessed, so
/// nobody counts wrong ones.
fn asked_by_page(app: &App, headers: &HeaderMap) -> Result<()> {
    let key = app.config.seats_key.as_ref().ok_or_else(|| Error::not_found("Not found"))?;
    let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok());
    let given = given.and_then(|v| v.strip_prefix("Bearer ")).unwrap_or_default();
    let hash = |text: &str| Sha256::digest(text.as_bytes());
    if bool::from(hash(key.reveal()).ct_eq(&hash(given))) {
        return Ok(());
    }
    Err(Error::unauthenticated("Unauthorized"))
}

fn not_found() -> Refusal {
    Error::not_found("Not found").into()
}

#[derive(Deserialize)]
struct Ticket {
    ticket: String,
}

async fn redeem_ticket(
    State(app): State<App>,
    headers: HeaderMap,
    Json(body): Json<Ticket>,
) -> Answer<Json<Visit>> {
    asked_by_page(&app, &headers)?;
    Ok(Json(seats_page::arrive(&app, &body.ticket).await?.ok_or_else(not_found)?))
}

#[derive(Serialize)]
struct Seats {
    org: Org,
}

async fn org_seats(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Answer<Json<Seats>> {
    asked_by_page(&app, &headers)?;
    let org = seats_page::org(&app, &id).await?.ok_or_else(not_found)?;
    Ok(Json(Seats { org }))
}

#[derive(Deserialize)]
struct Number {
    /// Has to be there: to forget it is not to take the number away.
    #[serde(deserialize_with = "Option::deserialize")]
    seats: Option<i32>,
}

async fn set_seats(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<Number>,
) -> Answer<Json<Seats>> {
    asked_by_page(&app, &headers)?;
    let org = seats_page::set(&app, &id, body.seats).await?.ok_or_else(not_found)?;
    Ok(Json(Seats { org }))
}
