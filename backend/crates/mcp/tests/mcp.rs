//! `/mcp` from outside: who gets in, both generations of the protocol, and
//! writes that happen once.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code: a panic is the failed test")]

use std::time::Duration;

use acta_mcp::{Store, Upload, Uploads};
use acta_platform::db;
use acta_platform::events::UserEvent;
use acta_platform::testdb::{seed_people, with};
use acta_platform::{App, now_ms};
use acta_rules::permissions::Ability;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::response::IntoResponse;
use http::{Request, StatusCode};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

const SECRET: &str = "TestTestTestTestTestTestTestTestTestTestTes";
const VERSION: &str = "2026-07-28";

/// The switch on, the organisation open for agents, and two keys of its member.
async fn service(app: &App) -> Router {
    seed_people(app).await;
    app.db
        .script(
            "insert into platform_settings (key, value, updated_at) values ('mcpEnabled', 'true', 0);
         update organizations set agent_access = true where id = 'org-one';",
        )
        .await
        .unwrap();
    for (lookup, scopes) in
        [(READER, json!([])), (BOOKER, json!(["describe", "book"])), (STAMPER, json!(["book", "clock"]))]
    {
        db::query(
            "insert into api_keys (id, user_id, org_id, name, lookup, secret_hash, scopes, write_window_days,
                                   expires_at, created_at)
             values ('key-' || $1, 'u-member', 'org-one', 'Laptop', $1, $2, $3, 14, $4, $5)",
        )
        .bind(lookup)
        .bind(hex::encode(Sha256::digest(SECRET)))
        .bind(scopes)
        .bind(now_ms() + 60_000)
        .bind(now_ms())
        .execute(&app.db)
        .await
        .unwrap();
    }
    // Keeping files is another area's work; this one says what it was handed.
    let store: Store = |_, Upload { user, key_id, entry_id, request }| {
        Box::pin(async move {
            let file = to_bytes(request.into_body(), usize::MAX).await.unwrap();
            let admin = user.can(Ability::EntriesEditAny);
            let said = json!([user.id, user.org_id, admin, key_id, entry_id, file.len()]);
            said.to_string().into_response()
        })
    };
    acta_mcp::routes(app, Uploads { max_body: 1000, store })
}

struct Ask<'a> {
    lookup: &'a str,
    secret: &'a str,
    headers: Vec<(&'a str, &'a str)>,
    body: Value,
}

const READER: &str = "00000000000000aa";
const BOOKER: &str = "00000000000000bb";
const STAMPER: &str = "00000000000000dd";

