//! History and undo of entry changes (specs/013 US5, R11). Every write logs one
//! `entry_changes` row per entry with its state before and after; an operation
//! (`op_id`) can be taken back while every entry it touched is still as it left
//! it. The undo is a new operation with `revert_of`, logged like any write.
//! Deleted entries are never recreated: an operation that deleted one cannot be
//! taken back.

use std::collections::{BTreeSet, HashMap, HashSet};

use acta_platform::db::{self, Connection, Executor, FromRow, Json, Pool};
use acta_platform::events::UserEvent;
use acta_platform::ids::new_id;
use acta_platform::zone::Zone;
use acta_platform::{Actor, App, Error, Result};
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::Text;
use acta_rules::permissions::Ability;
use acta_rules::text;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::agent_timer::{AgentTimerOp, restore_timer, timer_op_of};
use crate::entry_store::{
    EntryPatch, EntryRow, EntrySnapshot, UpdateOptions, Writer, delete_entries, entry_columns, is_agent_via,
    lock_persons, publish_entries, update_entry,
};
use crate::master_data::remove_document_files;
use crate::{Named, broken, rule};

/// `entry_changes.kind` and `master_data_changes.kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Created,
    Updated,
    Deleted,
}

#[derive(Clone, Debug, FromRow)]
pub struct ChangeRow {
    pub seq: i64,
    pub op_id: String,
    pub entry_id: String,
    pub user_id: String,
    pub org_id: String,
    pub kind: Named<ChangeKind>,
    pub at: i64,
    pub actor_id: Option<String>,
    pub via: String,
    pub key_id: Option<String>,
    pub revert_of: Option<String>,
    pub before: Option<Json<EntrySnapshot>>,
    pub after: Option<Json<EntrySnapshot>>,
}

macro_rules! change_columns {
    () => {
        "c.seq, c.op_id, c.entry_id, c.user_id, c.org_id, c.kind, c.at, c.actor_id, c.via, c.key_id, c.revert_of,
         c.before, c.after"
    };
}

/// Whether the fields an undo compares and restores agree; the version always
/// moves on.
fn same_state(row: &EntryRow, snap: Option<&EntrySnapshot>) -> bool {
    snap.is_some_and(|s| {
        row.project_id == s.project_id
            && row.activity_id == s.activity_id
            && row.started_at == s.started_at
            && row.duration_sec == s.duration_sec
            && row.description == s.description
            && row.billable == s.billable
            && row.transferred == s.transferred
    })
}

/// The rows of one operation in the order they were written.
pub async fn operation_rows(db: impl Executor<'_>, op_id: &str) -> Result<Vec<ChangeRow>> {
    rows_of_operations(db, &[op_id.to_owned()]).await
}

async fn rows_of_operations(db: impl Executor<'_>, op_ids: &[String]) -> Result<Vec<ChangeRow>> {
    Ok(db::query_as(concat!(
        "select ",
        change_columns!(),
        " from entry_changes c where c.op_id = any($1) order by c.seq"
    ))
    .bind(op_ids)
    .fetch_all(db)
    .await?)
}

/// First and last row per entry of an operation (it may touch an entry twice),
/// in the order of the first ones.
fn per_entry<'a>(rows: impl IntoIterator<Item = &'a ChangeRow>) -> Vec<(&'a ChangeRow, &'a ChangeRow)> {
    let mut touched: Vec<(&ChangeRow, &ChangeRow)> = vec![];
    for row in rows {
        match touched.iter_mut().find(|(first, _)| first.entry_id == row.entry_id) {
            Some((_, last)) => *last = row,
            None => touched.push((row, row)),
        }
    }
    touched
}

/// The entries of change rows as they are now, and to which of them a person
/// attached something.
struct Current {
    entries: HashMap<String, EntryRow>,
    with_files: HashSet<String>,
}

impl Current {
    async fn load(db: &mut Connection, rows: &[ChangeRow], lock: bool) -> Result<Self> {
        let ids: BTreeSet<&str> = rows.iter().map(|r| r.entry_id.as_str()).collect();
        let ids: Vec<&str> = ids.into_iter().collect();
        let sql = if lock {
            concat!("select ", entry_columns!("e"), " from time_entries e where e.id = any($1) for update")
        } else {
            concat!("select ", entry_columns!("e"), " from time_entries e where e.id = any($1)")
        };
        let entries: Vec<EntryRow> = db::query_as(sql).bind(&ids).fetch_all(&mut *db).await?;
        let with_files: Vec<String> = db::query_scalar(
            "select distinct entry_id from documents where entry_id = any($1) and key_id is null",
        )
        .bind(&ids)
        .fetch_all(db)
        .await?;
        Ok(Self {
            entries: entries.into_iter().map(|e| (e.id.clone(), e)).collect(),
            with_files: with_files.into_iter().collect(),
        })
    }

