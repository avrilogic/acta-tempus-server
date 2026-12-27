//! What this area answers beside the calls of the contract: the way back from a
//! provider (specs/020), the one to the page where seats are managed, and what
//! that page asks (docu/seats.md).

use acta_platform::answer::{Refusal, refusals};
use acta_platform::session::Session;
use acta_platform::{Actor, App, Error, Kind, Result, cookies};
use acta_rules::i18n::Text;
use axum::extract::{Path, RawQuery, State};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router, middleware};
use http::{HeaderMap, HeaderValue, header};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::arrivals::{self, ARRIVAL_COOKIE, ARRIVAL_TIME, TRIP_COOKIE};
use crate::providers::CALLBACK;
use crate::seats_page::{self, Org, Visit};

type Answer<T> = Result<T, Refusal>;

/// To be put behind the sign-in of the server, which leaves the [`Actor`] in the
/// request's extensions.
pub fn routes(app: &App) -> Router {
    Router::new()
        .route(CALLBACK, get(callback))
        .route(&format!("{CALLBACK}/{{org}}"), get(callback))
        .route("/api/seats/open", get(open_seats))
        .route("/api/seats/ticket", post(redeem_ticket))
        .route("/api/seats/orgs/{id}", get(org_seats).put(set_seats))
        .layer(middleware::from_fn(refusals))
        .with_state(app.clone())
}

/// Somebody comes back from a provider. What is in the address counts for the
/// browser that has the cookie, and once. `org`: whose provider it is.
async fn callback(
    State(app): State<App>,
    org: Option<Path<String>>,
    user: Option<Extension<Actor>>,
    session: Option<Extension<Session>>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Answer<Response> {
    let who = user.as_ref().zip(session.as_ref()).map(|(user, session)| (&user.0, &session.0));
    let token = cookies::get(&headers, TRIP_COOKIE).unwrap_or_default();
    let at = org.as_ref().map(|org| org.0.as_str());
    let landing = arrivals::arrive(&app, who, token, at, query.as_deref().unwrap_or_default()).await?;
    let mut response = Redirect::to(&landing.path).into_response();
    let config = &app.config;
    let kept = landing.session.and_then(|s| cookies::keep_session(config, &s.token, s.expires_at));
    let seconds = ARRIVAL_TIME.as_secs().cast_signed();
    let arrival = landing.arrival.and_then(|token| cookies::set(config, ARRIVAL_COOKIE, &token, seconds));
    let over = cookies::set(config, TRIP_COOKIE, "", 0);
    for cookie in [over, kept, arrival].into_iter().flatten() {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    // The address still has the code of the provider in it.
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    Ok(response)
}

async fn open_seats(State(app): State<App>, user: Option<Extension<Actor>>) -> Answer<Redirect> {
    let Some(Extension(user)) = user else { return Ok(Redirect::to("/login")) };
    Ok(Redirect::to(&seats_page::open(&app, &user).await?))
}

/// Whether the page of the operator asks. Its key is too long to be guessed, so
/// nobody counts wrong ones.
fn asked_by_page(app: &App, headers: &HeaderMap) -> Result<()> {
    // Not a 404: to the page that means that the organisation is gone.
    let missing = || Error::new(Kind::Unavailable, Text::same("SEATS_KEY is not set"));
    let key = app.config.seats_key.as_ref().ok_or_else(missing)?;
    let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok());
    let given = given.and_then(|v| v.strip_prefix("Bearer ")).unwrap_or_default();
    let hash = |text: &str| Sha256::digest(text.as_bytes());
    if bool::from(hash(key.reveal()).ct_eq(&hash(given))) {
        return Ok(());
    }
    Err(Error::unauthenticated(Text::same("Unauthorized")))
}

fn not_found() -> Refusal {
    Error::not_found(Text::same("Not found")).into()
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