async fn send(service: &Router, ask: Ask<'_>) -> (StatusCode, String) {
    let mut request = Request::post("/mcp")
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer atk_{}_{}", ask.lookup, ask.secret));
    for (name, value) in ask.headers {
        request = request.header(name, value);
    }
    let request = request.body(Body::from(ask.body.to_string())).unwrap();
    let response = service.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

/// A request of revision 2026-07-28 and the text of its answer.
async fn modern_text(
    service: &Router,
    lookup: &str,
    method: &str,
    mut params: Value,
) -> (StatusCode, String) {
    let name = params["name"].as_str().unwrap_or_default().to_owned();
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": VERSION,
        "io.modelcontextprotocol/clientInfo": { "name": "tester", "version": "1" },
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    let headers =
        vec![("mcp-protocol-version", VERSION), ("mcp-method", method), ("mcp-name", name.as_str())];
    let body = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
    send(service, Ask { lookup, secret: SECRET, headers, body }).await
}

async fn modern(service: &Router, lookup: &str, method: &str, params: Value) -> (StatusCode, Value) {
    let (status, text) = modern_text(service, lookup, method, params).await;
    (status, serde_json::from_str(&text).unwrap())
}

/// What a tool answers.
async fn call(service: &Router, lookup: &str, name: &str, arguments: Value) -> Value {
    let (status, answer) =
        modern(service, lookup, "tools/call", json!({ "name": name, "arguments": arguments })).await;
    assert_eq!(status, StatusCode::OK);
    answer["result"]["structuredContent"].clone()
}

fn names(answer: &Value) -> Vec<&str> {
    answer["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn a_key_gets_the_tools_of_its_rights_and_a_wrong_one_nothing() {
    with(async |app: App| {
        let service = service(&app).await;
        let (_, reader) = modern(&service, READER, "tools/list", json!({})).await;
        assert_eq!(
            names(&reader),
            [
                "get_day",
                "get_project",
                "list_activities",
                "list_changes",
                "list_customers",
                "list_entries",
                "list_projects",
                "whoami",
            ]
        );
        let (_, booker) = modern(&service, BOOKER, "tools/list", json!({})).await;
        assert!(names(&booker).contains(&"stop_timer") && !names(&booker).contains(&"create_customer"));
        // A member never manages master data; the call does not tell the tool from none.
        let (_, answer) = modern(&service, BOOKER, "tools/call", json!({ "name": "create_customer" })).await;
        assert_eq!(answer["error"], json!({ "code": -32602, "message": "Tool create_customer not found" }));

        let wrong = || Ask { lookup: READER, secret: &SECRET[1..], headers: vec![], body: json!({}) };
        let other =
            || Ask { lookup: READER, secret: "x".repeat(43).leak(), headers: vec![], body: json!({}) };
        assert_eq!(send(&service, wrong()).await.0, StatusCode::UNAUTHORIZED);
        for _ in 0..20 {
            assert_eq!(send(&service, other()).await.0, StatusCode::UNAUTHORIZED);
        }
        assert_eq!(send(&service, other()).await.0, StatusCode::TOO_MANY_REQUESTS);
        // The count is per key: the other one still works.
        assert_eq!(modern(&service, BOOKER, "server/discover", json!({})).await.0, StatusCode::OK);

        let ask = |name, value| Ask {
            lookup: BOOKER,
            secret: SECRET,
            headers: vec![(name, value)],
            body: json!({}),
        };
        assert_eq!(send(&service, ask("origin", "https://localhost")).await.0, StatusCode::FORBIDDEN);
        db::query("update platform_settings set value = 'false' where key = 'mcpEnabled'")
            .execute(&app.db)
            .await
            .unwrap();
        assert_eq!(
            send(&service, ask("accept", "*/*")).await,
            (StatusCode::NOT_FOUND, "Not Found".to_owned())
        );
    })
    .await;
}

#[tokio::test]
async fn clients_of_before_2026_shake_hands_and_get_events() {
    with(async |app: App| {
        let service = service(&app).await;
        let old = async |body: Value| {
            let headers = vec![("accept", "application/json, text/event-stream")];
            send(&service, Ask { lookup: READER, secret: SECRET, headers, body }).await
        };
        let hello = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "x", "version": "1" } } });
        let (status, text) = old(hello).await;
        assert_eq!(status, StatusCode::OK);
        let answer: Value =
            serde_json::from_str(text.strip_prefix("event: message\ndata: ").unwrap().trim_end()).unwrap();
        assert_eq!((&answer["id"], &answer["result"]["protocolVersion"]), (&json!(0), &json!("2025-06-18")));
        assert!(answer["result"]["instructions"].as_str().unwrap().contains("whoami"));

        let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert_eq!(old(note.clone()).await, (StatusCode::ACCEPTED, String::new()));
        let ping = |id: i32| json!({ "jsonrpc": "2.0", "id": id, "method": "ping" });
        let (_, text) = old(json!([ping(1), note, ping(2)])).await;
        assert_eq!(text.matches("event: message\n").count(), 2);
    })
    .await;
}

