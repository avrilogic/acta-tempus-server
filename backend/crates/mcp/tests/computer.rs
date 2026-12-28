//! An agent asks the person's computer for a day (specs/025).
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code: a panic is the failed test")]

use acta_agents::api_keys::{ApiKeyScope, NewKey, create_key};
use acta_mcp::{Store, Uploads};
use acta_platform::session::load_actor;
use acta_platform::testdb::{seed_people, with};
use acta_platform::{Actor, App, db, now_ms};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::response::IntoResponse;
use http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn post(service: &Router, key: &str, path: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::post(path)
        .header("host", "localhost")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("authorization", format!("Bearer {key}"))
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = service.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, usize::MAX).await.unwrap();
    // The answer of a tool comes as the one event of a stream.
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let json = text.lines().find_map(|line| line.strip_prefix("data: ")).unwrap_or(&text);
    (parts.status, serde_json::from_str(json).unwrap_or_default())
}

async fn ask(service: &Router, key: &str) -> Value {
    let params = json!({ "name": "get_computer_day", "arguments": { "day": "2026-12-27" } });
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
    let (status, answer) = post(service, key, "/mcp", body).await;
    assert_eq!(status, StatusCode::OK);
    if answer["error"].is_object() {
        return answer["error"].clone();
    }
    answer["result"]["structuredContent"].clone()
}

async fn key(app: &App, me: &Actor, name: &str, org_id: &str, scopes: &[ApiKeyScope]) -> String {
    let input = NewKey {
        name: name.to_owned(),
        org_id: org_id.to_owned(),
        scopes: scopes.to_vec(),
        write_window_days: Some(14),
        expires_in_days: Some(30),
    };
    create_key(app, me, &input).await.unwrap().key
}

#[tokio::test]
async fn an_agent_reads_a_day_from_the_computer_and_nothing_stays() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        app.db
            .script(
                "insert into platform_settings (key, value, updated_at) values ('mcpEnabled', 'true', 0);
                 update organizations set agent_access = true;",
            )
            .await
            .unwrap();
        let store: Store = |_, _| Box::pin(async { StatusCode::OK.into_response() });
        let service = acta_mcp::routes(&app, Uploads { max_body: 1000, store });
        let me = load_actor(&app.db, &people.member.id).await.unwrap().unwrap();
        let other = load_actor(&app.db, &people.admin.id).await.unwrap().unwrap();
        let agent = key(&app, &me, "Claude (Laptop)", "org-one", &[ApiKeyScope::Computer]).await;
        let reader = key(&app, &me, "Leser", "org-one", &[]).await;
        let computer = key(&app, &me, "Desktop (PC)", "org-one", &[]).await;
        let foreign = key(&app, &other, "Fremd", "org-one", &[ApiKeyScope::Computer]).await;

        // Without the right there is no such tool; with it, there is no computer yet.
        assert_eq!(ask(&service, &reader).await["code"], -32602);
        let none = ask(&service, &agent).await;
        assert_eq!(none["computers"], json!([]));
        assert!(none["hint"].as_str().unwrap().contains("ActaTempus Desktop"));

        // A desktop that signed in and called just now, but gives nothing out, is named;
        // not one that was last heard of long ago, nor another program.
        for (name, ago) in
            [("ActaTempus Desktop (BUERO)", 0), ("ActaTempus Desktop (ALT)", 600_000), ("Skript", 0)]
        {
            key(&app, &me, name, "org-one", &[]).await;
            db::query("update api_keys set program = '', last_used_at = $2 where name = $1")
                .bind(name)
                .bind(now_ms() - ago)
                .execute(&app.db)
                .await
                .unwrap();
        }
        let closed = ask(&service, &agent).await["computers"].clone();
        assert_eq!(closed.as_array().unwrap().len(), 1);
        assert_eq!(
            (&closed[0]["name"], &closed[0]["blocks"]),
            (&json!("ActaTempus Desktop (BUERO)"), &json!([]))
        );
        assert!(closed[0]["hint"].as_str().unwrap().contains("Agenten dürfen meinen Tag lesen"));
        assert_eq!(ask(&service, &foreign).await["computers"], json!([]));
        db::query("update api_keys set revoked_at = 1 where program = ''").execute(&app.db).await.unwrap();

        let waiting = async {
            let (status, question) = post(&service, &computer, "/mcp/computer/wait", json!({})).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(question["day"], "2026-12-27");
            assert_eq!(question["by"], "Claude (Laptop)");
            let answer = json!({ "id": question["id"], "blocks": [{
                "start": "2026-12-27T08:00:00+01:00", "end": "2026-12-27T09:30:00+01:00", "minutes": 85,
                "topic": "acta-tempus", "windows": [{ "program": "VS Code", "title": "a\nb", "minutes": 43 }],
            }]});
            // Somebody else's key does not answer for this computer.
            let (status, _) = post(&service, &foreign, "/mcp/computer/answer", answer.clone()).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
            assert_eq!(
                post(&service, &computer, "/mcp/computer/answer", answer.clone()).await.0,
                StatusCode::NO_CONTENT
            );
            answer
        };
        let asking = async {
            // The computer has to be there first.
            let there = "select count(*) from computers";
            while db::query_scalar::<i64>(there).fetch_one(&app.db).await.unwrap() == 0 {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            // It is this person's only.
            assert_eq!(ask(&service, &foreign).await["computers"], json!([]));
            ask(&service, &agent).await
        };
        let (late, day) = tokio::join!(waiting, asking);
        let block = &day["computers"][0]["blocks"][0];
        assert_eq!(day["computers"][0]["name"], "Desktop (PC)");
        assert_eq!((&block["activeSec"], &block["projectId"]), (&json!(5100), &Value::Null));
        assert_eq!(block["windows"][0], json!({ "program": "VS Code", "title": "a b", "activeSec": 2580 }));

        // A computer that hangs up is gone at once.
        let there = "select count(*) from computers";
        let waiting = post(&service, &computer, "/mcp/computer/wait", json!({}));
        let hung_up = tokio::time::timeout(std::time::Duration::from_millis(500), waiting).await;
        assert!(hung_up.is_err());
        let gone = async {
            while db::query_scalar::<i64>(there).fetch_one(&app.db).await.unwrap() != 0 {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), gone).await.unwrap();
        assert_eq!(ask(&service, &agent).await["computers"], json!([]));

        // Nothing of it stays, and what comes twice is too late.
        let left: i64 =
            db::query_scalar("select count(*) from computer_questions").fetch_one(&app.db).await.unwrap();
        assert_eq!(left, 0);
        assert_eq!(post(&service, &computer, "/mcp/computer/answer", late).await.0, StatusCode::NOT_FOUND);
        assert_eq!(
            post(&service, "atk_wrong", "/mcp/computer/wait", json!({})).await.0,
            StatusCode::UNAUTHORIZED
        );
    })
    .await;
}
