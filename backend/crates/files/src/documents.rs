//! Documents at entries and projects (the upload included).

use acta_platform::db::{self, AssertSqlSafe, FromRow};
use acta_platform::ids::new_id;
use acta_platform::platform_settings::{UploadPolicy, upload_policy, upload_refusal};
use acta_platform::storage::document_key;
use acta_platform::zone::Midnight;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::agent::text::trim;
use acta_rules::i18n::Text;
use acta_rules::permissions::Ability;
use bytes::Bytes;

use crate::files::{DOCUMENT, Document, Mode, Target, VISIBLE_DOCUMENTS, clean_filename, document_for};

/// Documents of an entry, or those of a project itself, that the person may
/// see (D4).
pub async fn list(
    app: &App,
    user: &Actor,
    entry_id: Option<&str>,
    project_id: Option<&str>,
) -> Result<Vec<Document>> {
    let org_id = user.org()?;
    let (place, id) = match (entry_id, project_id) {
        (Some(id), _) => ("d.entry_id = $4", id),
        (None, Some(id)) => ("d.project_id = $4 and d.entry_id is null", id),
        (None, None) => {
            return Err(Error::invalid(Text::new(
                "entryId oder projectId fehlt",
                "entryId or projectId is missing",
            )));
        }
    };
    let sql = format!(
        "select {DOCUMENT} from documents d left join time_entries e on e.id = d.entry_id
         where {VISIBLE_DOCUMENTS} and {place} order by d.created_at desc, d.id"
    );
    Ok(db::query_as(AssertSqlSafe(sql))
        .bind(org_id)
        .bind(user.can(Ability::EntriesReadAll))
        .bind(&user.id)
        .bind(id)
        .fetch_all(&app.db)
        .await?)
}

/// A document with its project, entry and uploader (D3, D4).
#[derive(Clone, Debug, FromRow)]
pub struct PageDocument {
    #[sqlx(flatten)]
    pub doc: Document,
    pub project_title: Option<String>,
    pub customer_id: Option<String>,
    pub entry_description: Option<String>,
    pub entry_started_at: Option<i64>,
    pub uploader: Option<String>,
    pub mine: bool,
}

/// An own recent entry as a place for a new document.
#[derive(Clone, Debug, FromRow)]
pub struct UploadEntry {
    pub id: String,
    pub project_id: String,
    pub started_at: i64,
    pub description: String,
}

/// What /documents shows.
pub async fn page(app: &App, user: &Actor) -> Result<(Vec<PageDocument>, Vec<UploadEntry>)> {
    const SINCE_MS: i64 = 60 * 24 * 60 * 60 * 1000;
    let Some(org_id) = &user.org_id else { return Ok((Vec::new(), Vec::new())) };
    let sql = format!(
        "select {DOCUMENT}, p.title as project_title, p.customer_id,
                e.description as entry_description, e.started_at as entry_started_at,
                case when u.first_name <> '' then u.first_name || ' ' || u.last_name end as uploader,
                (d.user_id = $3 or e.user_id is not distinct from $3) as mine
         from documents d left join time_entries e on e.id = d.entry_id
           left join projects p on p.id = d.project_id left join users u on u.id = d.user_id
         where {VISIBLE_DOCUMENTS} order by d.created_at desc, d.id"
    );
    let documents = db::query_as(AssertSqlSafe(sql))
        .bind(org_id)
        .bind(user.can(Ability::EntriesReadAll))
        .bind(&user.id)
        .fetch_all(&app.db);
    let entries = db::query_as(
        "select e.id, e.project_id, e.started_at, e.description
         from time_entries e join projects p on p.id = e.project_id
         where e.user_id = $1 and p.org_id = $2 and e.date >= $3
         order by e.started_at desc, e.id limit 100",
    )
    .bind(&user.id)
    .bind(org_id)
    .bind(Midnight(now_ms() - SINCE_MS))
    .fetch_all(&app.db);
    let (documents, entries) = tokio::join!(documents, entries);
    Ok((documents?, entries?))
}

/// A file as it came in.
pub struct NewDocument {
    pub filename: String,
    pub mime_type: String,
    pub data: Bytes,
    /// The API key it came with, if no person attached it.
    pub key_id: Option<String>,
}

/// Stores a new document; `filename` and `mime_type` are clean and the upload
/// rules asked.
pub async fn create(app: &App, user: &Actor, target: Target, new: NewDocument) -> Result<Document> {
    let doc = Document {
        id: new_id("doc"),
        project_id: Some(target.project_id),
        entry_id: target.entry_id,
        org_id: user.org()?.to_owned(),
        user_id: user.id.clone(),
        filename: new.filename,
        mime_type: new.mime_type,
        size: i32::try_from(new.data.len())?,
        created_at: now_ms(),
    };
    app.storage.put(&document_key(&doc.id), new.data, &doc.mime_type).await?;
    db::query(
        "insert into documents (id, project_id, entry_id, org_id, user_id, filename, mime_type, size, created_at,
                                key_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(&doc.id)
    .bind(&doc.project_id)
    .bind(&doc.entry_id)
    .bind(&doc.org_id)
    .bind(&doc.user_id)
    .bind(&doc.filename)
    .bind(&doc.mime_type)
    .bind(doc.size)
    .bind(doc.created_at)
    .bind(new.key_id)
    .execute(&app.db)
    .await?;
    Ok(doc)
}

/// Editing a note is not a new upload: only the size limit applies.
pub async fn update_content(app: &App, user: &Actor, id: &str, content: String) -> Result<()> {
    let doc = document_for(app, id, user, Mode::Write).await?;
    let size = i32::try_from(content.len())?;
    let policy = UploadPolicy { blocked_by: None, quota_bytes: 0, ..upload_policy(app, &doc.org_id).await? };
    if let Some(refusal) = upload_refusal(&policy, size.into()) {
        return Err(Error::invalid(refusal));
    }
    app.storage.put(&document_key(id), content.into(), &doc.mime_type).await?;
    db::query("update documents set size = $2 where id = $1").bind(id).bind(size).execute(&app.db).await?;
    Ok(())
}

pub async fn rename(app: &App, user: &Actor, id: &str, filename: &str) -> Result<()> {
    let filename = trim(filename);
    if filename.is_empty() {
        return Err(Error::invalid(Text::NONE));
    }
    document_for(app, id, user, Mode::Write).await?;
    db::query("update documents set filename = $2 where id = $1")
        .bind(id)
        .bind(clean_filename(filename))
        .execute(&app.db)
        .await?;
    Ok(())
}

pub async fn delete(app: &App, user: &Actor, id: &str) -> Result<()> {
    document_for(app, id, user, Mode::Write).await?;
    db::query("delete from documents where id = $1").bind(id).execute(&app.db).await?;
    app.storage.delete(&document_key(id)).await
}
