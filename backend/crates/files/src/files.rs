//! Who may see and change which file, and what a stored file may be to a
//! browser. Shared by the calls and the HTTP
//! addresses.

use acta_platform::db::{self, AssertSqlSafe, FromRow};
use acta_platform::{Actor, App, Error, Result};
use acta_rules::agent::text::{cut, trim};
use acta_rules::i18n::Text;
use acta_rules::permissions::Ability;
use http::{HeaderMap, HeaderValue, header};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Read,
    Write,
}

/// As JSON in the answer of an upload, with the names the browser knows.
#[derive(Clone, Debug, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub id: String,
    /// Every document belongs to a project; entry attachments also to an entry.
    pub project_id: Option<String>,
    pub entry_id: Option<String>,
    pub org_id: String,
    pub user_id: String,
    pub filename: String,
    pub mime_type: String,
    pub size: i32,
    pub created_at: i64,
}

pub(crate) const DOCUMENT: &str =
    "d.id, d.project_id, d.entry_id, d.org_id, d.user_id, d.filename, d.mime_type, d.size, d.created_at";

/// Documents a person may see (docu/feat/collaboration D4): organisation admins
/// all of the organisation; others project documents, their own and those on
/// their own entries. `$1` the organisation, `$2` may read all, `$3` the
/// person; needs `documents d left join time_entries e`.
pub(crate) const VISIBLE_DOCUMENTS: &str =
    "d.org_id = $1 and ($2 or d.entry_id is null or e.user_id = $3 or d.user_id = $3)";

#[derive(Clone, Debug, FromRow)]
pub struct Screenshot {
    pub id: String,
    pub user_id: String,
    pub org_id: String,
    pub project_id: Option<String>,
    pub captured_at: i64,
    pub width: i32,
    pub height: i32,
    pub size: i32,
}

fn refused() -> Error {
    Error::forbidden(Text::NONE)
}

pub async fn document_for(app: &App, id: &str, user: &Actor, mode: Mode) -> Result<Document> {
    #[derive(FromRow)]
    struct Row {
        #[sqlx(flatten)]
        doc: Document,
        entry_user_id: Option<String>,
    }
    let sql = format!(
        "select {DOCUMENT}, e.user_id as entry_user_id
         from documents d left join time_entries e on e.id = d.entry_id where d.id = $1"
    );
    let row: Option<Row> = db::query_as(AssertSqlSafe(sql)).bind(id).fetch_optional(&app.db).await?;
    let Row { doc, entry_user_id } = row.ok_or_else(|| Error::not_found(Text::NONE))?;
    if user.org_id.as_ref() != Some(&doc.org_id) {
        return Err(refused());
    }
    let uploaded = doc.user_id == user.id;
    let own_entry = entry_user_id.as_ref() == Some(&user.id);
    let allowed = uploaded
        || own_entry
        || match (mode, &doc.entry_id) {
            (Mode::Read, None) => true,
            (Mode::Read, Some(_)) => user.can(Ability::EntriesReadAll),
            (Mode::Write, None) => user.can(Ability::ProjectsManage),
            (Mode::Write, Some(_)) => user.can(Ability::EntriesEditAny),
        };
    if allowed { Ok(doc) } else { Err(refused()) }
}

/// Where a new document goes.
#[derive(Clone, Debug)]
pub struct Target {
    pub entry_id: Option<String>,
    pub project_id: String,
}

/// An entry the person may change, or a project of their organisation.
pub async fn document_target(
    app: &App,
    user: &Actor,
    entry_id: Option<&str>,
    project_id: Option<&str>,
) -> Result<Target> {
    let forbidden = || Error::forbidden(Text::same("Forbidden"));
    // The page shows this text also for what is not there.
    let missing = || Error::not_found(Text::same("Forbidden"));
    let org_id = user.org_id.as_deref().ok_or_else(forbidden)?;
    if let Some(entry_id) = entry_id {
        let row: Option<(String, String, String)> = db::query_as(
            "select e.user_id, e.project_id, p.org_id from time_entries e join projects p on p.id = e.project_id
             where e.id = $1",
        )
        .bind(entry_id)
        .fetch_optional(&app.db)
        .await?;
        let (user_id, project_id, entry_org) = row.ok_or_else(missing)?;
        if entry_org != org_id || (user_id != user.id && !user.can(Ability::EntriesEditAny)) {
            return Err(forbidden());
        }
        return Ok(Target { entry_id: Some(entry_id.to_owned()), project_id });
    }
    let project_id = project_id.ok_or_else(|| {
        Error::invalid(Text::new("entryId oder projectId fehlt", "entryId or projectId is missing"))
    })?;
    let row: Option<(String,)> = db::query_as("select org_id from projects where id = $1")
        .bind(project_id)
        .fetch_optional(&app.db)
        .await?;
    let (project_org,) = row.ok_or_else(missing)?;
    if project_org != org_id || !user.can(Ability::ProjectsRead) {
        return Err(forbidden());
    }
    Ok(Target { entry_id: None, project_id: project_id.to_owned() })
}

/// A file name safe to store and to put into a header.
pub fn clean_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base.chars().filter(|c| !c.is_ascii_control() && *c != '"').collect();
    match trim(&cleaned) {
        "" => "datei".to_owned(),
        name => cut(name, 200).to_owned(),
    }
}

