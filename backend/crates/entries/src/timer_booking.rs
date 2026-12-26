//! The timer's row: its versioned change and its booking, shared by the timer
//! calls, the clock-out and the agent's timer tools.

use acta_platform::db::{self, Connection, Executor, FromRow, Json};
use acta_platform::{Result, now_ms};
use acta_rules::worktime::intervals::round_sec;
use acta_rules::worktime::segments::{RunState, Segment, Shifted, TimerLike, booking_segments};
use serde::{Deserialize, Serialize};

use crate::Named;
use crate::entry_store::{EntryRow, NewEntry, Writer, create_entries};

/// Of `active_timers`, for `returning`, which knows no other name of the table.
macro_rules! timer_columns {
    () => {
        "user_id, org_id, project_id, activity_id, description, billable, state, started_at,
         segment_started_at, accumulated_ms, segments, undo, version"
    };
}

/// The condition of [`WhichTimer`].
macro_rules! which {
    () => {
        "t.user_id = $1 and ($2::text is null or t.org_id = $2) and ($3::int is null or t.version = $3)"
    };
}

#[derive(Clone, Debug, FromRow)]
pub struct TimerRow {
    pub user_id: String,
    pub org_id: String,
    pub project_id: String,
    pub activity_id: Option<String>,
    pub description: String,
    /// `None`: the project's default when stopping.
    pub billable: Option<bool>,
    pub state: Named<RunState>,
    /// First start; becomes the entry's start time.
    pub started_at: i64,
    /// Start of the current running segment; `None` while paused.
    pub segment_started_at: Option<i64>,
    /// Time of all finished segments.
    pub accumulated_ms: i64,
    pub segments: Json<Vec<Segment>>,
    pub undo: Option<Json<TimerUndo>>,
    pub version: i32,
}

impl TimerRow {
    pub fn data(&self) -> TimerData {
        TimerData {
            project_id: self.project_id.clone(),
            activity_id: self.activity_id.clone(),
            description: self.description.clone(),
            billable: self.billable,
            state: self.state.0,
            started_at: self.started_at,
            segment_started_at: self.segment_started_at,
            accumulated_ms: self.accumulated_ms,
            segments: self.segments.0.clone(),
        }
    }

    pub fn like(&self) -> TimerLike<'_> {
        TimerLike {
            state: self.state.0,
            started_at: self.started_at,
            segment_started_at: self.segment_started_at,
            accumulated_ms: self.accumulated_ms,
            segments: &self.segments,
        }
    }
}

/// What a timer holds beside its owner and version: to put one there, and as an
/// undo restores it (JSON in `active_timers.undo` and `agent_timer_ops.previous`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerData {
    pub project_id: String,
    pub activity_id: Option<String>,
    pub description: String,
    pub billable: Option<bool>,
    pub state: RunState,
    pub started_at: i64,
    pub segment_started_at: Option<i64>,
    pub accumulated_ms: i64,
    #[serde(default)]
    pub segments: Vec<Segment>,
}

/// What `undo_switch` restores and checks (specs/012 R3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimerUndo {
    pub until: i64,
    pub previous: TimerData,
    pub entries: Vec<UndoEntry>,
}

/// The fields of a booked entry the undo compares: changed means "not undoable".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoEntry {
    pub id: String,
    pub project_id: String,
    pub activity_id: Option<String>,
    pub started_at: i64,
    pub duration_sec: i32,
    pub description: String,
    pub billable: bool,
}

impl From<&EntryRow> for UndoEntry {
    fn from(e: &EntryRow) -> Self {
        Self {
            id: e.id.clone(),
            project_id: e.project_id.clone(),
            activity_id: e.activity_id.clone(),
            started_at: e.started_at,
            duration_sec: e.duration_sec,
            description: e.description.clone(),
            billable: e.billable,
        }
    }
}

/// Which timer: the person's, only of an organisation or of a version when given.
#[derive(Clone, Copy, Debug, Default)]
pub struct WhichTimer<'a> {
    pub user_id: &'a str,
    pub org_id: Option<&'a str>,
    pub version: Option<i32>,
}

