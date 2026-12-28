//! A program connects without a copied key (specs/024): from the first refusal of
//! `/mcp` to the key it got, and back.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code: a panic is the failed test")]

use acta_agents::api_keys::{ApiKeyScope, ApiKeyState, UNUSED_DAYS, list_keys};
use acta_agents::programs::{Ask, DESKTOP, Yes, allow, look_at};
use acta_mcp::{Store, Uploads};
use acta_platform::testdb::{People, seed_people, with};
use acta_platform::{App, Error, now_ms};
use acta_rules::agent::program::Place;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::response::IntoResponse;
use http::{HeaderMap, Request, StatusCode};
use serde_json::{Value, json};
use url::Url;

use tower::ServiceExt;

const ISSUER: &str = "http://localhost";
const CLAUDE: &str = "https://claude.ai/api/mcp/auth_callback";
/// The pair of RFC 7636, appendix B.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

async fn service(app: &App) -> (Router, People) {
    let people = seed_people(app).await;
    app.db
        .script(
            "insert into platform_settings (key, value, updated_at) values ('mcpEnabled', 'true', 0);
             update organizations set agent_access = true where id = 'org-one';",
        )
        .await
        .unwrap();
    let store: Store = |_, _| Box::pin(async { StatusCode::OK.into_response() });
    (acta_mcp::routes(app, Uploads { max_body: 1000, store }), people)
}

async fn send(service: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, Value) {
    let response = service.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, usize::MAX).await.unwrap();
    (parts.status, parts.headers, serde_json::from_slice(&bytes).unwrap_or_default())
}

async fn read(service: &Router, path: &str) -> (StatusCode, Value) {
    let request = Request::get(path).header("host", "localhost").body(Body::empty()).unwrap();
    let (status, _, body) = send(service, request).await;
    (status, body)
}

async fn form(service: &Router, path: &str, fields: &[(&str, &str)]) -> (StatusCode, HeaderMap, Value) {
    let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
    let request = Request::post(path)
        .header("host", "localhost")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(body))
        .unwrap();
    send(service, request).await
}

async fn introduce(service: &Router, body: Value) -> (StatusCode, Value) {
    let request = Request::post("/oauth/register")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let (status, _, body) = send(service, request).await;
    (status, body)
}

/// Whether `/mcp` lets this key in; the challenge when it does not.
async fn challenge(service: &Router, key: Option<&str>) -> Option<String> {
    let mut request =
        Request::post("/mcp").header("host", "localhost").header("content-type", "application/json");
    if let Some(key) = key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    let (status, headers, _) = send(service, request.body(Body::from(body.to_string())).unwrap()).await;
    (status == StatusCode::UNAUTHORIZED).then(|| headers["www-authenticate"].to_str().unwrap().to_owned())
}

fn ask(client_id: &str, redirect_uri: &str) -> Ask {
    Ask {
        client_id: client_id.to_owned(),
        redirect_uri: redirect_uri.to_owned(),
        response_type: "code".to_owned(),
        code_challenge: CHALLENGE.to_owned(),
        code_challenge_method: "S256".to_owned(),
        state: "a b&c".to_owned(),
        ..Ask::default()
    }
}

fn yes<'a>(org_id: &'a str, scopes: &'a [ApiKeyScope]) -> Yes<'a> {
    Yes { name: "Laptop", org_id, scopes }
}

fn parameter(url: &str, name: &str) -> Option<String> {
    Url::parse(url).unwrap().query_pairs().find(|(n, _)| n == name).map(|(_, v)| v.into_owned())
}

fn refusal(e: &Error) -> u16 {
    match e {
        Error::Refusal { kind, .. } => kind.status(),
        Error::Fault(e) => panic!("{e}"),
    }
}

