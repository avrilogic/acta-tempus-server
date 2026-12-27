//! The stopwatch lives in PostgreSQL so every device of a person sees and
//! controls the same timer: start on the desktop, stop on the phone. Each
//! change carries the version the client last saw; a stale client gets a
//! conflict instead of overwriting a newer state. Afterwards an event tells the
//! person's other devices to refresh (plan E1, E8).

use std::collections::BTreeSet;

use acta_platform::db;
use acta_platform::events::UserEvent;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::i18n::Text;
use acta_rules::worktime::segments::{RunState, shift_segments, switch_instant};

use crate::budget_alerts::check_budget;
use crate::entries::{assert_activity_in_org, assert_project_in_org};
use crate::entry_store::{EntryRow, Writer, delete_entries, entry_columns, lock_persons};
use crate::timer_booking::{
    TimerData, TimerPatch, TimerRow, TimerUndo, UndoEntry, WhichTimer, book_timer, change_timer, pause_timer,
    put_timer, resume_timer,
};

/// A start may lie this far back (specs/008 clarifications).
pub const MAX_BACKDATE_MS: i64 = 24 * 60 * 60 * 1000;
/// Device clocks drift; a start up to this far ahead counts as "now".
const CLOCK_SKEW_MS: i64 = 60 * 1000;
/// How long the server keeps a switch undoable; the toast shows 10 s (R3).
pub const UNDO_WINDOW_MS: i64 = 120 * 1000;

fn stale() -> Error {
    Error::conflict(Text::new(
        "Der Timer wurde inzwischen auf einem anderen Gerät geändert.",
        "The timer has been changed on another device in the meantime.",
    ))
}

/// Checks a requested start against the server clock; returns it, clamped to
/// now.
fn check_start(started_at: i64, now: i64) -> Result<i64> {
    if started_at > now + CLOCK_SKEW_MS {
        return Err(Error::invalid(Text::new(
            "Die Startzeit liegt in der Zukunft.",
            "The start time is in the future.",
        )));
    }
    if started_at < now - MAX_BACKDATE_MS {
        return Err(Error::invalid(Text::new(
            "Die Startzeit darf höchstens 24 Stunden zurückliegen.",
            "The start time can be 24 hours ago at most.",
        )));
    }
    Ok(started_at.min(now))
}

fn org_of(me: &Actor) -> Result<&str> {
    me.org_id.as_deref().ok_or_else(|| Error::forbidden(Text::new("Kein Org-Kontext", "No organisation")))
}

/// The person's timer of this version, whatever organisation it books for; a
/// session that opens one organisation sees no timer of another.
fn of(me: &Actor, version: i32) -> WhichTimer<'_> {
    WhichTimer { user_id: &me.id, version: Some(version), org_id: me.only_org.as_deref() }
}

/// For what changes a timer without reading it first.
async fn in_reach(app: &App, me: &Actor, version: i32) -> Result<()> {
    if me.only_org.is_some() {
        of(me, version).read(&app.db).await?.ok_or_else(stale)?;
    }
    Ok(())
}

pub async fn get(app: &App, me: &Actor) -> Result<Option<TimerRow>> {
    WhichTimer { user_id: &me.id, version: None, org_id: me.only_org.as_deref() }.read(&app.db).await
}

/// What a timer is about.
#[derive(Clone, Debug)]
pub struct Task {
    pub project_id: String,
    pub activity_id: Option<String>,
    pub description: String,
    /// `None`: the project's default.
    pub billable: Option<bool>,
}

impl Task {
    fn running_since(self, start: i64) -> TimerData {
        TimerData {
            project_id: self.project_id,
            activity_id: self.activity_id,
            description: self.description,
            billable: self.billable,
            state: RunState::Running,
            started_at: start,
            segment_started_at: Some(start),
            accumulated_ms: 0,
            segments: vec![],
        }
    }
}

/// `started_at`: in the past, e.g. a forgotten start (specs/008 US3); default
/// now.
pub async fn start(app: &App, me: &Actor, task: Task, started_at: Option<i64>) -> Result<TimerRow> {
    let org_id = org_of(me)?;
    assert_project_in_org(&app.db, &task.project_id, me).await?;
    assert_activity_in_org(&app.db, task.activity_id.as_deref(), me).await?;
    let now = now_ms();
    let start = started_at.map_or(Ok(now), |at| check_start(at, now))?;
    let row = put_timer(&app.db, &me.id, org_id, &task.running_since(start), None, false).await?.ok_or_else(
        || Error::conflict(Text::new("Es läuft bereits ein Timer.", "A timer is running already.")),
    )?;
    app.events.publish(&me.id, UserEvent::Timer).await;
    Ok(row)
}

async fn changed(app: &App, me: &Actor, row: Option<TimerRow>) -> Result<TimerRow> {
    let row = row.ok_or_else(stale)?;
    app.events.publish(&me.id, UserEvent::Timer).await;
    Ok(row)
}

pub async fn pause(app: &App, me: &Actor, version: i32) -> Result<TimerRow> {
    in_reach(app, me, version).await?;
    changed(app, me, pause_timer(&app.db, &me.id, version).await?).await
}

pub async fn resume(app: &App, me: &Actor, version: i32) -> Result<TimerRow> {
    in_reach(app, me, version).await?;
    changed(app, me, resume_timer(&app.db, &me.id, version).await?).await
}