/// A plausible media type, or the generic binary type.
pub fn clean_mime_type(mime_type: &str) -> String {
    let value = mime_type.split(';').next().map(|v| trim(v).to_lowercase()).unwrap_or_default();
    let token = |s: &str| {
        !s.is_empty()
            && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".+-".contains(&b))
    };
    match value.split_once('/') {
        Some((kind, sub)) if token(kind) && token(sub) => value,
        _ => "application/octet-stream".to_owned(),
    }
}

/// Types shown inline; everything else downloads (plan E10).
const INLINE_TYPES: [&str; 9] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/avif",
    "application/pdf",
    "text/plain",
    "text/markdown",
    "text/csv",
];

/// Headers for a stored document: uploaded HTML or SVG must never run as a page
/// of this origin (D5). Text is always served as plain text. `download` forces
/// a download even for previewable types.
pub fn download_headers(filename: &str, mime_type: &str, size: u64, download: bool) -> Result<HeaderMap> {
    let inline = INLINE_TYPES.contains(&mime_type);
    let content_type = match mime_type {
        t if t.starts_with("text/") => "text/plain; charset=utf-8",
        t if inline => t,
        _ => "application/octet-stream",
    };
    let disposition = if inline && !download { "inline" } else { "attachment" };
    let name = encode_uri_component(filename);
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_str(content_type)?);
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("{disposition}; filename=\"{name}\"; filename*=UTF-8''{name}"))?,
    );
    headers.insert(header::CONTENT_LENGTH, size.into());
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
    // Browsers refuse to render PDFs in a sandboxed document; their viewer is
    // isolated anyway. Everything else gets the sandbox.
    if content_type != "application/pdf" {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "sandbox; default-src 'none'; img-src 'self'; style-src 'unsafe-inline'",
            ),
        );
    }
    Ok(headers)
}

/// `encodeURIComponent`.
fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b.into());
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Refuses while the organisation has screenshots switched off.
pub async fn require_screenshots(app: &App, org_id: &str) -> Result<()> {
    let row: Option<(bool,)> = db::query_as("select screenshots_enabled from organizations where id = $1")
        .bind(org_id)
        .fetch_optional(&app.db)
        .await?;
    match row {
        Some((true,)) => Ok(()),
        _ => Err(Error::forbidden(Text::same("Screenshots disabled"))),
    }
}

/// A screenshot is its owner's; admins may see and delete those of others.
pub async fn screenshot_for(app: &App, id: &str, user: &Actor, mode: Mode) -> Result<Screenshot> {
    let row: Option<Screenshot> = db::query_as(
        "select id, user_id, org_id, project_id, captured_at, width, height, size from screenshots where id = $1",
    )
    .bind(id)
    .fetch_optional(&app.db)
    .await?;
    let row = row.ok_or_else(|| Error::not_found(Text::NONE))?;
    let others = match mode {
        Mode::Read => Ability::EntriesReadAll,
        Mode::Write => Ability::EntriesDeleteAny,
    };
    if user.org_id.as_ref() == Some(&row.org_id) && (row.user_id == user.id || user.can(others)) {
        Ok(row)
    } else {
        Err(refused())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_types_from_outside() {
        for (name, clean) in [
            ("..\\..\\a/b/Übersicht 1.pdf", "Übersicht 1.pdf"),
            ("a\"b\r\nX-Evil: 1.txt", "abX-Evil: 1.txt"),
            (" \u{feff}x ", "x"),
            ("dir/", "datei"),
            ("", "datei"),
        ] {
            assert_eq!(clean_filename(name), clean);
        }
        assert_eq!(clean_filename(&"ü".repeat(300)).chars().count(), 200);
        for (from, to) in [
            ("Image/PNG; charset=x", "image/png"),
            ("image/svg+xml", "image/svg+xml"),
            ("text/html\r\nx: y", "application/octet-stream"),
            ("text", "application/octet-stream"),
            ("a/b/c", "application/octet-stream"),
            ("", "application/octet-stream"),
        ] {
            assert_eq!(clean_mime_type(from), to, "{from:?}");
        }
    }

    #[test]
    fn nothing_uploaded_runs_as_a_page() {
        let headers = |name, mime, download| {
            let h = download_headers(name, mime, 3, download).unwrap();
            let text = |n: &str| h.get(n).map(|v| v.to_str().unwrap().to_owned()).unwrap_or_default();
            (text("content-type"), text("content-disposition"), text("content-security-policy"))
        };
        let (kind, disposition, policy) = headers("böse 'x'.html", "text/html", false);
        assert_eq!(kind, "text/plain; charset=utf-8");
        assert_eq!(
            disposition,
            "attachment; filename=\"b%C3%B6se%20'x'.html\"; filename*=UTF-8''b%C3%B6se%20'x'.html"
        );
        assert!(policy.starts_with("sandbox;"));
        assert_eq!(headers("x", "image/svg+xml", false).0, "application/octet-stream");
        let (kind, disposition, policy) = headers("x.pdf", "application/pdf", false);
        assert_eq!((kind.as_str(), policy.as_str()), ("application/pdf", ""));
        assert!(disposition.starts_with("inline;"));
        assert!(headers("x.pdf", "application/pdf", true).1.starts_with("attachment;"));
    }
}
