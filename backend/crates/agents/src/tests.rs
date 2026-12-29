//! With PostgreSQL, and a postgate on a local port that keeps what it is told.

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use acta_platform::config::{Config, Postgate};
use acta_platform::db;
use acta_platform::storage::report_screenshot_key;
use acta_platform::testdb::{People, seed_people, with};
use acta_platform::{App, Error, now_ms};
use acta_rules::agent::AgentReason;
use acta_rules::agent::postgate::{UpdateKind, frame};
use acta_rules::agent::report::{ImageType, PERSON_REPORTS_PER_DAY, PersonReportInput, ReportInput};
use acta_rules::i18n::AppLocale;
use axum::Router;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use bytes::Bytes;
use futures::StreamExt;
use futures::stream;
use serde_json::{Value, json};

use crate::agent_reports::*;
use crate::agent_reports_postgate::{apply_update, flush_due, kick_forward, start, tick};
use crate::api_keys::*;
use crate::rule;

/// Made by `generateKey` of the old backend, with the hash it stores.
const OLD_LOOKUP: &str = "0123456789abcdef";
const OLD_SECRET: &str = "Q2xhdWRlLXRlc3Qta2V5LW5vdC1hLXNlY3JldC1fLTA";
const OLD_HASH: &str = "e1670016474f146167f9715a20e5fae5fc0cf176ceee89da6699522daa4075f0";

async fn run(app: &App, sql: &'static str) {
    app.db.script(sql).await.unwrap();
}

async fn count(app: &App, sql: &'static str) -> i64 {
    db::query_scalar(sql).fetch_one(&app.db).await.unwrap()
}

/// The member's key as the old backend writes it, and the superadmin.
async fn seed(app: &App) -> (People, KeyRow) {
    let people = seed_people(app).await;
    run(app, "update users set is_superadmin = true where id = 'u-other'").await;
    db::query(
        "insert into api_keys (id, user_id, org_id, name, lookup, secret_hash, scopes, write_window_days,
                               expires_at, created_at)
         values ('key-old', 'u-member', 'org-one', 'Laptop', $1, $2, '[\"read\",\"book\"]', 30, $3, $4)",
    )
    .bind(OLD_LOOKUP)
    .bind(OLD_HASH)
    .bind(now_ms() + 60_000)
    .bind(now_ms())
    .execute(&app.db)
    .await
    .unwrap();
    let key = old_key(app, OLD_SECRET).await.unwrap();
    (people, key)
}

async fn old_key(app: &App, secret: &str) -> Option<KeyRow> {
    let parts = parse_key(Some(&format!("Bearer atk_{OLD_LOOKUP}_{secret}"))).unwrap();
    verify_key(app, &parts).await.unwrap()
}

fn status_of(e: &Error) -> u16 {
    match e {
        Error::Refusal { kind, .. } => kind.status(),
        Error::Fault(e) => panic!("{e}"),
    }
}

#[tokio::test]
async fn a_key_of_the_old_backend_until_it_is_not_good_any_more() {
    with(async |app: App| {
        let (people, key) = seed(&app).await;
        assert_eq!((key.id.as_str(), key.user_id.as_str()), ("key-old", "u-member"));
        assert_eq!(normalize_scopes(&key.scopes), [ApiKeyScope::Read, ApiKeyScope::Book]);
        assert!(old_key(&app, &OLD_SECRET.replace('Q', "R")).await.is_none());

        touch_last_used(&app, &key).await.unwrap();
        let used = old_key(&app, OLD_SECRET).await.unwrap();
        assert!(used.last_used_at.is_some());
        // Within the minute nothing is written, also for a row read before.
        run(&app, "update api_keys set last_used_at = last_used_at - 1000").await;
        touch_last_used(&app, &key).await.unwrap();
        assert_eq!(
            old_key(&app, OLD_SECRET).await.unwrap().last_used_at.unwrap(),
            used.last_used_at.unwrap() - 1000
        );

        run(&app, "update users set disabled_at = 1 where id = 'u-member'").await;
        assert!(old_key(&app, OLD_SECRET).await.is_none());
        run(&app, "update users set disabled_at = null").await;
        run(&app, "update api_keys set expires_at = 1").await;
        assert!(old_key(&app, OLD_SECRET).await.is_none());
        assert_eq!(list_keys(&app, &people.member).await.unwrap()[0].state, ApiKeyState::Expired);
        run(&app, "update api_keys set expires_at = 9999999999999").await;
        assert!(old_key(&app, OLD_SECRET).await.is_some());
        let foreign = revoke_key(&app, &people.admin, "key-old").await.unwrap_err();
        assert_eq!(status_of(&foreign), 404);
        revoke_key(&app, &people.member, "key-old").await.unwrap();
        assert!(old_key(&app, OLD_SECRET).await.is_none());
    })
    .await;
}