impl WhichTimer<'_> {
    async fn run(self, db: impl Executor<'_>, sql: &'static str) -> Result<Option<TimerRow>> {
        let query = db::query_as(sql).bind(self.user_id).bind(self.org_id).bind(self.version);
        Ok(query.fetch_optional(db).await?)
    }

    pub async fn read(self, db: impl Executor<'_>) -> Result<Option<TimerRow>> {
        self.run(db, concat!("select ", timer_columns!(), " from active_timers t where ", which!())).await
    }

    /// Reads it under its row lock.
    pub async fn lock(self, tx: &mut Connection) -> Result<Option<TimerRow>> {
        let sql =
            concat!("select ", timer_columns!(), " from active_timers t where ", which!(), " for update");
        self.run(tx, sql).await
    }

    /// Takes it away; book what it returns in the same transaction.
    pub async fn take(self, tx: &mut Connection) -> Result<Option<TimerRow>> {
        self.run(
            tx,
            concat!("delete from active_timers as t where ", which!(), " returning ", timer_columns!()),
        )
        .await
    }
}

/// Puts a timer there: with `replace` in place of the one that is there, whose
/// lock the caller holds; else only when there is none. `None` when there is
/// one after all.
pub async fn put_timer(
    db: impl Executor<'_>,
    user_id: &str,
    org_id: &str,
    timer: &TimerData,
    undo: Option<&TimerUndo>,
    replace: bool,
) -> Result<Option<TimerRow>> {
    Ok(db::query_as(concat!(
        "insert into active_timers as t (user_id, org_id, project_id, activity_id, description, billable, state,
           started_at, segment_started_at, accumulated_ms, segments, undo, updated_at)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         on conflict (user_id) do update set
           project_id = excluded.project_id, activity_id = excluded.activity_id,
           description = excluded.description, billable = excluded.billable, state = excluded.state,
           started_at = excluded.started_at, segment_started_at = excluded.segment_started_at,
           accumulated_ms = excluded.accumulated_ms, segments = excluded.segments,
           undo = excluded.undo, version = t.version + 1, updated_at = excluded.updated_at
         where $14
         returning ",
        timer_columns!()
    ))
    .bind(user_id)
    .bind(org_id)
    .bind(&timer.project_id)
    .bind(&timer.activity_id)
    .bind(&timer.description)
    .bind(timer.billable)
    .bind(timer.state.as_str())
    .bind(timer.started_at)
    .bind(timer.segment_started_at)
    .bind(timer.accumulated_ms)
    .bind(Json(&timer.segments))
    .bind(undo.map(Json))
    .bind(now_ms())
    .bind(replace)
    .fetch_optional(db)
    .await?)
}

/// `None` leaves a field as it is.
#[derive(Clone, Debug, Default)]
pub struct TimerPatch {
    pub project_id: Option<String>,
    pub activity_id: Option<Option<String>>,
    pub description: Option<String>,
    pub billable: Option<Option<bool>>,
    /// A new first start (`shift_segments`).
    pub shifted: Option<Shifted>,
}

/// The versioned change of a timer: applies `patch` only while the row still
/// has `version` (and belongs to `org_id`, when given), bumps the version and
/// ends the undo of the last switch (specs/012 R3). `None` when the timer
/// changed in the meantime or is gone.
pub async fn change_timer(
    db: impl Executor<'_>,
    user_id: &str,
    version: i32,
    patch: &TimerPatch,
    org_id: Option<&str>,
) -> Result<Option<TimerRow>> {
    let shifted = patch.shifted.as_ref();
    Ok(db::query_as(concat!(
        "update active_timers as t set
           project_id = coalesce($3, t.project_id),
           activity_id = case when $4 then $5 else t.activity_id end,
           description = coalesce($6, t.description),
           billable = case when $7 then $8 else t.billable end,
           started_at = coalesce($9, t.started_at),
           segment_started_at = case when $9 is null then t.segment_started_at else $10 end,
           accumulated_ms = coalesce($11, t.accumulated_ms),
           segments = coalesce($12, t.segments),
           undo = null, version = t.version + 1, updated_at = $13
         where t.user_id = $1 and t.version = $2 and ($14::text is null or t.org_id = $14)
         returning ",
        timer_columns!()
    ))
    .bind(user_id)
    .bind(version)
    .bind(&patch.project_id)
    .bind(patch.activity_id.is_some())
    .bind(patch.activity_id.as_ref().and_then(Option::as_deref))
    .bind(&patch.description)
    .bind(patch.billable.is_some())
    .bind(patch.billable.flatten())
    .bind(shifted.map(|s| s.started_at))
    .bind(shifted.and_then(|s| s.segment_started_at))
    .bind(shifted.map(|s| s.accumulated_ms))
    .bind(shifted.map(|s| Json(&s.segments)))
    .bind(now_ms())
    .bind(org_id)
    .fetch_optional(db)
    .await?)
}

