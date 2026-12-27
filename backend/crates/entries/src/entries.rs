//! What a person does with time entries in the app: the rights, the
//! organisation, the owner's notification and the budget alert around the
//! entry store.

use acta_platform::db::{self, Executor};
use acta_platform::events::UserEvent;
use acta_platform::notifications::{NotifyOptions, notify};
use acta_platform::storage::document_key;
use acta_platform::{Actor, App, Error, Kind, Result, now_ms};
use acta_rules::agent::AgentReason;
use acta_rules::i18n::Text;
use acta_rules::notifications::NotificationType;
use acta_rules::permissions::Ability;
use futures::future::join_all;
use serde_json::json;

use crate::budget_alerts::check_budget;
use crate::entries_query::{
    Dimension, EntryFilter, ListedEntry, SummaryRow, load_org_entries, summarize_entries,
};
use crate::entry_history::{
    HistoryRow, RevertResult, assert_history_visible, entry_history, may_revert, move_documents,
    revert_operation,
};
use crate::entry_store::{
    EntryPatch, NewEntry, UpdateOptions, Writer, create_entries, delete_entries, lock_entry, publish_entries,
    update_entry,
};
use crate::master_data::remove_document_files;
use crate::rule;

/// At most a little more than a month view (six weeks) per request.
const MAX_RANGE_MS: i64 = 43 * 24 * 60 * 60 * 1000;

fn forbidden() -> Error {
    Error::forbidden(Text::same("Forbidden"))
}

fn not_found() -> Error {
    Error::not_found(Text::same("Not found"))
}

/// No organisation, no projects: platform admins without one are refused too.
pub async fn assert_project_in_org(db: impl Executor<'_>, project_id: &str, me: &Actor) -> Result<()> {
    let row: Option<(i32,)> = db::query_as("select 1 from projects where id = $1 and org_id = $2")
        .bind(project_id)
        .bind(&me.org_id)
        .fetch_optional(db)
        .await?;
    row.map(|_| ()).ok_or_else(forbidden)
}

/// The activity of an entry or of the timer, `None` for none.
pub async fn assert_activity_in_org(
    db: impl Executor<'_>,
    activity_id: Option<&str>,
    me: &Actor,
) -> Result<()> {
    let Some(id) = activity_id else { return Ok(()) };
    let row: Option<(i32,)> = db::query_as("select 1 from activities where id = $1 and org_id = $2")
        .bind(id)
        .bind(&me.org_id)
        .fetch_optional(db)
        .await?;
    row.map(|_| ()).ok_or_else(|| {
        Error::forbidden(Text::new(
            "Diese Tätigkeit gibt es in dieser Organisation nicht.",
            "This activity does not exist in this organisation.",
        ))
    })
}

fn negative_duration() -> Error {
    Error::invalid(Text::new("Die Dauer darf nicht negativ sein.", "The duration cannot be negative."))
}

/// What the checks around a change need of an entry.
struct Owned {
    user_id: String,
    project_id: String,
    started_at: i64,
    project_title: String,
}

/// Entries of other organisations do not exist for this person (O5).
async fn require_entry(app: &App, id: &str, me: &Actor, own: Option<Ability>, any: Ability) -> Result<Owned> {
    let row: Option<(String, String, i64, String)> = db::query_as(
        "select e.user_id, e.project_id, e.started_at, p.title
         from time_entries e join projects p on p.id = e.project_id
         where e.id = $1 and p.org_id = $2",
    )
    .bind(id)
    .bind(&me.org_id)
    .fetch_optional(&app.db)
    .await?;
    let (user_id, project_id, started_at, project_title) = row.ok_or_else(not_found)?;
    let allowed = me.can(any) || user_id == me.id && own.is_none_or(|own| me.can(own));
    if !allowed {
        return Err(forbidden());
    }
    Ok(Owned { user_id, project_id, started_at, project_title })
}