fn new_key(name: &str) -> NewKey {
    NewKey {
        name: name.into(),
        org_id: "org-one".into(),
        scopes: vec![ApiKeyScope::Describe],
        write_window_days: Some(7),
        expires_in_days: Some(30),
    }
}

#[tokio::test]
async fn a_key_without_an_end_works_until_it_is_revoked() {
    with(async |app: App| {
        let (people, _) = seed(&app).await;
        run(&app, "update organizations set agent_access = true").await;
        let nothing = NewKey { expires_in_days: Some(0), ..new_key("nothing") };
        let refused = create_key(&app, &people.member, &nothing).await.unwrap_err();
        assert_eq!(status_of(&refused), 400);

        let endless = NewKey { expires_in_days: None, ..new_key("endless") };
        let made = create_key(&app, &people.member, &endless).await.unwrap();
        // In case somebody else made it.
        let told: Vec<(String, serde_json::Value)> =
            acta_platform::db::query_as("select type, data from notifications where user_id = $1")
                .bind(&people.member.id)
                .fetch_all(&app.db)
                .await
                .unwrap();
        let data = serde_json::json!({ "name": endless.name, "org": "Erste GmbH" });
        assert_eq!(told, [("account.key".to_owned(), data)]);
        let ending = create_key(&app, &people.member, &new_key("ending")).await.unwrap();
        let find = async |id: &str| {
            let keys = list_keys(&app, &people.member).await.unwrap();
            keys.into_iter().find(|k| k.id == id).unwrap()
        };
        let row = async |key: &str| {
            let parts = parse_key(Some(&format!("Bearer {key}"))).unwrap();
            verify_key(&app, &parts).await.unwrap()
        };
        assert!(find(&ending.id).await.expires_at.is_some());
        let listed = find(&made.id).await;
        assert_eq!((listed.expires_at, listed.state), (None, ApiKeyState::Active));

        // Using it changes nothing about that; one whose end is past is refused.
        touch_last_used(&app, &row(&made.key).await.unwrap()).await.unwrap();
        assert_eq!(row(&made.key).await.unwrap().ends_at(), None);
        run(&app, "update api_keys set expires_at = 1 where name = 'ending'").await;
        assert!(row(&ending.key).await.is_none());

        revoke_key(&app, &people.member, &made.id).await.unwrap();
        assert!(row(&made.key).await.is_none());
    })
    .await;
}

#[tokio::test]
async fn at_most_twenty_active_keys_and_the_limits_of_the_organisation() {
    with(async |app: App| {
        let (people, _) = seed(&app).await;
        run(
            &app,
            "update organizations set agent_access = true;
             insert into api_keys (id, user_id, org_id, name, lookup, secret_hash, scopes, write_window_days,
                                   expires_at, created_at)
             with recursive g (n) as (select 1 union all select n + 1 from g where n < 18)
             select 'key-' || n, 'u-member', 'org-one', 'k', 'l' || n, '-', '[\"read\"]', 7, 9999999999999, n from g",
        )
        .await;
        let (a, b) = (new_key("a"), new_key("b"));
        let made = tokio::join!(create_key(&app, &people.member, &a), create_key(&app, &people.member, &b));
        let (Ok(created), Err(refused)) = (match made {
            (Err(e), Ok(k)) => (Ok(k), Err(e)),
            other => other,
        }) else {
            panic!("one of two is the twentieth");
        };
        assert_eq!(status_of(&refused), 409);

        // What is shown once opens the door; no Debug prints it.
        assert!(!format!("{created:?}").contains(&created.key));
        let parts = parse_key(Some(&format!("Bearer {}", created.key))).unwrap();
        assert_eq!(verify_key(&app, &parts).await.unwrap().unwrap().id, created.id);

        // A revoked one makes room.
        revoke_key(&app, &people.member, "key-1").await.unwrap();
        create_key(&app, &people.member, &new_key("c")).await.unwrap();

        let update = async |patch| update_key(&app, &people.member, &created.id, &patch).await;
        let scopes = Some(vec![ApiKeyScope::Masterdata]);
        let refused = update(KeyPatch { scopes, ..Default::default() }).await.unwrap_err();
        assert_eq!(status_of(&refused), 403);
        let refused = update(KeyPatch { write_window_days: Some(None), ..Default::default() }).await;
        assert_eq!(status_of(&refused.unwrap_err()), 400);
        update(KeyPatch {
            name: Some(" Neu ".into()),
            scopes: Some(vec![ApiKeyScope::Book]),
            write_window_days: Some(Some(3)),
        })
        .await
        .unwrap();
        let keys = list_keys(&app, &people.member).await.unwrap();
        let key = keys.iter().find(|k| k.id == created.id).unwrap();
        assert_eq!((key.name.as_str(), key.write_window_days), ("Neu", Some(3)));
        assert_eq!(key.scopes, [ApiKeyScope::Read, ApiKeyScope::Book]);

        run(&app, "update organizations set agent_access = false").await;
        let refused = create_key(&app, &people.member, &new_key("d")).await.unwrap_err();
        assert_eq!(status_of(&refused), 403);
        let keys = list_keys(&app, &people.member).await.unwrap();
        let inactive = ApiKeyState::Inactive(InactiveReason::AgentAccess);
        assert_eq!(keys.iter().find(|k| k.id == created.id).unwrap().state, inactive);
    })
    .await;
}

