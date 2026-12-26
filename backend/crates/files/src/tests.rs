//! The addresses and calls as the browser uses them, on a database of their own.

use acta_platform::db;
use acta_platform::testdb::{People, seed_people, with};
use acta_platform::zone::Midnight;
use acta_platform::{Actor, App};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::response::Response;
use bytes::Bytes;
use connectrpc::ConnectRpcService;
use http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0000";

struct Server(Router);

struct Got {
    status: u16,
    headers: HeaderMap,
    body: Bytes,
}

impl Got {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
    fn message(&self) -> String {
        self.json()["message"].as_str().unwrap().to_owned()
    }
    /// As Latin-1, which is what a header holds.
    fn header(&self, name: &str) -> String {
        self.headers
            .get(name)
            .map(|v| v.as_bytes().iter().map(|b| char::from(*b)).collect())
            .unwrap_or_default()
    }
}

/// A part of a form: its name, the file name and type of a file, the content.
type Part<'a> = (&'a str, Option<(&'a str, &'a str)>, &'a [u8]);

impl Server {
    fn new(app: &App) -> Self {
        let calls = ConnectRpcService::new(crate::rpc::register(app, connectrpc::Router::new()));
        Self(crate::http::routes(app).fallback_service(calls))
    }

    async fn ask(&self, who: Option<&Actor>, request: http::request::Builder, body: impl Into<Body>) -> Got {
        let mut request: Request = request.body(body.into()).unwrap();
        if let Some(actor) = who {
            request.extensions_mut().insert(actor.clone());
        }
        let response: Response = self.0.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        Got {
            status: parts.status.as_u16(),
            headers: parts.headers,
            body: to_bytes(body, usize::MAX).await.unwrap(),
        }
    }

    async fn get(&self, who: Option<&Actor>, uri: &str) -> Got {
        self.ask(who, Request::get(uri).header("accept", "*/*"), "").await
    }

