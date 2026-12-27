//! The one write path for time entries (specs/013 R6). Every create, update
//! and delete — from the app, the timer or an agent — runs here inside the
//! caller's transaction: it takes the person's advisory lock, bumps the
//! entry's version, sets or clears `agent_via` and appends one
//! `entry_changes` row per entry. With the lock, two writes for one person
//! never overlap, so per person the change sequence is commit order — the
//! change feed relies on it. Writing `time_entries` anywhere else makes the
//! feed lie.

use acta_platform::db::{self, Connection, Executor, FromRow};
use acta_platform::events::{Events, UserEvent};
use acta_platform::ids::new_id;
use acta_platform::zone::Midnight;
use acta_platform::{Result, now_ms};
use acta_rules::agent::AgentReason;
use acta_rules::i18n::Text;
use serde::{Deserialize, Deserializer, Serialize};

use crate::broken;

/// Columns by name: a prepared `select *` breaks in the running release when a
/// migration adds a column. Without a table for `returning`.
macro_rules! entry_columns {
    () => {
        "id, user_id, project_id, activity_id, date, started_at, duration_sec, description, billable, transferred,
         version, agent_via"
    };
    ($t:literal) => {
        concat!(
            $t,
            ".id, ",
            $t,
            ".user_id, ",
            $t,
            ".project_id, ",
            $t,
            ".activity_id, ",
            $t,
            ".date, ",
            $t,
            ".started_at, ",
            $t,
            ".duration_sec, ",
            $t,
            ".description, ",
            $t,
            ".billable, ",
            $t,
            ".transferred, ",
            $t,
            ".version, ",
            $t,
            ".agent_via"
        )
    };
}
pub(crate) use entry_columns;

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct EntryRow {
    pub id: String,
    pub user_id: String,
    pub project_id: String,
    pub activity_id: Option<String>,
    /// The instant of its start, not midnight (specs/009).
    pub date: Midnight,
    pub started_at: i64,
    pub duration_sec: i32,
    pub description: String,
    pub billable: bool,
    pub transferred: bool,
    pub version: i32,
    pub agent_via: Option<String>,
}

/// Entry fields kept before and after a change (specs/013 data-model), with the
/// names of the JSON in `entry_changes`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntrySnapshot {
    pub project_id: String,
    pub activity_id: Option<String>,
    pub started_at: i64,
    pub duration_sec: i32,
    pub description: String,
    pub billable: bool,
    pub transferred: bool,
    pub version: i32,
    /// Who wrote the text (`time_entries.agent_via`); the outer `None` in rows
    /// before 2026-12-08, which do not say.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub agent_via: Option<Option<String>>,
}

fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(d).map(Some)
}

pub fn snapshot_of(row: &EntryRow) -> EntrySnapshot {
    EntrySnapshot {
        project_id: row.project_id.clone(),
        activity_id: row.activity_id.clone(),
        started_at: row.started_at,
        duration_sec: row.duration_sec,
        description: row.description.clone(),
        billable: row.billable,
        transferred: row.transferred,
        version: row.version,
        agent_via: Some(row.agent_via.clone()),
    }
}

/// Who writes and how (`Actor` in the old backend; here that is the signed-in
/// person): `app`, `timer` or `mcp/<client>` with the key.
#[derive(Clone, Debug, Default)]
pub struct Writer {
    pub user_id: Option<String>,
    pub via: String,
    pub key_id: Option<String>,
    /// The operation this write takes back (undo).
    pub revert_of: Option<String>,
}

impl Writer {
    pub fn new(user_id: Option<&str>, via: &str) -> Self {
        Self { user_id: user_id.map(str::to_owned), via: via.to_owned(), ..Self::default() }
    }

    /// The person in the app.
    pub fn app(user_id: &str) -> Self {
        Self::new(Some(user_id), "app")
    }

    pub fn timer(user_id: &str) -> Self {
        Self::new(Some(user_id), "timer")
    }

    /// `agent_via` of what this writes: the agent's client, or none.
    pub fn agent_via(&self) -> Option<&str> {
        is_agent_via(&self.via).then_some(self.via.as_str())
    }
}

pub fn is_agent_via(via: &str) -> bool {
    via.starts_with("mcp/")
}

#[derive(Clone, Debug)]
pub struct NewEntry {
    /// Default: a new one.
    pub id: Option<String>,
    pub user_id: String,
    pub project_id: String,
    pub activity_id: Option<String>,
    pub started_at: i64,
    pub duration_sec: i32,
    pub description: String,
    pub billable: bool,
    pub transferred: bool,
}

