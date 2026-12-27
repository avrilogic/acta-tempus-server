//! The addresses whose body is a file. No table stands
//! before them as before the calls: each one checks for itself who may.

use acta_agents::agent_reports::{self, report_screenshot, send_person_report};
use acta_platform::answer::{Refusal, refusals};
use acta_platform::cookies;
use acta_platform::db;
use acta_platform::platform_settings::{get_platform_settings, upload_policy, upload_refusal};
use acta_platform::storage::{Object, document_key, screenshot_key};
use acta_platform::{Actor, App, Error, Result};
use acta_rules::agent::AgentReason;
use acta_rules::agent::report::{PersonReportInput, REPORT_LIMITS, image_type};
use acta_rules::agent::text::trim;
use acta_rules::i18n::{AppLocale, LOCALE_COOKIE, LocaleSources, resolve_locale, t};
use acta_rules::permissions::Ability;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, Query, Request, State};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use http::request::Parts;
use http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use serde_json::{Map, Value, json};

use crate::documents::{self, NewDocument};
use crate::files::{
    Mode, clean_filename, clean_mime_type, document_for, document_target, download_headers,
    require_screenshots, screenshot_for,
};
pub use crate::form::MAX_BODY;
use crate::form::{Form, Part, TEXT};
use crate::{exports, logo, screenshots, to_the_end};

type Answer = Result<Response, Refusal>;
type Params = Query<Vec<(String, String)>>;

const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// To be put behind the sign-in of the server, which leaves the [`Actor`] in
/// the request's extensions.
pub fn routes(app: &App) -> Router {
    Router::new()
        .route("/api/documents", post(upload_document))
        .route("/api/documents/{id}", get(download_document))
        .route("/api/screenshots", post(upload_screenshot))
        .route("/api/screenshots/{id}", get(download_screenshot))
        .route("/api/org/logo", get(download_logo).post(upload_logo))
        .route("/api/org/logo/{slug}", get(download_door_logo))
        .route("/api/reports", post(send_report))
        .route("/api/reports/{id}/screenshot", get(download_report_screenshot))
        .route("/api/export/timesheet", get(export_timesheet))
        .route("/api/export/kostenkontrolle", get(export_kostenkontrolle))
        .method_not_allowed_fallback(async |method: Method| {
            (StatusCode::METHOD_NOT_ALLOWED, format!("{method} method not allowed"))
        })
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn(refusals))
        .with_state(app.clone())
}

/// Who asks; without a session the answer is 401.
struct Me(Actor);

impl<S: Sync> FromRequestParts<S> for Me {
    type Rejection = Refusal;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Refusal> {
        let actor = parts.extensions.get::<Actor>().cloned();
        Ok(Self(actor.ok_or_else(|| Error::unauthenticated("Unauthorized"))?))
    }
}

/// The active organisation, with the text these addresses refuse with.
fn org(user: &Actor) -> Result<&str> {
    user.org_id.as_deref().ok_or_else(|| Error::forbidden("Forbidden"))
}

fn stream(object: Object, mut headers: HeaderMap) -> Response {
    headers.insert(header::CONTENT_LENGTH, object.len.into());
    (headers, Body::from_stream(object.body)).into_response()
}