/// Ends the running segment and keeps it, so booking leaves the pause as a gap
/// (specs/012 R2). `None` when it does not run or has another version.
pub async fn pause_timer(db: impl Executor<'_>, user_id: &str, version: i32) -> Result<Option<TimerRow>> {
    macro_rules! pause {
        ($segments:literal) => {
            concat!(
                "update active_timers as t set
                   state = 'paused',
                   accumulated_ms = t.accumulated_ms + ($3 - t.segment_started_at),
                   segments = ",
                $segments,
                ",
                   segment_started_at = null, undo = null, version = t.version + 1, updated_at = $3
                 where t.user_id = $1 and t.version = $2 and t.state = 'running'
                 returning ",
                timer_columns!()
            )
        };
    }
    Ok(db::query_as(db::sql(
        pause!("t.segments || jsonb_build_array(jsonb_build_array(t.segment_started_at, $3))"),
        pause!("json_insert(t.segments, '$[#]', json_array(t.segment_started_at, $3))"),
    ))
    .bind(user_id)
    .bind(version)
    .bind(now_ms())
    .fetch_optional(db)
    .await?)
}

pub async fn resume_timer(db: impl Executor<'_>, user_id: &str, version: i32) -> Result<Option<TimerRow>> {
    Ok(db::query_as(concat!(
        "update active_timers as t set
           state = 'running', segment_started_at = $3, undo = null, version = t.version + 1, updated_at = $3
         where t.user_id = $1 and t.version = $2 and t.state = 'paused'
         returning ",
        timer_columns!()
    ))
    .bind(user_id)
    .bind(version)
    .bind(now_ms())
    .fetch_optional(db)
    .await?)
}

/// Books a timer that ends at `end_at`: one entry per run segment (specs/012
/// R2), all with the timer's project, activity, description and billable flag
/// (`None` = the project's default). Runs inside the caller's transaction,
/// which also removes or replaces the timer row, so the time is booked exactly
/// once. `keep_one`: stopping always books an entry, even one shorter than a
/// second. Segments after `end_at` (an agent's stop in the past) are cut off.
/// `writer` is [`Writer::timer`] or the agent that stops it.
pub async fn book_timer(
    tx: &mut Connection,
    row: &TimerRow,
    end_at: i64,
    keep_one: bool,
    writer: &Writer,
    operation_id: Option<&str>,
) -> Result<Vec<EntryRow>> {
    let all = booking_segments(&row.like(), end_at, keep_one);
    let mut segments: Vec<Segment> = all
        .iter()
        .filter(|(start, _)| *start < end_at)
        .map(|(start, end)| (*start, end_at.min(*end)))
        .collect();
    if segments.is_empty() && keep_one {
        // A stop right after the start keeps its one zero-length segment.
        segments.extend(all.last());
    }
    if segments.is_empty() {
        return Ok(vec![]);
    }
    let billable = match row.billable {
        Some(billable) => billable,
        None => db::query_scalar("select billable from projects where id = $1")
            .bind(&row.project_id)
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or(true),
    };
    let entries = segments
        .into_iter()
        .map(|(start, end)| NewEntry {
            id: None,
            user_id: row.user_id.clone(),
            project_id: row.project_id.clone(),
            activity_id: row.activity_id.clone(),
            started_at: start,
            duration_sec: round_sec(end - start),
            description: row.description.clone(),
            billable,
            transferred: false,
        })
        .collect();
    Ok(create_entries(tx, entries, writer, operation_id).await?.entries)
}