    async fn post(&self, who: Option<&Actor>, uri: &str, parts: &[Part<'_>]) -> Got {
        let mut body = Vec::new();
        for (name, file, content) in parts {
            body.extend_from_slice(
                format!("--b\r\ncontent-disposition: form-data; name=\"{name}\"").as_bytes(),
            );
            if let Some((filename, mime_type)) = file {
                body.extend_from_slice(
                    format!("; filename=\"{filename}\"\r\ncontent-type: {mime_type}").as_bytes(),
                );
            }
            body.extend_from_slice(b"\r\n\r\n");
            body.extend_from_slice(content);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(b"--b--\r\n");
        let request = Request::post(uri)
            .header("accept", "*/*")
            .header("content-type", "multipart/form-data; boundary=b");
        self.ask(who, request, body).await
    }

    async fn call(&self, who: &Actor, call: &str, input: Value) -> Got {
        let request =
            Request::post(format!("/acta.files.v1.{call}")).header("content-type", "application/json");
        self.ask(Some(who), request, input.to_string()).await
    }
}

async fn sql(app: &App, sql: &str) {
    app.db.script(sql).await.unwrap();
}

/// An entry of the member and one of the admin on the project.
async fn seed_entries(app: &App, people: &People) {
    for (id, user, start, sec, text) in [
        ("e-member", &people.member.id, "2026-03-29T01:30+01", 5400, "Zählen"),
        ("e-admin", &people.admin.id, "2026-03-29T22:00+02", 3600, "ändern"),
    ] {
        let start = start.parse::<jiff::Timestamp>().unwrap().as_millisecond();
        db::query(
            "insert into time_entries (id, user_id, project_id, date, started_at, duration_sec, description)
             values ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(user)
        .bind(&people.project_id)
        .bind(Midnight(start))
        .bind(start)
        .bind(sec)
        .bind(text)
        .execute(&app.db)
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn a_document_from_upload_to_deletion() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        seed_entries(&app, &people).await;
        let server = Server::new(&app);
        let (admin, member, stranger) =
            (Some(&people.admin), Some(&people.member), Some(&people.other_admin));
        let project = people.project_id.as_bytes();

        // Path parts, a quote and line breaks as browsers escape them, umlauts.
        let name = "..\\geheim/Übersicht %22neu%22%0D%0AX-Evil: 1.html";
        let page = b"<script>alert(1)</script>".as_slice();
        let file = ("file", Some((name, "Text/HTML; charset=utf-8")), page);
        let sent = server.post(member, "/api/documents", &[file, ("entryId", None, b"e-member")]).await;
        assert_eq!(sent.status, 200, "{:?}", sent.body);
        let (sent, id) = (sent.json(), sent.json()["id"].as_str().unwrap().to_owned());
        let doc = &sent["document"];
        assert_eq!(sent["success"], true);
        assert_eq!(doc["id"], json!(id));
        assert_eq!(doc["filename"], "Übersicht neuX-Evil: 1.html");
        assert_eq!((&doc["mimeType"], &doc["size"]), (&json!("text/html"), &json!(page.len())));
        assert_eq!((&doc["entryId"], &doc["projectId"]), (&json!("e-member"), &json!(people.project_id)));
        assert_eq!((&doc["orgId"], &doc["userId"]), (&json!("org-one"), &json!(people.member.id)));
        assert!(doc["createdAt"].is_i64());

        let uri = format!("/api/documents/{id}");
        let got = server.get(admin, &uri).await;
        assert_eq!((got.status, got.body.as_ref()), (200, page));
        let escaped = "%C3%9Cbersicht%20neuX-Evil%3A%201.html";
        assert_eq!(
            got.header("content-disposition"),
            format!("attachment; filename=\"{escaped}\"; filename*=UTF-8''{escaped}")
        );
        assert_eq!(got.header("content-type"), "text/plain; charset=utf-8");
        assert_eq!(got.header("content-length"), page.len().to_string());
        assert_eq!(got.header("x-content-type-options"), "nosniff");
        assert!(got.header("content-security-policy").starts_with("sandbox;"));

        // Another organisation, nobody, an id that is not there; a person gets a page.
        assert_eq!(server.get(stranger, &uri).await.status, 403);
        assert_eq!(server.get(None, &uri).await.message(), "Unauthorized");
        assert_eq!(server.get(admin, "/api/documents/doc-x").await.message(), "Error: 404");
        let page =
            server.ask(admin, Request::get("/api/documents/doc-x").header("accept", "text/html"), "").await;
        assert_eq!((page.status, page.header("content-type").as_str()), (404, "text/html; charset=utf-8"));

        // Where it does not belong.
        let to = async |who, field: &str, id: &str| {
            let file = ("file", Some(("x.txt", "text/plain")), b"x".as_slice());
            server.post(who, "/api/documents", &[(field, None, id.as_bytes()), file]).await.status
        };
        assert_eq!(to(member, "entryId", "e-admin").await, 403);
        assert_eq!(to(admin, "entryId", "e-member").await, 200);
        assert_eq!(to(stranger, "projectId", "p-one").await, 403);
        assert_eq!(to(member, "projectId", "p-x").await, 404);
        assert_eq!(to(member, "x", "x").await, 400);
        assert_eq!(to(None, "projectId", "p-one").await, 401);

        // A note at the project.
        let note = [
            ("projectId", None, project),
            ("filename", None, b"notiz.md".as_slice()),
            ("textContent", None, "Grüße".as_bytes()),
        ];
        let note = server.post(admin, "/api/documents", &note).await.json()["document"].clone();
        assert_eq!((&note["mimeType"], &note["size"]), (&json!("text/markdown"), &json!(7)));
        let note_id = note["id"].as_str().unwrap();
        let uri_note = format!("/api/documents/{note_id}?download");
        assert!(server.get(member, &uri_note).await.header("content-disposition").starts_with("attachment;"));

        // The calls around it.
        let change = async |who, call: &str, input: Value| {
            server.call(who, &format!("DocumentsService/{call}"), input).await.status
        };
        let edit = json!({ "id": note_id, "content": "Neu" });
        assert_eq!(change(&people.member, "UpdateContent", edit.clone()).await, 403);
        assert_eq!(change(&people.admin, "UpdateContent", edit).await, 200);
        assert_eq!(server.get(member, &uri_note).await.body, "Neu");
        assert_eq!(
            change(&people.admin, "Rename", json!({ "id": note_id, "filename": " a/b.md " })).await,
            200
        );
        assert_eq!(change(&people.admin, "Rename", json!({ "id": note_id, "filename": " " })).await, 400);
        let listed =
            server.call(&people.member, "DocumentsService/List", json!({ "projectId": "p-one" })).await;
        let listed = listed.json()["documents"].clone();
        assert_eq!(listed.as_array().unwrap().len(), 1, "without those of entries");
        assert_eq!((&listed[0]["filename"], &listed[0]["size"]), (&json!("b.md"), &json!(3)));
        let shown = server.call(&people.member, "DocumentsService/Page", json!({})).await.json();
        // The note, the member's own, and the admin's at the member's entry.
        assert_eq!(shown["documents"].as_array().unwrap().len(), 3);
        let shown = &shown["documents"][0];
        assert_eq!(
            (&shown["uploader"], &shown["projectTitle"]),
            (&json!("Ada Admin"), &json!("Projekt Eins"))
        );

        assert_eq!(change(&people.other_admin, "Delete", json!({ "id": id })).await, 403);
        assert_eq!(change(&people.member, "Delete", json!({ "id": id })).await, 200);
        assert_eq!(server.get(member, &uri).await.status, 404);
        assert!(app.storage.get(&acta_platform::storage::document_key(&id)).await.unwrap().is_none());
    })
    .await;
}

#[tokio::test]
async fn uploads_that_are_refused() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        let server = Server::new(&app);
        let upload = async |bytes: usize| {
            let content = vec![b'x'; bytes];
            // The file before its target: the rest of the form is still read.
            let parts = [
                ("file", Some(("x.bin", "")), content.as_slice()),
                ("projectId", None, people.project_id.as_bytes()),
            ];
            server.post(Some(&people.member), "/api/documents", &parts).await
        };
        sql(&app, "insert into platform_settings values ('uploadMaxMb', '1', 1), ('orgQuotaMb', '1', 1)")
            .await;
        assert_eq!(upload(600_000).await.status, 200);
        let full = upload(600_000).await;
        assert_eq!(
            (full.status, full.message().as_str()),
            (403, "Speicherplatz der Organisation erschöpft (1 MB).")
        );
        let large = upload(1024 * 1024 + 1).await;
        assert_eq!((large.status, large.message().as_str()), (403, "Datei zu groß (max. 1 MB)."));
        sql(&app, "update organizations set uploads_enabled = false").await;
        assert_eq!(upload(1).await.message(), "Datei-Uploads sind für diese Organisation deaktiviert.");
        let (kept,): (i64,) =
            db::query_as("select count(*) from documents").fetch_one(&app.db).await.unwrap();
        assert_eq!(kept, 1);

        // More than any upload may have, said beforehand or not.
        let request = || {
            Request::post("/api/documents")
                .header("accept", "*/*")
                .header("content-type", "multipart/form-data; boundary=b")
        };
        let said = request().header("content-length", crate::form::MAX_BODY + 1);
        let said = server.ask(Some(&people.member), said, "").await;
        assert_eq!((said.status, said.message().as_str()), (413, "Payload Too Large"));
        let broken = server.ask(Some(&people.member), request(), "--b\r\nno form").await;
        assert_eq!((broken.status, broken.message().as_str()), (500, "Internal Error"));
        let wrong = server.ask(None, Request::delete("/api/documents"), "").await;
        assert_eq!((wrong.status, wrong.body.as_ref()), (405, b"DELETE method not allowed".as_slice()));
    })
    .await;
}