    /// The entries an undo of these rows would clash with: changed since (or
    /// gone), or created by the operation and given an attachment by a person.
    /// Refused when the operation deleted an entry.
    fn clashes(&self, rows: &[&ChangeRow]) -> Result<Vec<String>, AgentRuleError> {
        if rows.iter().any(|r| r.kind.0 == ChangeKind::Deleted) {
            return Err(broken(
                AgentReason::Invalid,
                Text::new(
                    "Diese Änderung hat Einträge gelöscht; gelöschte Einträge werden nicht wiederhergestellt.",
                    "This change deleted entries; deleted entries are not restored.",
                ),
            ));
        }
        let unchanged = |first: &ChangeRow, last: &ChangeRow| {
            self.entries.get(&first.entry_id).is_some_and(|row| same_state(row, last.after.as_deref()))
                && !(first.kind.0 == ChangeKind::Created && self.with_files.contains(&first.entry_id))
        };
        let touched = per_entry(rows.iter().copied());
        Ok(touched.iter().filter(|(f, l)| !unchanged(f, l)).map(|(f, _)| f.entry_id.clone()).collect())
    }
}

#[derive(Clone, Debug)]
pub struct RevertResult {
    /// `None` when only the timer came back (an agent's start).
    pub operation_id: Option<String>,
    pub entries: Vec<EntryRow>,
    pub removed: Vec<String>,
    /// The documents of the removed entries, whose files the caller removes
    /// after the commit.
    pub documents: Vec<String>,
    pub user_ids: Vec<String>,
    /// The operation was an agent's on the timer: it is back as before.
    pub timer: bool,
}

/// Takes back one operation inside the caller's transaction: removes the
/// entries it created and restores the others to their state before it.
/// `allow` checks who may (an error refuses); `guard` checks each entry and the
/// state it would return to (the agent's window, `transferred`).
pub async fn revert_operation(
    tx: &mut Connection,
    op_id: &str,
    writer: &Writer,
    allow: impl FnOnce(&[ChangeRow], Option<&AgentTimerOp>) -> Result<()>,
    guard: impl Fn(&EntryRow, Option<&EntrySnapshot>) -> Result<()>,
) -> Result<RevertResult> {
    let rows = operation_rows(&mut *tx, op_id).await?;
    let timer = timer_op_of(&mut *tx, op_id).await?;
    if rows.is_empty() && timer.is_none() {
        return Err(broken(
            AgentReason::NotFound,
            Text::new("Diese Änderung gibt es nicht.", "This change does not exist."),
        )
        .with("operationId", op_id)
        .into());
    }
    allow(&rows, timer.as_ref())?;
    // Lock order everywhere: timer row, then the person, then entry rows.
    if let Some(op) = &timer {
        restore_timer(tx, op).await?;
        if rows.is_empty() {
            return Ok(RevertResult {
                operation_id: None,
                entries: vec![],
                removed: vec![],
                documents: vec![],
                user_ids: vec![op.user_id.clone()],
                timer: true,
            });
        }
    }
    let user_ids: BTreeSet<String> = rows.iter().map(|r| r.user_id.clone()).collect();
    lock_persons(tx, user_ids.iter().map(String::as_str)).await?;
    let mut current = Current::load(tx, &rows, true).await?;
    let changed = current.clashes(&rows.iter().collect::<Vec<_>>())?;
    if !changed.is_empty() {
        let message = match changed.len() {
            1 => Text::new("Der Eintrag wurde seitdem geändert.", "The entry has changed since then.")
                .to_owned(),
            n => text!("{n} Einträge wurden seitdem geändert.", "{n} entries have changed since then."),
        };
        return Err(broken(AgentReason::ChangedSince, message).with("entries", changed).into());
    }
    // Per entry how it is and what it returns to; `None` removes it.
    let mut back = vec![];
    for (first, _) in per_entry(&rows) {
        let Some(row) = current.entries.remove(&first.entry_id) else { continue };
        let before = first.before.as_deref();
        if before.is_none() != (first.kind.0 == ChangeKind::Created) {
            return Err(Error::fault("a change row whose state before does not fit its kind"));
        }
        guard(&row, before)?;
        back.push((row, before));
    }

    let operation_id = new_id("op");
    let undo = Writer { revert_of: Some(op_id.to_owned()), ..writer.clone() };
    // A split's parts go first, then the original gets its length back.
    let removed: Vec<String> =
        back.iter().filter(|(_, before)| before.is_none()).map(|(row, _)| row.id.clone()).collect();
    let documents = db::query_scalar("select id from documents where entry_id = any($1)")
        .bind(&removed)
        .fetch_all(&mut *tx)
        .await?;
    delete_entries(tx, &removed, &undo, Some(&operation_id)).await?;
    let mut entries = vec![];
    for (row, before) in back {
        let Some(before) = before else { continue };
        let id = row.id.clone();
        let moved = before.project_id != row.project_id;
        let patch = EntryPatch {
            project_id: Some(before.project_id.clone()),
            activity_id: Some(before.activity_id.clone()),
            started_at: Some(before.started_at),
            duration_sec: Some(before.duration_sec),
            description: Some(before.description.clone()),
            billable: Some(before.billable),
        };
        let options = UpdateOptions {
            operation_id: Some(&operation_id),
            current: Some(row),
            // The text is again whoever's it was before (R10).
            agent_via: Some(before.agent_via.as_ref().and_then(Option::as_deref)),
            expected_version: None,
        };
        entries.push(update_entry(tx, &id, &patch, &undo, options).await?.entry);
        if moved {
            move_documents(tx, &id, &before.project_id).await?;
        }
    }
    Ok(RevertResult {
        operation_id: Some(operation_id),
        entries,
        removed,
        documents,
        user_ids: user_ids.into_iter().collect(),
        timer: timer.is_some(),
    })
}