#[tokio::test]
async fn from_the_first_refusal_to_the_key_and_back() {
    with(async |app: App| {
        let (service, people) = service(&app).await;

        // `/mcp` says where to look, that says who hands out keys, and that how.
        let hint = challenge(&service, None).await.unwrap();
        assert!(
            hint.contains(r#"resource_metadata="http://localhost/.well-known/oauth-protected-resource/mcp""#)
        );
        assert!(!hint.contains("invalid_token"));
        let (_, resource) = read(&service, "/.well-known/oauth-protected-resource/mcp").await;
        assert_eq!(resource["resource"], "http://localhost/mcp");
        assert_eq!(resource["authorization_servers"], json!([ISSUER]));
        let (_, server) = read(&service, "/.well-known/oauth-authorization-server").await;
        assert_eq!(server["issuer"], ISSUER);
        assert_eq!(server["authorization_endpoint"], "http://localhost/allow");
        assert_eq!(read(&service, "/.well-known/openid-configuration").await.0, StatusCode::NOT_FOUND);

        let (status, client) =
            introduce(&service, json!({ "client_name": "Claude", "redirect_uris": [CLAUDE] })).await;
        assert_eq!(status, StatusCode::CREATED);
        let client = client["client_id"].as_str().unwrap();

        let mut ask = ask(client, CLAUDE);
        ask.resource = "http://localhost/mcp".to_owned();
        let program = look_at(&app.config, &ask, ISSUER).unwrap();
        assert_eq!((program.name.as_str(), &program.place), ("Claude", &Place::Web("claude.ai".to_owned())));
        assert_eq!(program.scopes, ApiKeyScope::ALL);
        assert_eq!(program.suggested, [ApiKeyScope::Read, ApiKeyScope::Describe, ApiKeyScope::Book]);
        assert_eq!(parameter(&program.refuse_url, "error").unwrap(), "access_denied");
        assert_eq!(parameter(&program.refuse_url, "code"), None);

        let back =
            allow(&app, &people.member, &ask, yes("org-one", &[ApiKeyScope::Book]), ISSUER).await.unwrap();
        assert!(back.starts_with(CLAUDE));
        assert_eq!(parameter(&back, "state").unwrap(), "a b&c");
        assert_eq!(parameter(&back, "iss").unwrap(), ISSUER);
        assert!(list_keys(&app, &people.member).await.unwrap().is_empty(), "a key only once it is fetched");

        let code = parameter(&back, "code").unwrap();
        let fetch = [
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("client_id", client),
            ("redirect_uri", CLAUDE),
            ("code_verifier", VERIFIER),
        ];
        let (status, headers, granted) = form(&service, "/oauth/token", &fetch).await;
        assert_eq!((status, headers["cache-control"].to_str().unwrap()), (StatusCode::OK, "no-store"));
        assert_eq!((&granted["token_type"], &granted["scope"]), (&json!("Bearer"), &json!("read book")));
        let key = granted["access_token"].as_str().unwrap();
        assert_eq!(challenge(&service, Some(key)).await, None);

        // The organisation's window, and an end that moves on while the key is used.
        let days = |ms: i64| (ms - now_ms()).div_euclid(24 * 60 * 60 * 1000) + 1;
        app.db
            .script("update api_keys set last_used_at = null, expires_at = expires_at - 864000000")
            .await
            .unwrap();
        challenge(&service, Some(key)).await;
        let mine = list_keys(&app, &people.member).await.unwrap();
        assert_eq!(mine.len(), 1);
        assert_eq!((mine[0].name.as_str(), mine[0].program.as_deref()), ("Laptop", Some("claude.ai")));
        assert_eq!((mine[0].write_window_days, mine[0].expires_at.map(days)), (Some(14), Some(UNUSED_DAYS)));

        // A code works once.
        let (status, _, again) = form(&service, "/oauth/token", &fetch).await;
        assert_eq!((status, &again["error"]), (StatusCode::BAD_REQUEST, &json!("invalid_grant")));

        assert_eq!(form(&service, "/oauth/revoke", &[("token", key)]).await.0, StatusCode::OK);
        assert_eq!(form(&service, "/oauth/revoke", &[("token", "nothing")]).await.0, StatusCode::OK);
        assert_eq!(list_keys(&app, &people.member).await.unwrap()[0].state, ApiKeyState::Revoked);
        assert!(challenge(&service, Some(key)).await.unwrap().contains(r#"error="invalid_token""#));
    })
    .await;
}

#[tokio::test]
async fn nobody_else_gets_the_key_and_nobody_is_led_astray() {
    with(async |app: App| {
        let (service, people) = service(&app).await;
        let member = &people.member;
        let desktop = Ask {
            scope: "read book clock".to_owned(),
            device: "BUERO-PC\n".to_owned(),
            ..ask(DESKTOP, "http://127.0.0.1:51234/callback")
        };
        let program = look_at(&app.config, &desktop, ISSUER).unwrap();
        assert_eq!((program.name.as_str(), &program.place), ("ActaTempus Desktop (BUERO-PC)", &Place::Here));
        assert_eq!(program.suggested, [ApiKeyScope::Read, ApiKeyScope::Book, ApiKeyScope::Clock]);

        // Each wrong part alone costs the code.
        for (client_id, redirect_uri, verifier) in [
            ("prg_other", desktop.redirect_uri.as_str(), VERIFIER),
            (DESKTOP, "http://127.0.0.1:1/callback", VERIFIER),
            (DESKTOP, desktop.redirect_uri.as_str(), CHALLENGE),
        ] {
            let back =
                allow(&app, member, &desktop, yes("org-one", &[ApiKeyScope::Read]), ISSUER).await.unwrap();
            let code = parameter(&back, "code").unwrap();
            let fields = [
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("client_id", client_id),
                ("redirect_uri", redirect_uri),
                ("code_verifier", verifier),
            ];
            let (status, _, body) = form(&service, "/oauth/token", &fields).await;
            assert_eq!((status, &body["error"]), (StatusCode::BAD_REQUEST, &json!("invalid_grant")));
        }
        assert!(list_keys(&app, member).await.unwrap().is_empty());

        // What was not asked for, and where agents have no business.
        for (org, scope, status) in
            [("org-one", ApiKeyScope::Masterdata, 400), ("org-two", ApiKeyScope::Read, 404)]
        {
            let e = allow(&app, member, &desktop, yes(org, &[scope]), ISSUER).await.unwrap_err();
            assert_eq!(refusal(&e), status, "{org}");
        }

        let (_, client) = introduce(&service, json!({ "redirect_uris": [CLAUDE] })).await;
        let good = ask(client["client_id"].as_str().unwrap(), CLAUDE);
        assert_eq!(look_at(&app.config, &good, ISSUER).unwrap().name, "Agent");
        for wrong in [
            Ask { redirect_uri: "https://evil.test/".to_owned(), ..good.clone() },
            Ask { client_id: "prg_e30".to_owned(), ..good.clone() },
            Ask { code_challenge_method: "plain".to_owned(), ..good.clone() },
            Ask { code_challenge: String::new(), ..good.clone() },
            Ask { response_type: "token".to_owned(), ..good.clone() },
            Ask { resource: "https://evil.test/mcp".to_owned(), ..good.clone() },
        ] {
            assert_eq!(refusal(&look_at(&app.config, &wrong, ISSUER).unwrap_err()), 400);
        }
        for uris in [json!([]), json!(["javascript:alert(1)"]), json!([CLAUDE, "http://evil.test/"])] {
            let (status, body) = introduce(&service, json!({ "redirect_uris": uris })).await;
            assert_eq!((status, &body["error"]), (StatusCode::BAD_REQUEST, &json!("invalid_redirect_uri")));
        }

        app.db.script("update platform_settings set value = 'false'").await.unwrap();
        assert_eq!(read(&service, "/.well-known/oauth-authorization-server").await.0, StatusCode::NOT_FOUND);
    })
    .await;
}