#[tokio::test]
async fn a_file_that_comes_with_a_key() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        seed_entries(&app, &people).await;
        sql(
            &app,
            "insert into api_keys (id, user_id, org_id, name, lookup, secret_hash, scopes, write_window_days,
                                   expires_at, created_at)
             values ('key', 'u-member', 'org-one', 'Laptop', 'aa', '-', '[]', 14, 0, 0)",
        )
        .await;
        let attach = async |entry: &str, field: &str| {
            let body = format!(
                "--b\r\ncontent-disposition: form-data; name=\"{field}\"; filename=\"bild.jpg\"\r\n\
                 content-type: image/jpeg\r\n\r\njpg\r\n--b--\r\n"
            );
            let request = Request::post("/")
                .header("content-type", "multipart/form-data; boundary=b")
                .body(body.into())
                .unwrap();
            let answer = crate::http::attach(
                app.clone(),
                people.member.clone(),
                "key".into(),
                entry.to_owned(),
                request,
            )
            .await;
            let status = answer.status().as_u16();
            let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice::<Value>(&body).unwrap())
        };
        let (status, stored) = attach("e-member", "file").await;
        assert_eq!(status, 200);
        let server = Server::new(&app);
        let uri = format!("/api/documents/{}", stored["id"].as_str().unwrap());
        let got = server.get(Some(&people.member), &uri).await;
        assert_eq!((&got.body[..], got.header("content-type").as_str()), (b"jpg".as_slice(), "image/jpeg"));
        let key: Option<String> =
            db::query_scalar("select key_id from documents").fetch_one(&app.db).await.unwrap();
        assert_eq!(key.as_deref(), Some("key"));

        assert_eq!(attach("e-member", "other").await, (400, json!({ "message": "file required" })));
        assert_eq!(attach("e-admin", "file").await.0, 403);
    })
    .await;
}