/// `None` leaves a field as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntryPatch {
    pub project_id: Option<String>,
    pub activity_id: Option<Option<String>>,
    pub started_at: Option<i64>,
    pub duration_sec: Option<i32>,
    pub description: Option<String>,
    pub billable: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct Created {
    pub operation_id: String,
    /// By start.
    pub entries: Vec<EntryRow>,
    /// Ids that existed already.
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Updated {
    pub operation_id: String,
    pub entry: EntryRow,
    pub before: EntryRow,
}

#[derive(Clone, Debug)]
pub struct Deleted {
    pub operation_id: String,
    pub entries: Vec<EntryRow>,
}

#[derive(Debug, Default)]
pub struct UpdateOptions<'a> {
    /// Refuses a stale write.
    pub expected_version: Option<i32>,
    pub operation_id: Option<&'a str>,
    /// The entry from [`lock_entry`]; else it is locked here.
    pub current: Option<EntryRow>,
    /// Who wrote the restored text (undo); else follows the writer.
    pub agent_via: Option<Option<&'a str>>,
}

fn operation(id: Option<&str>) -> String {
    id.map_or_else(|| new_id("op"), str::to_owned)
}

/// Serialises the entry writes of one person across replicas (R6).
pub async fn lock_persons(tx: &mut Connection, user_ids: impl IntoIterator<Item = &str>) -> Result<()> {
    let mut keys: Vec<String> = user_ids.into_iter().map(|id| format!("entries:{id}")).collect();
    // Sorted, so two writes for the same two people cannot deadlock; the
    // locks are taken in the order of the list.
    keys.sort_unstable();
    keys.dedup();
    db::lock(tx, &keys).await
}

/// The change rows of what one statement wrote, by start; in the same
/// transaction, so neither exists without the other.
async fn log(
    tx: &mut Connection,
    operation_id: &str,
    writer: &Writer,
    kind: &str,
    rows: &[EntryRow],
    before: impl Fn(&EntryRow) -> Option<EntrySnapshot>,
    after: impl Fn(&EntryRow) -> Option<EntrySnapshot>,
) -> Result<()> {
    let json = |snapshot: Option<EntrySnapshot>| snapshot.map(|s| serde_json::to_string(&s)).transpose();
    db::query(
        "insert into entry_changes (op_id, at, actor_id, via, key_id, revert_of,
                                    entry_id, user_id, org_id, kind, before, after)
         select $1, $2, $3, $4, $5, $6, e.id, e.user_id, p.org_id, $7, e.before::jsonb, e.after::jsonb
         from unnest($8::text[], $9::text[], $10::text[], $11::text[], $12::text[]) with ordinality
                e (id, user_id, project_id, before, after, place)
              join projects p on p.id = e.project_id
         order by e.place",
    )
    .bind(operation_id)
    .bind(now_ms())
    .bind(&writer.user_id)
    .bind(&writer.via)
    .bind(&writer.key_id)
    .bind(&writer.revert_of)
    .bind(kind)
    .bind(rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.user_id.as_str()).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.project_id.as_str()).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| json(before(r))).collect::<Result<Vec<_>, _>>()?)
    .bind(rows.iter().map(|r| json(after(r))).collect::<Result<Vec<_>, _>>()?)
    .execute(tx)
    .await?;
    Ok(())
}

fn by_start(mut rows: Vec<EntryRow>) -> Vec<EntryRow> {
    rows.sort_unstable_by(|a, b| (a.started_at, &a.id).cmp(&(b.started_at, &b.id)));
    rows
}

/// Inserts entries. An id that already exists is skipped (a client retrying
/// with its own id); `skipped` lists them so the caller can tell a retry from
/// a conflict.
pub async fn create_entries(
    tx: &mut Connection,
    rows: Vec<NewEntry>,
    writer: &Writer,
    operation_id: Option<&str>,
) -> Result<Created> {
    let operation_id = operation(operation_id);
    if rows.is_empty() {
        return Ok(Created { operation_id, entries: vec![], skipped: vec![] });
    }
    lock_persons(tx, rows.iter().map(|r| r.user_id.as_str())).await?;
    let ids: Vec<String> = rows.iter().map(|r| r.id.clone().unwrap_or_else(|| new_id("e"))).collect();
    let entries = db::query_as(concat!(
        "insert into time_entries (id, user_id, project_id, activity_id, date, started_at, duration_sec,
                                   description, billable, transferred, version, agent_via)
         select r.*, 1, $11
         from unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::timestamptz[], $6::bigint[],
                     $7::int[], $8::text[], $9::bool[], $10::bool[]) r
         where true
         on conflict do nothing
         returning ",
        entry_columns!()
    ))
    .bind(&ids)
    .bind(rows.iter().map(|r| r.user_id.as_str()).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.project_id.as_str()).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.activity_id.as_deref()).collect::<Vec<_>>())
    // An entry's date is the instant of its start (specs/009).
    .bind(rows.iter().map(|r| Midnight(r.started_at)).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.started_at).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.duration_sec).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.description.as_str()).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.billable).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.transferred).collect::<Vec<_>>())
    .bind(writer.agent_via())
    .fetch_all(&mut *tx)
    .await?;
    let entries = by_start(entries);
    log(tx, &operation_id, writer, "created", &entries, |_| None, |e| Some(snapshot_of(e))).await?;
    let skipped = ids.into_iter().filter(|id| !entries.iter().any(|e| e.id == *id)).collect();
    Ok(Created { operation_id, entries, skipped })
}