/// A program that was offline yesterday stamps the day afterwards.
#[tokio::test]
async fn stamps_arrive_later_and_follow_the_rules_of_the_clock() {
    with(async |app: App| {
        let service = service(&app).await;
        let day = app.zone.today().yesterday().unwrap();
        let mut n = 0;
        let mut stamp = async |tool: &'static str, time: &str| {
            n += 1;
            let args = json!({ "requestId": format!("s{n}"), "at": format!("{day}T{time}") });
            call(&service, STAMPER, tool, args).await
        };
        let refused = stamp("clock_in", "08:00").await;
        assert_eq!((&refused["ok"], &refused["reason"]), (&json!(false), &json!("invalid")));

        db::query(
            "insert into recording_modes (id, org_id, valid_from, mode, created_at)
             values ('mode-clock', 'org-one', $1, 'clock', 0)",
        )
        .bind(app.zone.midnight_of(day))
        .execute(&app.db)
        .await
        .unwrap();
        assert_eq!(stamp("clock_out", "08:00").await["reason"], "not_found");
        assert_eq!(stamp("clock_in", "08:00").await["ok"], true);
        assert_eq!(stamp("clock_in", "09:00").await["reason"], "invalid");
        // The timer of the morning ends with the presence.
        db::query(
            "insert into active_timers (user_id, org_id, project_id, description, state, started_at,
                                        segment_started_at, accumulated_ms, segments, version, updated_at)
             values ('u-member', 'org-one', 'p-one', 'Vormittag', 'running', $1, $1, 0, '[]', 1, $1)",
        )
        .bind(app.zone.start_of(day) + 9 * 3_600_000)
        .execute(&app.db)
        .await
        .unwrap();
        assert_eq!(stamp("clock_out", "07:59").await["reason"], "invalid");
        let out = stamp("clock_out", "12:00").await;
        assert_eq!((&out["ok"], &out["entries"][0]["durationSec"]), (&json!(true), &json!(10_800)));
        assert_eq!(stamp("clock_in", "11:00").await["reason"], "overlap");
        assert_eq!(stamp("clock_in", "13:00").await["ok"], true);

        let seen = call(&service, STAMPER, "get_day", json!({ "day": day })).await;
        let sessions = seen["clock"]["sessions"].as_array().unwrap();
        assert_eq!(sessions.len(), 2);
        assert!(sessions[0]["end"].as_str().unwrap().contains("T12:00") && sessions[1]["end"].is_null());
        assert_eq!(call(&service, STAMPER, "get_day", json!({})).await["clock"]["unresolved"], true);
        // Only a key with the right sees and stamps.
        assert!(call(&service, BOOKER, "get_day", json!({ "day": day })).await["clock"].is_null());
        let (_, answer) = modern(&service, BOOKER, "tools/call", json!({ "name": "clock_in" })).await;
        assert_eq!(answer["error"]["message"], "Tool clock_in not found");
    })
    .await;
}

#[tokio::test]
async fn a_write_happens_once_and_can_be_taken_back() {
    with(async |app: App| {
        let service = service(&app).await;
        let mut events = app.events.subscribe("u-member");
        let day = app.zone.today().yesterday().unwrap();
        let booking = json!({ "requestId": "r1", "projectId": "p-one", "start": format!("{day}T09:00"),
                              "durationSec": 3600, "description": "Vom Agenten" });
        let first = call(&service, BOOKER, "create_entry", booking.clone()).await;
        assert_eq!(
            (&first["ok"], &first["entry"]["agent"]),
            (&json!(true), &json!({ "via": "mcp/tester", "key": "Laptop" }))
        );
        // The person's open pages hear of it.
        let event = tokio::time::timeout(Duration::from_secs(5), events.next()).await.unwrap();
        assert_eq!(event, Some(UserEvent::Entries));
        assert_eq!(call(&service, BOOKER, "create_entry", booking.clone()).await, first);
        let mut again = booking;
        again["requestId"] = json!("r2");
        let refused = call(&service, BOOKER, "create_entry", again.clone()).await;
        assert_eq!((&refused["reason"], &refused["with"]), (&json!("overlap"), &first["entry"]["id"]));
        // The refusal is the answer of its id, also after the time became free.
        let undo = json!({ "requestId": "r3", "operationId": first["operationId"] });
        let undone = call(&service, BOOKER, "revert_change", undo).await;
        assert_eq!(undone["removed"], json!([first["entry"]["id"]]));
        assert_eq!(call(&service, BOOKER, "create_entry", again).await, refused);
        let left: i64 =
            db::query_scalar("select count(*) from time_entries").fetch_one(&app.db).await.unwrap();
        assert_eq!(left, 0);
    })
    .await;
}