#[tokio::test]
async fn screenshots_and_the_logo() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        let server = Server::new(&app);
        let (admin, member, stranger) =
            (Some(&people.admin), Some(&people.member), Some(&people.other_admin));
        let shot = [
            ("file", Some(("screenshot.jpg", "image/jpeg")), b"jpg".as_slice()),
            ("width", None, b"640"),
            ("height", None, b"480"),
        ];
        assert_eq!(server.post(member, "/api/screenshots", &shot).await.message(), "Screenshots disabled");
        sql(&app, "update organizations set screenshots_enabled = true").await;
        assert_eq!(server.post(member, "/api/screenshots", &shot[1..]).await.message(), "file required");
        let mut ids = Vec::new();
        for _ in 0..2 {
            let sent = server.post(member, "/api/screenshots", &shot).await;
            ids.push(sent.json()["id"].as_str().unwrap().to_owned());
        }
        let uri = format!("/api/screenshots/{}", ids[0]);
        let got = server.get(admin, &uri).await;
        assert_eq!((got.status, got.body.as_ref()), (200, b"jpg".as_slice()));
        assert_eq!(got.header("content-type"), "image/jpeg");
        assert_eq!(server.get(stranger, &uri).await.status, 403);
        assert_eq!(server.get(None, &uri).await.status, 401);
        let call = async |who, call: &str, input: Value| {
            server.call(who, &format!("ScreenshotsService/{call}"), input).await
        };
        let list = call(&people.member, "List", json!({})).await.json();
        assert_eq!(
            (&list["screenshots"][1]["width"], &list["screenshots"][1]["size"]),
            (&json!(640), &json!(3))
        );
        assert_eq!(call(&people.admin, "List", json!({})).await.json(), json!({}), "only one's own");
        assert_eq!(call(&people.other_admin, "Delete", json!({ "id": ids[0] })).await.status, 403);
        assert_eq!(call(&people.admin, "Delete", json!({ "id": ids[0] })).await.status, 200);
        assert_eq!(server.get(admin, &uri).await.status, 404);
        let before = json!({ "before": "2000-01-01T00:00:00Z" });
        assert_eq!(call(&people.member, "DeleteRange", before).await.json(), json!({}));
        assert_eq!(call(&people.member, "DeleteRange", json!({})).await.json(), json!({ "deleted": 1 }));

        let logo = |mime_type, content| [("file", Some(("logo", mime_type)), content)];
        let post = async |who, parts: &[Part<'_>]| server.post(who, "/api/org/logo", parts).await;
        assert_eq!(server.get(member, "/api/org/logo").await.message(), "No logo");
        assert_eq!(post(member, &logo("image/png", PNG)).await.status, 403);
        assert_eq!(
            post(admin, &logo("image/svg+xml", b"<svg/>")).await.message(),
            "Nur PNG, JPG und WEBP erlaubt"
        );
        let big = vec![0; 2 * 1024 * 1024 + 1];
        assert_eq!(post(admin, &logo("image/png", &big)).await.message(), "Datei zu groß (max. 2 MB)");
        assert_eq!(post(admin, &logo("image/png", PNG)).await.json(), json!({ "success": true }));
        assert_eq!(post(admin, &logo("image/webp", b"webp")).await.status, 200);
        let got = server.get(member, "/api/org/logo").await;
        assert_eq!(
            (got.header("content-type").as_str(), got.body.as_ref()),
            ("image/webp", b"webp".as_slice())
        );
        assert_eq!(server.get(stranger, "/api/org/logo").await.status, 404);
        // Above the sign-in at the organisation's address, but not a person's.
        let door = async || server.get(None, "/api/org/logo/erste").await;
        assert_eq!(door().await.body.as_ref(), b"webp");
        db::query("update organizations set kind = 'personal'").execute(&app.db).await.unwrap();
        assert_eq!(door().await.status, 404);
        assert_eq!(server.call(&people.admin, "OrgService/DeleteLogo", json!({})).await.status, 200);
        assert_eq!(server.get(member, "/api/org/logo").await.status, 404);
    })
    .await;
}