/// Reads an entry under its person's lock.
pub async fn lock_entry(tx: &mut Connection, id: &str) -> Result<Option<EntryRow>> {
    let person: Option<String> = db::query_scalar("select user_id from time_entries where id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    lock_persons(tx, person.as_deref()).await?;
    // A statement of its own: it sees what the one we waited for has written.
    Ok(db::query_as(concat!(
        "select ",
        entry_columns!("e"),
        " from time_entries e where e.id = $1 for update"
    ))
    .bind(id)
    .fetch_optional(tx)
    .await?)
}

/// Changes one entry. `expected_version` refuses a stale write (`stale`); a
/// missing entry is `not_found`. Moving the start moves the day (specs/009).
pub async fn update_entry(
    tx: &mut Connection,
    id: &str,
    patch: &EntryPatch,
    writer: &Writer,
    options: UpdateOptions<'_>,
) -> Result<Updated> {
    let operation_id = operation(options.operation_id);
    let before = match options.current {
        Some(row) => row,
        None => lock_entry(tx, id).await?.ok_or_else(|| {
            broken(AgentReason::NotFound, Text::new("Eintrag nicht gefunden.", "Entry not found."))
        })?,
    };
    if options.expected_version.is_some_and(|v| v != before.version) {
        return Err(broken(
            AgentReason::Stale,
            Text::new("Der Eintrag wurde inzwischen geändert.", "The entry has changed in the meantime."),
        )
        .with("version", before.version)
        .into());
    }
    let entry: EntryRow = db::query_as(concat!(
        "update time_entries as t set
           project_id = coalesce($2, t.project_id),
           activity_id = case when $3 then $4 else t.activity_id end,
           date = coalesce($5, t.date),
           started_at = coalesce($6, t.started_at),
           duration_sec = coalesce($7, t.duration_sec),
           description = coalesce($8, t.description),
           billable = coalesce($9, t.billable),
           version = t.version + 1,
           agent_via = $10
         where t.id = $1
         returning ",
        entry_columns!()
    ))
    .bind(id)
    .bind(&patch.project_id)
    .bind(patch.activity_id.is_some())
    .bind(patch.activity_id.as_ref().and_then(Option::as_deref))
    .bind(patch.started_at.map(Midnight))
    .bind(patch.started_at)
    .bind(patch.duration_sec)
    .bind(&patch.description)
    .bind(patch.billable)
    .bind(options.agent_via.unwrap_or_else(|| writer.agent_via()))
    .fetch_one(&mut *tx)
    .await?;
    let (was, is) = (|_: &EntryRow| Some(snapshot_of(&before)), |e: &EntryRow| Some(snapshot_of(e)));
    log(tx, &operation_id, writer, "updated", std::slice::from_ref(&entry), was, is).await?;
    Ok(Updated { operation_id, entry, before })
}

/// Deletes entries; their change rows keep them as they were (tombstones).
pub async fn delete_entries(
    tx: &mut Connection,
    ids: &[String],
    writer: &Writer,
    operation_id: Option<&str>,
) -> Result<Deleted> {
    let operation_id = operation(operation_id);
    if ids.is_empty() {
        return Ok(Deleted { operation_id, entries: vec![] });
    }
    let persons: Vec<String> =
        db::query_scalar("select distinct user_id from time_entries where id = any($1)")
            .bind(ids)
            .fetch_all(&mut *tx)
            .await?;
    lock_persons(tx, persons.iter().map(String::as_str)).await?;
    let entries =
        db::query_as(concat!("delete from time_entries where id = any($1) returning ", entry_columns!()))
            .bind(ids)
            .fetch_all(&mut *tx)
            .await?;
    let entries = by_start(entries);
    log(tx, &operation_id, writer, "deleted", &entries, |e| Some(snapshot_of(e)), |_| None).await?;
    Ok(Deleted { operation_id, entries })
}

/// Tells the person's open tabs and devices that entries changed (R12).
pub async fn publish_entries(events: &Events, user_ids: &[String]) {
    events.publish_all(user_ids, UserEvent::Entries).await;
}

/// An entry, scoped to the organisation through its project.
pub async fn entry_in_org(db: impl Executor<'_>, id: &str, org_id: &str) -> Result<Option<EntryRow>> {
    Ok(db::query_as(concat!(
        "select ",
        entry_columns!("e"),
        " from time_entries e join projects p on p.id = e.project_id where e.id = $1 and p.org_id = $2"
    ))
    .bind(id)
    .bind(org_id)
    .fetch_optional(db)
    .await?)
}