fn sender(key: &KeyRow) -> Sender<'_> {
    Sender {
        key,
        first_name: "Mia",
        last_name: "Member",
        org_name: "Erste GmbH",
        locale: AppLocale::De,
        via: "mcp/test",
    }
}

fn bug<'a>(title: &'a str, text: &'a str) -> ReportInput<'a> {
    ReportInput { kind: "bug", title, text, tool: Some("get_day"), arguments: None, result: None }
}

fn limited(app: &App, reports_per_day: i64) -> App {
    let config = Config { mcp_reports_per_day: reports_per_day, ..(*app.config).clone() };
    App { config: Arc::new(config), ..app.clone() }
}

#[tokio::test]
async fn a_repeat_counts_on_the_report_and_every_send_on_the_budget() {
    with(async |app: App| {
        let (people, key) = seed(&app).await;
        let app = limited(&app, 3);
        let first =
            send_report(&app, sender(&key), "r-1", &bug("Falsche Summe", "Es fehlt eine Stunde.")).await;
        let first = first.unwrap();
        assert!(!first.repeated && first.count == 1);
        // The same request again is the same answer, whatever it says now.
        let again = send_report(&app, sender(&key), "r-1", &bug("Anders", "Anders.")).await.unwrap();
        assert_eq!(again, first);

        assert!(
            set_report_status(&app, "u-other", &first.id, ReportStatus::Done, Some(" erledigt "))
                .await
                .unwrap()
        );
        let second =
            send_report(&app, sender(&key), "r-2", &bug("falsche  summe", "Schon wieder.")).await.unwrap();
        assert_eq!((second.id.as_str(), second.repeated, second.count), (first.id.as_str(), true, 2));
        let detail = get_report(&app, &first.id).await.unwrap().unwrap();
        assert_eq!((detail.report.status.as_str(), detail.report.closed_at), ("open", None));
        assert_eq!(detail.report.text, "Es fehlt eine Stunde.");
        let sends: Vec<_> = detail.sends.iter().map(|s| (s.reopened, s.text.as_deref())).collect();
        assert_eq!(sends, [(false, None), (true, Some("Schon wieder."))]);
        assert_eq!(detail.forward, ForwardState::None);
        let told = "select count(*) from notifications where user_id = 'u-other'
                    and type in ('agentReport.received', 'agentReport.reopened')";
        assert_eq!(count(&app, told).await, 2);

        send_report(&app, sender(&key), "r-3", &bug("Etwas anderes", "Text.")).await.unwrap();
        let over = send_report(&app, sender(&key), "r-4", &bug("Noch etwas", "Text.")).await.unwrap_err();
        assert_eq!(rule(&over).unwrap().reason, AgentReason::Limit);
        assert_eq!(rule(&over).unwrap().detail["limit"], 3);
        assert_eq!(send_report(&app, sender(&key), "r-1", &bug("x", "x")).await.unwrap(), first);

        let list = list_reports(&app, ReportFilter::default()).await.unwrap();
        assert_eq!((list.reports.len(), list.counts.open, list.forward_configured), (2, 2, false));
        // The developers' note is not for the sender.
        assert_eq!(detail.report.note.as_deref(), Some("erledigt"));
        assert!(list_mine(&app, &people.member).await.unwrap().iter().all(|m| m.report.note.is_none()));
        assert_eq!(open_report_count(&app).await.unwrap(), 2);
    })
    .await;
}