#[tokio::test]
async fn a_file_for_an_own_entry_inside_the_window() {
    with(async |app: App| {
        let service = service(&app).await;
        let day = app.zone.today().yesterday().unwrap();
        let booking = json!({ "requestId": "r1", "projectId": "p-one", "start": format!("{day}T09:00"),
                              "durationSec": 3600, "description": "" });
        let entry = call(&service, BOOKER, "create_entry", booking).await["entry"]["id"].clone();
        let entry = entry.as_str().unwrap();
        // An admin's key is no more than a member's here, and the browser may
        // look at another organisation at the time.
        app.db
            .script(
                "update memberships set role = 'orgadmin' where user_id = 'u-member';
                 update users set org_id = null, is_superadmin = true where id = 'u-member';",
            )
            .await
            .unwrap();
        let attach = async |lookup: &str, id: &str, bytes: usize| {
            let request = Request::post(format!("/mcp/entries/{id}/documents"))
                .header("host", "localhost")
                .header("content-length", bytes)
                .header("authorization", format!("Bearer atk_{lookup}_{SECRET}"))
                .body(Body::from("x".repeat(bytes)))
                .unwrap();
            let response = service.clone().oneshot(request).await.unwrap();
            let status = response.status().as_u16();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
        };
        assert_eq!(
            attach(BOOKER, entry, 999).await,
            (200, json!(["u-member", "org-one", false, format!("key-{BOOKER}"), entry, 999]))
        );
        assert_eq!(attach(BOOKER, entry, 1001).await.0, 413);
        assert_eq!(attach("00000000000000cc", entry, 9).await.0, 401);
        let no = |status, (code, answer): (u16, Value), reason| {
            assert_eq!((code, &answer["error"]), (status, &json!(reason)));
            assert!(answer["message"].as_str().is_some_and(|message| !message.is_empty()));
        };
        no(403, attach(READER, entry, 9).await, "forbidden");
        no(404, attach(BOOKER, "e-none", 9).await, "not_found");
        for (change, status, reason) in [
            ("transferred = true", 403, "transferred"),
            ("transferred = false, started_at = started_at - 1296000000", 403, "window"),
            ("user_id = 'u-admin'", 404, "not_found"),
        ] {
            db::query(db::AssertSqlSafe(format!("update time_entries set {change}")))
                .execute(&app.db)
                .await
                .unwrap();
            no(status, attach(BOOKER, entry, 9).await, reason);
        }
    })
    .await;
}

#[tokio::test]
async fn a_listening_client_is_told_when_the_server_stops() {
    with(async |app: App| {
        let (stop, shutdown) = tokio::sync::watch::channel(false);
        let service = service(&App { shutdown, ..app }).await;
        let ending = async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            stop.send(true).unwrap();
        };
        let params = json!({ "notifications": { "toolsListChanged": true } });
        let (stream, ()) =
            tokio::join!(modern_text(&service, READER, "subscriptions/listen", params), ending);
        let events: Vec<Value> = stream
            .1
            .split_terminator("\n\n")
            .map(|event| serde_json::from_str(event.strip_prefix("event: message\ndata: ").unwrap()).unwrap())
            .collect();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0]["params"]["notifications"], json!({ "toolsListChanged": true }));
        assert_eq!((&events[1]["id"], &events[1]["result"]["resultType"]), (&json!(7), &json!("complete")));
    })
    .await;
}