/// Attachments follow their entry to another project (plan E9).
pub async fn move_documents(tx: &mut Connection, entry_id: &str, project_id: &str) -> Result<()> {
    db::query("update documents set project_id = $2 where entry_id = $1")
        .bind(entry_id)
        .bind(project_id)
        .execute(tx)
        .await?;
    Ok(())
}

/// Whether a person may take back these rows in the app (specs/013).
pub fn may_revert(me: &Actor, rows: &[&ChangeRow]) -> bool {
    let Some(first) = rows.first() else { return false };
    if me.org_id.is_none() || rows.iter().any(|r| Some(&r.org_id) != me.org_id.as_ref()) {
        return false;
    }
    // The app undoes agent operations; its own and the timer's have their own undo.
    is_agent_via(&first.via) && (rows.iter().all(|r| r.user_id == me.id) || me.can(Ability::EntriesEditAny))
}

#[derive(Clone, Debug)]
pub struct HistoryRow {
    pub change: ChangeRow,
    pub key_name: Option<String>,
    pub actor_name: Option<String>,
    pub revertible: bool,
}

/// The changes of one entry, newest first, each saying whether the app can take
/// it back.
pub async fn entry_history(db: &Pool, entry_id: &str, me: &Actor) -> Result<Vec<HistoryRow>> {
    #[derive(FromRow)]
    struct Row {
        #[sqlx(flatten)]
        change: ChangeRow,
        key_name: Option<String>,
        actor_name: Option<String>,
    }
    let mut conn = db.acquire().await?;
    let rows: Vec<Row> = db::query_as(concat!(
        "select ",
        change_columns!(),
        ", k.name as key_name,
           case when u.first_name <> '' then trim(u.first_name || ' ' || u.last_name) end as actor_name
         from entry_changes c
         left join api_keys k on k.id = c.key_id
         left join users u on u.id = c.actor_id
         where c.entry_id = $1 order by c.seq desc"
    ))
    .bind(entry_id)
    .fetch_all(&mut conn)
    .await?;

    let op_ids: Vec<String> = rows.iter().map(|r| r.change.op_id.clone()).collect();
    let all = rows_of_operations(&mut conn, &op_ids).await?;
    let current = Current::load(&mut conn, &all, false).await?;
    let mut operations: HashMap<&str, Vec<&ChangeRow>> = HashMap::new();
    for row in &all {
        operations.entry(&row.op_id).or_default().push(row);
    }
    let revertible = |op_id: &str| {
        operations.get(op_id).is_some_and(|op| {
            may_revert(me, op) && current.clashes(op).is_ok_and(|changed| changed.is_empty())
        })
    };
    Ok(rows
        .into_iter()
        .map(|r| HistoryRow {
            revertible: revertible(&r.change.op_id),
            change: r.change,
            key_name: r.key_name,
            actor_name: r.actor_name,
        })
        .collect())
}

/// Whether the person sees the changes of an entry: own, or everyone's with the
/// right to read all. `false` also for an entry without any.
pub async fn assert_history_visible(db: &Pool, entry_id: &str, me: &Actor) -> Result<bool> {
    let row: Option<(String, String)> = db::query_as(
        "select user_id, org_id from entry_changes where entry_id = $1 order by seq desc limit 1",
    )
    .bind(entry_id)
    .fetch_optional(db)
    .await?;
    Ok(row.is_some_and(|(user_id, org_id)| {
        me.org_id.as_ref() == Some(&org_id) && (user_id == me.id || me.can(Ability::EntriesReadAll))
    }))
}

