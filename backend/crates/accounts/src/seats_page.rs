//! The page of the operator where seats are managed (docu/seats.md): how an org
//! admin gets there, and what that page may ask and set. Why an organisation has
//! the number it has is known there and not here.

use std::time::Duration;

use acta_platform::db::{self, FromRow};
use acta_platform::platform_settings::get_platform_settings;
use acta_platform::{Actor, App, Error, Result, tickets};
use acta_rules::i18n::Text;
use acta_rules::permissions::Ability;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::admin::set_org_seats;
use crate::seats::{seats, seats_address};

const PURPOSE: &str = "seats";
const VALID: Duration = Duration::from_secs(5 * 60);
/// Where they come back to in the web app.
const MEMBERS: &str = "/settings/users";

#[derive(Serialize, Deserialize)]
struct Ticket {
    org_id: String,
    user_id: String,
}

#[derive(Debug, Serialize)]
pub struct Org {
    id: String,
    name: String,
    slug: String,
    /// The number of its own.
    seats: Option<i32>,
    /// The number that counts; `None` = unlimited.
    limit: Option<i32>,
    /// What every organisation has without a number of its own.
    included: Option<i32>,
    taken: i32,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Person {
    id: String,
    name: String,
    email: String,
    locale: Option<String>,
}

/// Who comes, and for which organisation.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Visit {
    org: Org,
    person: Person,
    back_url: Option<String>,
}

/// The address for the browser of an org admin, with a ticket for the page
/// there. It says nothing about the person.
pub async fn open(app: &App, user: &Actor) -> Result<String> {
    user.require(Ability::UsersManage)?;
    let org_id = user.org()?;
    let address = seats_address(app, org_id).await?.ok_or_else(|| Error::not_found(Text::NONE))?;
    if app.config.seats_key.is_none() {
        return Ok(address);
    }
    let content = Ticket { org_id: org_id.to_owned(), user_id: user.id.clone() };
    let ticket = tickets::issue(&app.db, PURPOSE, &content, VALID).await?;
    let mut address = Url::parse(&address)?;
    address.query_pairs_mut().append_pair("ticket", &ticket);
    Ok(address.into())
}

/// What a ticket stands for; it is good for one call.
pub async fn arrive(app: &App, ticket: &str) -> Result<Option<Visit>> {
    let Some(Ticket { org_id, user_id }) = tickets::redeem(&app.db, PURPOSE, ticket).await? else {
        return Ok(None);
    };
    let person: Option<Person> = db::query_as(
        "select id, trim(first_name || ' ' || last_name) as name, email, locale from users where id = $1",
    )
    .bind(user_id)
    .fetch_optional(&app.db)
    .await?;
    let (Some(org), Some(person)) = (org(app, &org_id).await?, person) else { return Ok(None) };
    let origin = &app.config.origin;
    let back_url = (!origin.is_empty()).then(|| format!("{origin}{MEMBERS}"));
    Ok(Some(Visit { org, person, back_url }))
}

/// `None`: there is no such team.
pub async fn org(app: &App, org_id: &str) -> Result<Option<Org>> {
    let found: Option<(String, String, Option<i32>)> =
        db::query_as("select name, slug, seats from organizations where id = $1 and kind = 'team'")
            .bind(org_id)
            .fetch_optional(&app.db)
            .await?;
    let Some((name, slug, own)) = found else { return Ok(None) };
    let included = Some(get_platform_settings(app).await?.org_seats).filter(|n| *n > 0);
    let now = seats(app, org_id).await?;
    let id = org_id.to_owned();
    Ok(Some(Org { id, name, slug, seats: own, limit: now.limit, included, taken: now.taken }))
}