#[tokio::test]
async fn a_persons_report() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        let server = Server::new(&app);
        let (admin, member) = (Some(&people.admin), Some(&people.member));
        let send = async |title: &str, shot: Option<&[u8]>| {
            let mut parts: Vec<Part<'_>> = vec![
                ("kind", None, b"bug"),
                ("title", None, title.as_bytes()),
                ("text", None, b"Der Kalender springt."),
            ];
            parts.extend(shot.map(|content| ("screenshot", Some(("shot.png", "image/png")), content)));
            server.post(member, "/api/reports", &parts).await
        };
        assert_eq!(send("Kalender", None).await.status, 404);
        sql(&app, "insert into platform_settings values ('personReportsEnabled', 'true', 1)").await;
        let long = send(&"x".repeat(121), None).await;
        assert_eq!(
            (long.status, &long.json()["reason"], &long.json()["max"]),
            (400, &json!("invalid"), &json!(120))
        );
        let svg = send("Kalender", Some(b"<svg/>")).await;
        assert_eq!((svg.status, svg.message().as_str()), (400, "Nur PNG, JPEG oder WebP."));
        let big = send("Kalender", Some(&[PNG, &vec![0; 5 * 1024 * 1024]].concat())).await;
        assert_eq!((big.status, &big.json()["reason"]), (413, &json!("tooLarge")));

        let sent = send("Kalender", Some(PNG)).await;
        assert_eq!((sent.status, &sent.json()["ok"]), (200, &json!(true)));
        let uri = format!("/api/reports/{}/screenshot", sent.json()["id"].as_str().unwrap());
        let got = server.get(member, &uri).await;
        assert_eq!((got.header("content-type").as_str(), got.body.as_ref()), ("image/png", PNG));
        // An organisation's admin is nobody here, the platform's sees it.
        assert_eq!(server.get(admin, &uri).await.message(), "Not found");
        let superadmin = Actor { is_superadmin: true, ..people.admin.clone() };
        assert_eq!(server.get(Some(&superadmin), &uri).await.status, 200);
    })
    .await;
}

#[tokio::test]
async fn exports_for_who_may_have_them() {
    with(async |app: App| {
        let people = seed_people(&app).await;
        seed_entries(&app, &people).await;
        let server = Server::new(&app);
        let (admin, member, stranger) =
            (Some(&people.admin), Some(&people.member), Some(&people.other_admin));
        let days = "from=2026-03-29&to=2026-03-29";
        let kosten = format!("/api/export/kostenkontrolle?projectId={}&{days}", people.project_id);
        let got = server.get(admin, &kosten).await;
        assert_eq!((got.status, &got.body[..2]), (200, b"PK".as_slice()));
        assert_eq!(got.header("content-length"), got.body.len().to_string());
        assert_eq!(
            got.header("content-disposition"),
            "attachment; filename=\"Kostenkontrolle_Kundin_AG_Projekt_Eins_2026-03-29_2026-03-29.xlsx\""
        );
        assert_eq!(server.get(member, &kosten).await.status, 403);
        assert_eq!(server.get(stranger, &kosten).await.message(), "Projekt nicht gefunden");
        assert_eq!(server.get(None, &kosten).await.status, 401);

        let sheet = |user: &Actor| format!("/api/export/timesheet?userId={}&{days}", user.id);
        assert_eq!(server.get(admin, &sheet(&people.member)).await.status, 200);
        assert_eq!(server.get(member, &sheet(&people.member)).await.status, 200);
        assert_eq!(server.get(member, &sheet(&people.admin)).await.status, 403);
        assert_eq!(server.get(stranger, &sheet(&people.member)).await.status, 403);
        assert_eq!(
            server.get(admin, "/api/export/timesheet?userId=u-x&from=2026-01-01&to=2026-01-01").await.status,
            404
        );
        let backwards =
            format!("/api/export/timesheet?userId={}&from=2026-01-02&to=2026-01-01", people.member.id);
        assert_eq!(server.get(admin, &backwards).await.message(), "from darf nicht nach to liegen");

        // Latin-1 fits into the header, more does not (as before).
        sql(&app, "update users set first_name = 'Jürgen  B.' where id = 'u-member'").await;
        assert!(
            server
                .get(admin, &sheet(&people.member))
                .await
                .header("content-disposition")
                .contains("_Jürgen_B._")
        );
        sql(&app, "update users set first_name = 'Łukasz' where id = 'u-member'").await;
        assert_eq!(server.get(admin, &sheet(&people.member)).await.status, StatusCode::INTERNAL_SERVER_ERROR);
    })
    .await;
}