fn headers<const N: usize>(list: [(header::HeaderName, &'static str); N]) -> HeaderMap {
    list.into_iter().map(|(name, value)| (name, HeaderValue::from_static(value))).collect()
}

/// Bytes the platform allows per file: what a form keeps in memory at most.
async fn max_upload(app: &App) -> Result<usize> {
    Ok(usize::try_from(get_platform_settings(app).await?.upload_max_mb)? * 1024 * 1024)
}

/// Asked once the file is there, so that uploads side by side count each other.
async fn check_upload(app: &App, org_id: &str, size: usize) -> Result<()> {
    match upload_refusal(&upload_policy(app, org_id).await?, i64::try_from(size)?) {
        Some(refusal) => Err(Error::forbidden(refusal)),
        None => Ok(()),
    }
}

// ── Documents ───────────────────────────────────────────────────────────────

/// To an entry (`entryId`) or a project (`projectId`): a `file`, or
/// `textContent` + `filename` for a note.
async fn upload_document(State(app): State<App>, Me(user): Me, request: Request) -> Answer {
    let org_id = org(&user)?;
    let max = max_upload(&app).await?;
    let fields =
        [("entryId", TEXT), ("projectId", TEXT), ("filename", TEXT), ("textContent", max), ("file", max)];
    let mut form = Form::read(request, &fields).await?;
    let filled = |name| form.text(name).filter(|value| !value.is_empty());

    let target =
        document_target(&app, &user, filled("entryId").as_deref(), filled("projectId").as_deref()).await?;
    let (new, size) = if let (Some(text), Some(name)) = (form.text("textContent"), filled("filename")) {
        let filename = clean_filename(&name);
        let mime_type = if filename.ends_with(".md") { "text/markdown" } else { "text/plain" };
        (
            NewDocument { filename, mime_type: mime_type.to_owned(), data: text.into(), key_id: None },
            form.size("textContent"),
        )
    } else if let Some(file) = form.take_file("file") {
        let filename = clean_filename(file.file_name());
        let mime_type = clean_mime_type(&file.content_type);
        (NewDocument { filename, mime_type, data: file.data, key_id: None }, file.size)
    } else {
        return Err(Error::invalid("file oder textContent fehlt").into());
    };
    check_upload(&app, org_id, size).await?;
    let doc = to_the_end(async move { documents::create(&app, &user, target, new).await }).await?;
    Ok(Json(json!({ "success": true, "id": doc.id, "document": doc })).into_response())
}

/// A `file` for an entry that came with an API key instead of a session (`/mcp`).
pub async fn attach(app: App, user: Actor, key_id: String, entry_id: String, request: Request) -> Response {
    let stored = async {
        let mut form = Form::read(request, &[("file", max_upload(&app).await?)]).await?;
        let target = document_target(&app, &user, Some(&entry_id), None).await?;
        let file = file_of(&mut form)?;
        check_upload(&app, org(&user)?, file.size).await?;
        let new = NewDocument {
            filename: clean_filename(file.file_name()),
            mime_type: clean_mime_type(&file.content_type),
            data: file.data,
            key_id: Some(key_id),
        };
        to_the_end(async move { documents::create(&app, &user, target, new).await }).await
    };
    match stored.await {
        Ok(doc) => Json(json!({ "id": doc.id })).into_response(),
        Err(e) => Refusal(e).into_response(),
    }
}

async fn download_document(
    State(app): State<App>,
    Me(user): Me,
    Path(id): Path<String>,
    Query(params): Params,
) -> Answer {
    let doc = document_for(&app, &id, &user, Mode::Read).await?;
    let object = app.storage.get(&document_key(&doc.id)).await?;
    let object = object.ok_or_else(|| Error::not_found("File not found"))?;
    let download = params.iter().any(|(name, _)| name == "download");
    let headers = download_headers(&doc.filename, &doc.mime_type, object.len, download)?;
    Ok(stream(object, headers))
}

// ── Screenshots ─────────────────────────────────────────────────────────────

async fn upload_screenshot(State(app): State<App>, Me(user): Me, request: Request) -> Answer {
    let org_id = org(&user)?;
    require_screenshots(&app, org_id).await?;
    let max = max_upload(&app).await?;
    let mut form =
        Form::read(request, &[("file", max), ("width", TEXT), ("height", TEXT), ("projectId", TEXT)]).await?;
    let size = (pixels(&form, "width")?, pixels(&form, "height")?);
    let project_id = form.text("projectId").filter(|id| !id.is_empty());
    let file = file_of(&mut form)?;
    check_upload(&app, org_id, file.size).await?;
    let id =
        to_the_end(
            async move { screenshots::create(&app, &user, project_id.as_deref(), size, file.data).await },
        )
        .await?;
    Ok(Json(json!({ "id": id })).into_response())
}

/// `Number(value ?? 0)`; what is no whole number has never been stored.
fn pixels(form: &Form, name: &str) -> Result<i32> {
    let text = form.text(name).unwrap_or_default();
    match trim(&text) {
        "" => Ok(0),
        text => Ok(text.parse()?),
    }
}

/// The part `file`. Text in its place was always answered with 500.
fn file_of(form: &mut Form) -> Result<Part> {
    if form.text("file").is_some_and(|text| !text.is_empty()) {
        return Err(Error::fault("the field \"file\" is no file"));
    }
    form.take_file("file").ok_or_else(|| Error::invalid("file required"))
}

async fn download_screenshot(State(app): State<App>, Me(user): Me, Path(id): Path<String>) -> Answer {
    require_screenshots(&app, org(&user)?).await?;
    let row = screenshot_for(&app, &id, &user, Mode::Read).await?;
    let object = app.storage.get(&screenshot_key(&row.id)).await?;
    let object = object.ok_or_else(|| Error::not_found("File not found"))?;
    Ok(stream(
        object,
        headers([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=86400")]),
    ))
}

// ── Logo ────────────────────────────────────────────────────────────────────

async fn download_logo(State(app): State<App>, Me(user): Me) -> Answer {
    let (object, mime_type) = logo::read(&app, &user).await?;
    Ok(stream(
        object,
        headers([(header::CONTENT_TYPE, mime_type), (header::CACHE_CONTROL, "private, max-age=3600")]),
    ))
}

/// Without a session: it stands above the sign-in.
async fn download_door_logo(State(app): State<App>, Path(slug): Path<String>) -> Answer {
    let (object, mime_type) = logo::at_door(&app, &slug).await?;
    Ok(stream(
        object,
        headers([(header::CONTENT_TYPE, mime_type), (header::CACHE_CONTROL, "public, max-age=3600")]),
    ))
}

async fn upload_logo(State(app): State<App>, Me(user): Me, request: Request) -> Answer {
    if !user.can(Ability::SettingsManage) {
        return Err(Error::forbidden("Forbidden").into());
    }
    let mut form = Form::read(request, &[("file", logo::MAX_BYTES)]).await?;
    let file = file_of(&mut form)?;
    to_the_end(async move { logo::replace(&app, &user, &file.content_type, file.size, file.data).await })
        .await?;
    Ok(Json(json!({ "success": true })).into_response())
}

// ── A person's report ───────────────────────────────────────────────────────

/// From the user menu (specs/014 US5, contracts/http.md): kind, title, text,
/// page and an optional screenshot. The browser comes from the request, never
/// from the form. Refusals answer JSON with a message in the person's language.
async fn send_report(State(app): State<App>, Me(user): Me, request: Request) -> Answer {
    if !get_platform_settings(&app).await?.person_reports_enabled {
        return Err(Error::not_found("Not found").into());
    }
    let locale = locale_of(&app, &user, request.headers()).await?;
    let browser =
        request.headers().get(header::USER_AGENT).map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());
    let refuse = |status: StatusCode, reason: &str, message: String, detail: Map<String, Value>| {
        let mut body = json!({ "ok": false, "reason": reason, "message": message });
        if let Some(body) = body.as_object_mut() {
            body.extend(detail);
        }
        Ok((status, Json(body)).into_response())
    };
    let say = |key| t(locale, key, &[]);

    let fields = [
        ("kind", TEXT),
        ("title", TEXT),
        ("text", TEXT),
        ("page", TEXT),
        ("screenshot", REPORT_LIMITS.screenshot),
    ];
    let Ok(mut form) = Form::read(request, &fields).await else {
        return refuse(StatusCode::BAD_REQUEST, "invalid", say("report.failed"), Map::new());
    };
    let mut screenshot = None;
    if let Some(file) = form.take_file("screenshot").filter(|file| file.size > 0) {
        if file.size > REPORT_LIMITS.screenshot {
            let max = Map::from_iter([("max".to_owned(), REPORT_LIMITS.screenshot.into())]);
            return refuse(StatusCode::PAYLOAD_TOO_LARGE, "tooLarge", say("report.tooLarge"), max);
        }
        let Some(r#type) = image_type(&file.data) else {
            return refuse(StatusCode::BAD_REQUEST, "invalid", say("report.badType"), Map::new());
        };
        screenshot = Some(agent_reports::Screenshot { bytes: file.data, r#type });
    }

    let field = |name| form.text(name).unwrap_or_default();
    let (kind, title, text, page) = (field("kind"), field("title"), field("text"), field("page"));
    let input = PersonReportInput {
        kind: &kind,
        title: &title,
        text: &text,
        page: &page,
        browser: browser.as_deref().unwrap_or_default(),
    };
    match send_person_report(&app, &user, locale, &input, screenshot).await {
        Ok(answer) => Ok(Json(answer).into_response()),
        Err(e) => match acta_agents::rule(&e) {
            Some(broken) => {
                let limit = broken.reason == AgentReason::Limit;
                let status = if limit { StatusCode::TOO_MANY_REQUESTS } else { StatusCode::BAD_REQUEST };
                refuse(status, broken.reason.as_str(), broken.message.clone(), broken.detail.clone())
            }
            None => Err(e.into()),
        },
    }
}

/// The language of a request (`locals.locale`).
async fn locale_of(app: &App, user: &Actor, headers: &HeaderMap) -> Result<AppLocale> {
    let org_default: Option<(String,)> =
        db::query_as("select default_locale from organizations where id = $1")
            .bind(&user.org_id)
            .fetch_optional(&app.db)
            .await?;
    Ok(resolve_locale(LocaleSources {
        user: user.locale.as_deref(),
        cookie: cookies::get(headers, LOCALE_COOKIE),
        accept_language: headers.get(header::ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()),
        org_default: org_default.as_ref().map(|(locale,)| locale.as_str()),
    }))
}

/// For superadmins and the person who sent it; anyone else learns nothing
/// (specs/014 FR-048). Works while the switch is off, so stored reports stay
/// complete.
async fn download_report_screenshot(State(app): State<App>, Me(user): Me, Path(id): Path<String>) -> Answer {
    let shot = report_screenshot(&app, &id).await?;
    let shot = shot
        .filter(|s| s.user_id.as_ref() == Some(&user.id) || user.can(Ability::AdminAccess))
        .ok_or_else(|| Error::not_found("Not found"))?;
    let mut headers = headers([
        (header::CONTENT_DISPOSITION, "inline"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CACHE_CONTROL, "private, max-age=300"),
    ]);
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_str(&shot.r#type)?);
    Ok(stream(shot.object, headers))
}

// ── Exports ─────────────────────────────────────────────────────────────────

fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str())
}

fn workbook(file: exports::ExportFile) -> Answer {
    let mut disposition = b"attachment; filename=\"".to_vec();
    for c in file.name.chars() {
        // A header holds Latin-1: a name beyond it was always answered with 500.
        disposition
            .push(u8::try_from(c).map_err(|_| Error::fault("the file name does not fit into a header"))?);
    }
    disposition.push(b'"');
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static(XLSX)),
        (header::CONTENT_DISPOSITION, HeaderValue::from_bytes(&disposition)?),
        (header::CONTENT_LENGTH, file.data.len().into()),
    ];
    Ok((headers, file.data).into_response())
}

async fn export_timesheet(State(app): State<App>, Me(user): Me, Query(params): Params) -> Answer {
    let of = |name| param(&params, name);
    workbook(exports::timesheet(&app, &user, of("userId"), of("from"), of("to")).await?)
}

async fn export_kostenkontrolle(State(app): State<App>, Me(user): Me, Query(params): Params) -> Answer {
    let of = |name| param(&params, name);
    workbook(exports::kostenkontrolle(&app, &user, of("projectId"), of("from"), of("to")).await?)
}