/// `started_at`: a new first start; the recorded time follows (specs/008 US2).
pub async fn update(
    app: &App,
    me: &Actor,
    version: i32,
    mut patch: TimerPatch,
    started_at: Option<i64>,
) -> Result<TimerRow> {
    in_reach(app, me, version).await?;
    if let Some(project_id) = &patch.project_id {
        assert_project_in_org(&app.db, project_id, me).await?;
    }
    if let Some(activity_id) = &patch.activity_id {
        assert_activity_in_org(&app.db, activity_id.as_deref(), me).await?;
    }
    if let Some(started_at) = started_at {
        let row = of(me, version).read(&app.db).await?.ok_or_else(stale)?;
        if started_at != row.started_at {
            let now = now_ms();
            // The version condition below makes read and write one step.
            let shifted = shift_segments(&row.like(), check_start(started_at, now)?, now);
            patch.shifted = Some(shifted.map_err(|e| Error::invalid(e.0))?);
        }
    }
    changed(app, me, change_timer(&app.db, &me.id, version, &patch, None).await?).await
}

/// Ends the timer and books it in one transaction, so stopped time is never
/// lost — one entry per run segment (specs/012 R2), at least one, by start.
pub async fn stop(app: &App, me: &Actor, version: i32) -> Result<Vec<EntryRow>> {
    let now = now_ms();
    let mut tx = app.db.begin().await?;
    let row = of(me, version).take(&mut tx).await?.ok_or_else(stale)?;
    let entries = book_timer(&mut tx, &row, now, true, &Writer::timer(&me.id), None).await?;
    tx.commit().await?;
    app.events.publish(&me.id, UserEvent::Timer).await;
    check_budget(app, &row.project_id).await?;
    Ok(entries)
}

/// Books the running task up to this second and starts the next one at the same
/// instant, in one transaction on the timer row (specs/012 R1): two devices
/// switching at once wait on the row lock, and the second finds a newer version
/// and gets a conflict. The previous state is kept for [`undo_switch`].
pub async fn switch(app: &App, me: &Actor, version: i32, task: Task) -> Result<(TimerRow, Vec<EntryRow>)> {
    org_of(me)?;
    assert_project_in_org(&app.db, &task.project_id, me).await?;
    assert_activity_in_org(&app.db, task.activity_id.as_deref(), me).await?;
    let now = now_ms();
    let mut tx = app.db.begin().await?;
    let row = of(me, version).lock(&mut tx).await?.ok_or_else(stale)?;
    // The project that runs: nothing to book, the details are an edit.
    let (updated, entries) = if row.project_id == task.project_id {
        let patch = TimerPatch {
            activity_id: Some(task.activity_id),
            description: Some(task.description),
            billable: Some(task.billable),
            ..TimerPatch::default()
        };
        (change_timer(&mut *tx, &me.id, version, &patch, None).await?, vec![])
    } else {
        let switch_at = switch_instant(&row.like(), now);
        let entries = book_timer(&mut tx, &row, switch_at, false, &Writer::timer(&me.id), None).await?;
        let undo = TimerUndo {
            until: switch_at + UNDO_WINDOW_MS,
            previous: row.data(),
            entries: entries.iter().map(UndoEntry::from).collect(),
        };
        let next = task.running_since(switch_at);
        (put_timer(&mut *tx, &me.id, &row.org_id, &next, Some(&undo), true).await?, entries)
    };
    let updated = updated.ok_or_else(stale)?;
    tx.commit().await?;
    app.events.publish(&me.id, UserEvent::Timer).await;
    let projects: BTreeSet<&str> = entries.iter().map(|e| e.project_id.as_str()).collect();
    for project_id in projects {
        check_budget(app, project_id).await?;
    }
    Ok((updated, entries))
}

/// Takes the last switch back (specs/012 R3): deletes the entries it booked and
/// restores the previous timer, as long as neither the timer nor those entries
/// changed since and the window is open.
pub async fn undo_switch(app: &App, me: &Actor, version: i32) -> Result<TimerRow> {
    let gone =
        || Error::conflict(Text::new("Rückgängig ist nicht mehr möglich.", "Undo is no longer possible."));
    let now = now_ms();
    let mut tx = app.db.begin().await?;
    let current = of(me, version).lock(&mut tx).await?.ok_or_else(gone)?;
    let undo = current.undo.map(|u| u.0).filter(|u| u.until >= now).ok_or_else(gone)?;
    let ids: Vec<String> = undo.entries.iter().map(|e| e.id.clone()).collect();
    // Lock order everywhere: timer row, then the person, then entry rows
    // (entry_store), so a concurrent agent write cannot deadlock with this.
    lock_persons(&mut tx, [me.id.as_str()]).await?;
    let stored: Vec<EntryRow> = db::query_as(concat!(
        "select ",
        entry_columns!("e"),
        " from time_entries e where e.user_id = $1 and e.id = any($2) for update"
    ))
    .bind(&me.id)
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await?;
    let stored: Vec<UndoEntry> = stored.iter().map(UndoEntry::from).collect();
    if undo.entries.iter().any(|e| !stored.contains(e)) {
        return Err(gone());
    }
    delete_entries(&mut tx, &ids, &Writer::timer(&me.id), None).await?;
    let restored =
        put_timer(&mut *tx, &me.id, &current.org_id, &undo.previous, None, true).await?.ok_or_else(gone)?;
    tx.commit().await?;
    app.events.publish(&me.id, UserEvent::Timer).await;
    Ok(restored)
}