/// An entry whose agent operation could not be taken back, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub entry_id: String,
    pub reason: AgentReason,
}

/// Takes back the agent operations of the person that touched a day (moved from
/// or to it), newest first, each on its own; the ones that clash are named.
/// Operations already taken back and the agent's own undos stay. Returns how
/// many it took back.
pub async fn revert_agent_day(app: &App, me: &Actor, day: Date) -> Result<(i32, Vec<Skipped>)> {
    let Some(org_id) = me.org_id.as_deref() else { return Ok((0, vec![])) };
    let mut tx = app.db.begin().await?;
    lock_persons(&mut tx, [me.id.as_str()]).await?;
    let ops: Vec<String> = db::query_scalar(
        "select c.op_id from entry_changes c
         where c.user_id = $1 and c.org_id = $2 and c.via like 'mcp/%' and c.revert_of is null
           and ((c.before->>'startedAt')::bigint >= $3 and (c.before->>'startedAt')::bigint < $4
             or (c.after->>'startedAt')::bigint >= $3 and (c.after->>'startedAt')::bigint < $4)
           and not exists (select 1 from entry_changes r where r.user_id = c.user_id and r.revert_of = c.op_id)
         group by c.op_id order by max(c.seq) desc",
    )
    .bind(&me.id)
    .bind(org_id)
    .bind(app.zone.start_of(day))
    .bind(app.zone.start_of(Zone::next(day)))
    .fetch_all(&mut *tx)
    .await?;

    let mut reverted = 0;
    let mut documents = vec![];
    let mut skipped: Vec<Skipped> = vec![];
    for op_id in ops {
        let alive: Vec<String> = db::query_scalar(
            "select t.id from time_entries t
             where t.id in (select entry_id from entry_changes where op_id = $1) order by t.started_at, t.id",
        )
        .bind(&op_id)
        .fetch_all(&mut *tx)
        .await?;
        // Its entries were deleted since: nothing left to take back, nothing to name.
        if alive.is_empty() {
            continue;
        }
        // A savepoint per operation: one that clashes leaves the others.
        let mut savepoint = tx.begin().await?;
        let writer = Writer::app(&me.id);
        let done = revert_operation(&mut savepoint, &op_id, &writer, |_, _| Ok(()), |_, _| Ok(())).await;
        let e = match done {
            Ok(done) => {
                savepoint.commit().await?;
                documents.extend(done.documents);
                reverted += 1;
                continue;
            }
            Err(e) => e,
        };
        savepoint.rollback().await?;
        let Some(broken) = rule(&e) else { return Err(e) };
        // Name the entries that still exist: the clashing ones, else the ones it touched.
        let named = broken.detail.get("entries").and_then(|v| v.as_array()).into_iter().flatten();
        let named: HashSet<&str> = named.filter_map(|v| v.as_str()).collect();
        let clashing = alive.iter().any(|id| named.contains(id.as_str()));
        for entry_id in alive {
            let name = !clashing || named.contains(entry_id.as_str());
            if name && !skipped.iter().any(|s| s.entry_id == entry_id) {
                skipped.push(Skipped { entry_id, reason: broken.reason });
            }
        }
    }
    tx.commit().await?;
    remove_document_files(app, &documents).await;
    if reverted > 0 {
        publish_entries(&app.events, std::slice::from_ref(&me.id)).await;
        // An agent's stop or switch among them brings the timer back.
        app.events.publish(&me.id, UserEvent::Timer).await;
    }
    Ok((reverted, skipped))
}

/// Whether the entry's current description was written by an agent: the entry
/// carries the marker and the last change of its text came over MCP (R10).
/// Changing only the project over MCP keeps a person's text theirs.
pub async fn description_by_agent(db: impl Executor<'_>, row: &EntryRow) -> Result<bool> {
    if row.agent_via.is_none() {
        return Ok(false);
    }
    let last: Option<(String, Option<Json<EntrySnapshot>>)> = db::query_as(
        "select via, after from entry_changes
         where entry_id = $1
           and (kind = 'created' or before->>'description' is distinct from after->>'description')
         order by seq desc limit 1",
    )
    .bind(&row.id)
    .fetch_optional(db)
    .await?;
    let Some((via, after)) = last else { return Ok(true) };
    // An undo restores whoever wrote the text before; the snapshot says who.
    Ok(match after.and_then(|a| a.0.agent_via) {
        Some(agent) => agent.is_some_and(|a| !a.is_empty()),
        None => is_agent_via(&via),
    })
}