// ── postgate ────────────────────────────────────────────────────────────────

const POSTGATE_KEY: &str = "pgk_only-for-this-test";

#[derive(Default)]
struct Fake {
    calls: Vec<(String, Value)>,
    /// Answers the next unary call with this instead.
    refuse: Option<(u16, &'static str)>,
    updates: Vec<Value>,
}

type Shared = Arc<Mutex<Fake>>;

async fn answer(
    State(fake): State<Shared>,
    Path(method): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let mut fake = fake.lock().unwrap();
    let auth = headers["authorization"].to_str().unwrap().to_owned();
    assert_eq!(auth, format!("Bearer {POSTGATE_KEY}"));
    if method == "WatchUpdates" {
        let request: Value = serde_json::from_slice(&body[5..]).unwrap();
        fake.calls.push((method, request));
        let round = fake.calls.iter().filter(|(m, _)| m == "WatchUpdates").count();
        let message = |u: &Value| frame(&json!({ "update": u }).to_string(), 0);
        let mut bytes = frame(r#"{"heartbeat":{}}"#, 0);
        if round == 1 {
            // One whole update, half of the next, then the line is cut.
            bytes.extend(message(&fake.updates[0]));
            let half = message(&fake.updates[1]);
            let (a, b) = bytes.split_at(20);
            let chunks = [a.to_vec(), b.to_vec(), half[..half.len() / 2].to_vec()];
            let cut = stream::iter(chunks.map(Ok))
                .then(async |chunk| {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    chunk
                })
                .chain(stream::iter([Err(std::io::Error::other("cut"))]));
            return Body::from_stream(cut).into_response();
        }
        // Everything once more, then silence.
        fake.updates.iter().for_each(|u| bytes.extend(message(u)));
        let open = stream::iter([Ok::<_, Infallible>(bytes)]).chain(stream::pending());
        return Body::from_stream(open).into_response();
    }
    fake.calls.push((method.clone(), serde_json::from_slice(&body).unwrap()));
    if method != "PullUpdates"
        && let Some((status, code)) = fake.refuse.take()
    {
        // As a proxy that repeats what it was sent.
        let error = json!({ "code": code, "message": format!("refused {auth}") });
        return (StatusCode::from_u16(status).unwrap(), error.to_string()).into_response();
    }
    match method.as_str() {
        "SubmitReport" => json!({ "ticketId": "t-1", "number": 7 }).to_string(),
        // Ignores the cursor: what was applied arrives again.
        "PullUpdates" => json!({ "updates": fake.updates, "cursor": "0" }).to_string(),
        _ => "{}".to_owned(),
    }
    .into_response()
}

async fn with_postgate(app: &App) -> (App, Shared) {
    let fake = Shared::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new()
        .route("/postgate.v1.ReportService/{method}", post(answer))
        .layer(axum::extract::DefaultBodyLimit::disable())
        .with_state(fake.clone());
    tokio::spawn(async move { axum::serve(listener, router).await });
    let postgate = Some(Postgate { url, key: POSTGATE_KEY.into() });
    let config = Config { postgate, ..(*app.config).clone() };
    (App { config: Arc::new(config), ..app.clone() }, fake)
}

fn calls(fake: &Shared, method: &str) -> Vec<Value> {
    fake.lock().unwrap().calls.iter().filter(|(m, _)| m == method).map(|(_, body)| body.clone()).collect()
}

async fn eventually(what: &str, mut done: impl AsyncFnMut() -> bool) {
    for _ in 0..200 {
        if done().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never: {what}");
}

#[tokio::test]
async fn a_report_and_its_repeat_reach_postgate_in_order() {
    with(async |app: App| {
        let (_, key) = seed(&app).await;
        let (app, fake) = with_postgate(&app).await;
        fake.lock().unwrap().refuse = Some((503, "unavailable"));
        let sent =
            send_report(&app, sender(&key), "r-1", &bug("Titel", "Text mit `Zeichen`.")).await.unwrap();
        let jobs = async || get_report(&app, &sent.id).await.unwrap().unwrap().jobs;
        eventually("the first try fails", async || jobs().await.iter().any(|j| j.attempts == 1)).await;
        let failed = jobs().await;
        let error = failed[0].last_error.clone().unwrap();
        assert!(error.starts_with("postgate SubmitReport: unavailable"), "{error}");
        assert!(!error.contains(POSTGATE_KEY), "{error}");
        assert!(failed[0].next_at > now_ms() + 50_000);
        assert_eq!(get_report(&app, &sent.id).await.unwrap().unwrap().forward, ForwardState::Failed);

        // The repeat waits for the report itself.
        send_report(&app, sender(&key), "r-2", &bug("Titel", "Noch einmal.")).await.unwrap();
        flush_due(&app).await.unwrap();
        assert_eq!(calls(&fake, "AppendToReport").len(), 0);
        run(&app, "update agent_report_jobs set next_at = 0").await;
        // Also with two at once, each job runs once.
        let (a, b) = tokio::join!(flush_due(&app), flush_due(&app));
        a.and(b).unwrap();
        eventually("no job is left", async || jobs().await.is_empty()).await;

        let submitted = calls(&fake, "SubmitReport");
        assert_eq!(submitted.len(), 2);
        assert_eq!(submitted[0], submitted[1], "a retry sends the same request");
        assert_eq!(submitted[0]["externalId"], json!(sent.id));
        let appended = calls(&fake, "AppendToReport");
        assert_eq!(appended.len(), 1);
        assert_eq!((&appended[0]["ticketId"], &appended[0]["repeat"]), (&json!("t-1"), &json!(true)));
        assert!(appended[0]["requestId"].as_str().unwrap().starts_with(&format!("{}/", sent.id)));
        assert!(appended[0]["text"].as_str().unwrap().contains("Noch einmal."));
        let detail = get_report(&app, &sent.id).await.unwrap().unwrap();
        assert_eq!((detail.report.postgate_number, detail.forward), (Some(7), ForwardState::Done));

        // A ticket that is gone takes no repeat, and nothing waits for it.
        fake.lock().unwrap().refuse = Some((404, "not_found"));
        send_report(&app, sender(&key), "r-3", &bug("Titel", "Und wieder.")).await.unwrap();
        eventually("the append is dropped", async || jobs().await.is_empty()).await;
        assert_eq!(calls(&fake, "AppendToReport").len(), 2);
    })
    .await;
}

#[tokio::test]
async fn the_feed_applies_each_update_once_over_a_broken_stream() {
    with(async |app: App| {
        let (people, key) = seed(&app).await;
        let sent = send_report(&app, sender(&key), "r-1", &bug("Titel", "Text.")).await.unwrap();
        let (app, fake) = with_postgate(&app).await;
        let update = |seq: &str, kind: &str, more: Value| {
            let mut u = json!({
                "seq": seq, "kind": kind, "ticketId": "t-9", "number": 9, "externalId": sent.id,
                "createdAt": "2026-12-01T10:00:00Z",
            });
            u.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            u
        };
        fake.lock().unwrap().updates = vec![
            update("1", "UPDATE_KIND_REPLY", json!({ "text": " Danke! ", "author": "Jo" })),
            update("2", "UPDATE_KIND_STATUS", json!({ "status": "STATUS_DONE", "text": "Behoben." })),
            update("3", "UPDATE_KIND_FORWARDED", json!({ "issueUrl": "https://git.test/a/b/issues/12" })),
        ];
        // Two replicas, one reader.
        start(app.clone());
        start(app.clone());
        let cursor = "select coalesce((select (value->>'seq')::bigint from platform_settings
                      where key = 'agentReports.postgateCursor'), 0)";
        eventually("the stream opens again after the cut", async || {
            kick_forward(&app);
            count(&app, cursor).await == 3 && calls(&fake, "WatchUpdates").len() == 2
        })
        .await;
        // What the second stream repeats is through as well.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let watched = calls(&fake, "WatchUpdates");
        assert_eq!(watched.len(), 2, "one reader");
        assert_eq!(watched[1]["after"], json!("3"));

        let detail = get_report(&app, &sent.id).await.unwrap().unwrap();
        let kinds: Vec<_> = detail.updates.iter().map(|u| u.kind).collect();
        assert_eq!(kinds, [UpdateKind::Reply, UpdateKind::Status, UpdateKind::Forwarded]);
        assert_eq!(detail.updates[0].text.as_deref(), Some("Danke!"));
        assert_eq!(detail.report.status, "done");
        assert_eq!((detail.report.gitea_issue, detail.report.postgate_number), (Some(12), Some(9)));
        for kind in ["agentReport.reply", "agentReport.status"] {
            let told: i64 = db::query_scalar(
                "select count(*) from notifications where user_id = 'u-member' and type = $1",
            )
            .bind(kind)
            .fetch_one(&app.db)
            .await
            .unwrap();
            assert_eq!(told, 1, "{kind}");
        }
        // The issue is the developers' matter.
        let mine = list_mine(&app, &people.member).await.unwrap();
        assert!(mine[0].updates.iter().all(|u| u.issue_url.is_none()) && mine[0].report.gitea_url.is_none());

        // Gone in postgate: the next send of the same title is a new report.
        run(&app, "update agent_reports set status = 'open', closed_at = null").await;
        let gone = serde_json::from_value(update("4", "UPDATE_KIND_DELETED", json!({}))).unwrap();
        let both = tokio::join!(apply_update(&app, &gone), apply_update(&app, &gone));
        assert!(both.0.unwrap() ^ both.1.unwrap());
        let detail = get_report(&app, &sent.id).await.unwrap().unwrap();
        assert_eq!(detail.report.status, "discarded");
        assert!(detail.report.postgate_deleted_at.is_some());
        let next = send_report(&app, sender(&key), "r-2", &bug("Titel", "Text.")).await.unwrap();
        assert!(!next.repeated && next.id != sent.id);
    })
    .await;
}

#[tokio::test]
async fn a_persons_report_takes_its_screenshot_along_and_away() {
    with(async |app: App| {
        let (people, _) = seed(&app).await;
        let (app, fake) = with_postgate(&app).await;
        let input =
            PersonReportInput { kind: "idea", title: "Dunkler", text: "Bitte.", page: "/time", browser: "Firefox" };
        let shot = || Some(Screenshot { bytes: Bytes::from_static(b"\x89PNG"), r#type: ImageType::Png });
        let send = async || send_person_report(&app, &people.member, AppLocale::De, &input, shot()).await;
        let sent = send().await.unwrap();
        let stored = report_screenshot(&app, &sent.id).await.unwrap().unwrap();
        assert_eq!((stored.r#type.as_str(), stored.user_id.as_deref()), ("image/png", Some("u-member")));
        assert_eq!(stored.object.bytes().await.unwrap().as_ref(), b"\x89PNG");
        eventually("it is submitted", async || !calls(&fake, "SubmitReport").is_empty()).await;
        assert_eq!(calls(&fake, "SubmitReport")[0]["screenshot"], json!("iVBORw=="));
        let row = get_report(&app, &sent.id).await.unwrap().unwrap().report;
        assert_eq!((row.org_name.as_deref(), row.client.as_str()), (Some("Erste GmbH"), "web"));

        db::query(
            "insert into agent_reports (id, source, kind, title, title_key, text, user_id, person_name, client,
                                        app_version, created_at, last_at)
             with recursive g (n) as (select 2 union all select n + 1 from g where n < $2)
             select 'rep-' || n, 'person', 'bug', 't', 't', 't', 'u-member', 'Mia', 'web', '0', $1, $1 from g",
        )
        .bind(now_ms())
        .bind(i32::try_from(PERSON_REPORTS_PER_DAY).unwrap())
        .execute(&app.db)
        .await
        .unwrap();
        let over = send().await.unwrap_err();
        assert_eq!(rule(&over).unwrap().reason, AgentReason::Limit);
        let acta_platform::config::Storage::Fs { path } = &app.config.storage else { panic!("files") };
        let files = |dir: &std::path::Path| std::fs::read_dir(dir.join("reports")).unwrap().count();
        assert_eq!(files(path), 1, "the refused one left no file");

        // Half a year after it was closed it goes, with its file.
        run(&app, "update agent_reports set status = 'done', closed_at = 1 where screenshot_type is not null").await;
        tick(&app).await;
        assert!(get_report(&app, &sent.id).await.unwrap().is_none());
        assert!(app.storage.get(&report_screenshot_key(&sent.id)).await.unwrap().is_none());
        assert!(remove_report(&app, "rep-2").await.unwrap());
        assert!(!remove_report(&app, "rep-2").await.unwrap());
    })
    .await;
}