/// Gives the organisation a number, or takes it away again (`None`). To lift the
/// limit is left to a platform admin.
pub async fn set(app: &App, org_id: &str, number: Option<i32>) -> Result<Option<Org>> {
    if org(app, org_id).await?.is_none() {
        return Ok(None);
    }
    if number == Some(0) {
        return Err(Error::invalid(Text::same("seats: 1 to 100000, or null for the number of the platform")));
    }
    set_org_seats(app, org_id, number).await.map_err(|e| e.error)?;
    tracing::info!(org_id, seats = number, "seats set by the page of the operator");
    org(app, org_id).await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acta_platform::testdb;
    use axum::body::{Body, to_bytes};
    use axum::extract::Request;
    use http::{StatusCode, header};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    /// The program as the page of the operator sees it.
    async fn call(app: &App, method: &str, path: &str, key: &str, body: Value) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, format!("Bearer {key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let answer = crate::http::routes(app).oneshot(request).await.unwrap();
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 10_000).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    #[tokio::test]
    async fn an_admin_goes_there_and_the_page_sets_the_number() {
        testdb::with(async |mut app| {
            let p = testdb::seed_people(&app).await;
            assert!(open(&app, &p.admin).await.is_err());
            let early = call(&app, "GET", "/api/seats/orgs/org-one", KEY, Value::Null).await;
            assert_eq!(early.0, StatusCode::SERVICE_UNAVAILABLE);
            let config = Arc::make_mut(&mut app.config);
            *config = with_seats(config);

            assert!(open(&app, &p.member).await.is_err());
            let address = open(&app, &p.admin).await.unwrap();
            let ticket = address.strip_prefix("https://shop.test/seats?to=erste&ticket=").unwrap();
            assert_eq!(ticket.len(), 43);

            let redeem =
                async |key| call(&app, "POST", "/api/seats/ticket", key, json!({ "ticket": ticket })).await;
            assert_eq!(redeem("another key").await.0, StatusCode::UNAUTHORIZED);
            let (status, visit) = redeem(KEY).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(
                visit,
                json!({
                    "org": { "id": "org-one", "name": "Erste GmbH", "slug": "erste", "seats": null,
                             "limit": null, "included": null, "taken": 2 },
                    "person": { "id": "u-admin", "name": "Ada Admin", "email": "admin@one.test",
                                "locale": null },
                    "backUrl": "https://app.test/settings/users",
                })
            );
            assert_eq!(redeem(KEY).await.0, StatusCode::NOT_FOUND);

            let one = "/api/seats/orgs/org-one";
            let (status, org) = call(&app, "PUT", one, KEY, json!({ "seats": 12 })).await;
            assert_eq!((status, &org["org"]["limit"]), (StatusCode::OK, &json!(12)));
            // Forgetting the number is not the same as taking it away.
            for wrong in [json!({}), json!({ "seats": 0 }), json!({ "seats": -1 })] {
                assert!(call(&app, "PUT", one, KEY, wrong).await.0.is_client_error());
            }
            let (_, org) = call(&app, "GET", one, KEY, Value::Null).await;
            assert_eq!(org["org"]["seats"], 12);
            let (_, org) = call(&app, "PUT", one, KEY, json!({ "seats": null })).await;
            assert_eq!(org["org"]["seats"], Value::Null);
            let none = call(&app, "GET", "/api/seats/orgs/org-none", KEY, Value::Null).await;
            assert_eq!(none.0, StatusCode::NOT_FOUND);
        })
        .await;
    }

    fn with_seats(config: &acta_platform::config::Config) -> acta_platform::config::Config {
        let env = |name: &str| match name {
            "DATABASE_URL" => Some(config.database_url.clone()),
            "ORIGIN" => Some("https://app.test".to_owned()),
            "SEATS_URL" => Some("https://shop.test/seats?to={slug}".to_owned()),
            "SEATS_KEY" => Some(KEY.to_owned()),
            _ => None,
        };
        let defaults = acta_platform::config::Defaults::of_this_program();
        acta_platform::config::Config::read(&env, &defaults).unwrap()
    }
}