/// An admin changed someone else's entry: the owner should know (N3).
async fn notify_owner(app: &App, entry: &Owned, me: &Actor, r#type: NotificationType) -> Result<()> {
    if entry.user_id == me.id {
        return Ok(());
    }
    let data = json!({
        "admin": format!("{} {}", me.first_name, me.last_name),
        "date": entry.started_at,
        "project": entry.project_title,
    });
    let options =
        NotifyOptions { org_id: me.org_id.as_deref(), link: Some("/time"), ..NotifyOptions::default() };
    notify(app, std::slice::from_ref(&entry.user_id), r#type, data, options).await?;
    Ok(())
}

/// The person's own entries that start in `from..to`: the calendar's week and
/// month (specs/009), today on the dashboard.
pub async fn list(app: &App, me: &Actor, from: i64, to: i64) -> Result<Vec<ListedEntry>> {
    if to <= from || to.saturating_sub(from) > MAX_RANGE_MS {
        return Err(Error::invalid(Text::same("Invalid range")));
    }
    let filter = EntryFilter { from: Some(from), to: Some(to), mine: true, ..EntryFilter::default() };
    load_org_entries(&app.db, me, filter, None).await
}

/// The entries of one project for its page, all-time.
pub struct ProjectEntries {
    /// The newest first.
    pub entries: Vec<ListedEntry>,
    /// One row per person, over all entries the caller may see.
    pub people: Vec<SummaryRow>,
    /// Of all people, for the budget.
    pub spent_sec: i64,
}

pub async fn of_project(app: &App, me: &Actor, id: &str, limit: Option<i64>) -> Result<ProjectEntries> {
    if me.org_id.is_none() {
        return Err(forbidden());
    }
    assert_project_in_org(&app.db, id, me).await.map_err(|e| match e.kind() {
        Some(Kind::Forbidden) => Error::not_found(Text::new("Projekt nicht gefunden", "Project not found")),
        _ => e,
    })?;
    let filter = EntryFilter { project_id: Some(id), ..EntryFilter::default() };
    let spent = async {
        let sql = "select coalesce(sum(duration_sec), 0) from time_entries where project_id = $1";
        Ok(db::query_scalar(sql).bind(id).fetch_one(&app.db).await?)
    };
    let (entries, people, spent_sec) = tokio::try_join!(
        load_org_entries(&app.db, me, filter, Some(limit.unwrap_or(i64::MAX))),
        summarize_entries(&app.db, &app.zone, me, filter, &[Dimension::Person]),
        spent,
    )?;
    Ok(ProjectEntries { entries, people, spent_sec })
}

pub struct Booking {
    /// Of the client, so that sending again books once.
    pub id: Option<String>,
    pub project_id: String,
    pub activity_id: Option<String>,
    /// Default: now.
    pub started_at: Option<i64>,
    pub duration_sec: i32,
    pub description: String,
    pub billable: bool,
}

/// Returns the entry's id.
pub async fn create(app: &App, me: &Actor, new: Booking) -> Result<String> {
    if !me.can(Ability::EntriesCreate) {
        return Err(forbidden());
    }
    if new.duration_sec < 0 {
        return Err(negative_duration());
    }
    assert_project_in_org(&app.db, &new.project_id, me).await?;
    assert_activity_in_org(&app.db, new.activity_id.as_deref(), me).await?;
    let project_id = new.project_id.clone();
    let entry = NewEntry {
        id: new.id,
        user_id: me.id.clone(),
        project_id: new.project_id,
        activity_id: new.activity_id,
        started_at: new.started_at.unwrap_or_else(now_ms),
        duration_sec: new.duration_sec,
        description: new.description,
        billable: new.billable,
        transferred: false,
    };
    let mut tx = app.db.begin().await?;
    let mut done = create_entries(&mut tx, vec![entry], &Writer::app(&me.id), None).await?;
    tx.commit().await?;
    let id = match done.skipped.pop() {
        None => done
            .entries
            .pop()
            .map(|e| e.id)
            .ok_or_else(|| Error::fault("an entry neither booked nor skipped"))?,
        // Sent again it is a success; somebody else's id is a conflict.
        Some(id) => {
            let owner: Option<(String,)> = db::query_as("select user_id from time_entries where id = $1")
                .bind(&id)
                .fetch_optional(&app.db)
                .await?;
            if owner.is_none_or(|(owner,)| owner != me.id) {
                return Err(Error::conflict(Text::same("Entry ID already in use")));
            }
            id
        }
    };
    check_budget(app, &project_id).await?;
    Ok(id)
}

/// `version` is the one the client read (specs/013); a stale one is a conflict.
pub async fn update(app: &App, me: &Actor, id: &str, patch: EntryPatch, version: Option<i32>) -> Result<()> {
    let entry = require_entry(app, id, me, None, Ability::EntriesEditAny).await?;
    if let Some(project_id) = &patch.project_id {
        assert_project_in_org(&app.db, project_id, me).await?;
    }
    let mut tx = app.db.begin().await?;
    let current = lock_entry(&mut tx, id).await?.ok_or_else(not_found)?;
    // Only what changes: the app sends every field along, and an entry from
    // before these checks stays editable.
    if patch.duration_sec.is_some_and(|sec| sec < 0 && sec != current.duration_sec) {
        return Err(negative_duration());
    }
    if let Some(activity_id) = patch.activity_id.as_ref().filter(|a| **a != current.activity_id) {
        assert_activity_in_org(&mut *tx, activity_id.as_deref(), me).await?;
    }
    let options =
        UpdateOptions { expected_version: version, current: Some(current), ..UpdateOptions::default() };
    let done = update_entry(&mut tx, id, &patch, &Writer::app(&me.id), options).await;
    done.map_err(|e| match rule(&e) {
        Some(r) if r.reason == AgentReason::Stale => Error::conflict(r.message.clone()),
        _ => e,
    })?;
    if let Some(project_id) = patch.project_id.as_deref().filter(|id| *id != entry.project_id) {
        move_documents(&mut tx, id, project_id).await?;
    }
    tx.commit().await?;
    notify_owner(app, &entry, me, NotificationType::EntryChangedByAdmin).await?;
    check_budget(app, patch.project_id.as_deref().unwrap_or(&entry.project_id)).await
}

pub async fn delete(app: &App, me: &Actor, id: &str) -> Result<()> {
    let entry =
        require_entry(app, id, me, Some(Ability::EntriesDeleteOwn), Ability::EntriesDeleteAny).await?;
    // Document rows go with the entry (FK cascade); their files are removed here.
    let documents: Vec<String> =
        db::query_scalar("select id from documents where entry_id = $1").bind(id).fetch_all(&app.db).await?;
    let mut tx = app.db.begin().await?;
    delete_entries(&mut tx, &[id.to_owned()], &Writer::app(&me.id), None).await?;
    tx.commit().await?;
    // A file that stays behind is only garbage.
    join_all(documents.iter().map(async |id| app.storage.delete(&document_key(id)).await)).await;
    notify_owner(app, &entry, me, NotificationType::EntryDeletedByAdmin).await
}

/// The changes of one entry, newest first.
pub async fn history(app: &App, me: &Actor, id: &str) -> Result<Vec<HistoryRow>> {
    if assert_history_visible(&app.db, id, me).await? {
        return entry_history(&app.db, id, me).await;
    }
    // An entry from before the change log has no history yet.
    match require_entry(app, id, me, None, Ability::EntriesEditAny).await {
        Ok(_) => Ok(vec![]),
        Err(_) => Err(not_found()),
    }
}

/// Takes back one agent operation (R11); the conflict names the entries that
/// changed since.
pub async fn revert(app: &App, me: &Actor, operation_id: &str) -> Result<RevertResult> {
    let mut tx = app.db.begin().await?;
    let done = revert_operation(
        &mut tx,
        operation_id,
        &Writer::app(&me.id),
        |rows, timer| {
            let may = match (rows, timer) {
                // An agent's timer start books nothing: only the person takes it back.
                ([], timer) => {
                    timer.is_some_and(|t| t.user_id == me.id && Some(&t.org_id) == me.org_id.as_ref())
                }
                (rows, _) => may_revert(me, &rows.iter().collect::<Vec<_>>()),
            };
            if may { Ok(()) } else { Err(not_found()) }
        },
        |_, _| Ok(()),
    )
    .await
    .map_err(|e| match rule(&e) {
        Some(r) => refusal_of_revert(r),
        None => e,
    })?;
    tx.commit().await?;
    remove_document_files(app, &done.documents).await;
    publish_entries(&app.events, &done.user_ids).await;
    if done.timer {
        app.events.publish(&me.id, UserEvent::Timer).await;
    }
    Ok(done)
}

fn refusal_of_revert(r: &acta_rules::agent::AgentRuleError) -> Error {
    match r.reason {
        AgentReason::NotFound => not_found(),
        AgentReason::ChangedSince => {
            let ids = r.detail.get("entries").and_then(|v| v.as_array()).into_iter().flatten();
            let ids: Vec<&str> = ids.filter_map(|v| v.as_str()).collect();
            Error::new(Kind::Conflict, Text::fixed(format!("changed_since:{}", ids.join(","))))
        }
        _ => Error::conflict(r.message.clone()),
    }
}
