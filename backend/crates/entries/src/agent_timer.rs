//! The undo of an agent's timer operation (start, stop, switch): the entries it
//! booked go back through `revert_operation`, the timer returns to how it was
//! before. Refused (`changed_since`) when the timer changed in between.

use acta_platform::db::{self, Connection, Executor, FromRow, Json};
use acta_platform::{Error, Result};
use acta_rules::agent::AgentReason;
use acta_rules::i18n::Text;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::timer_booking::{TimerData, put_timer};
use crate::{Named, broken};

/// `agent_timer_ops.kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimerOpKind {
    Start,
    Stop,
    Switch,
}

impl TimerOpKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Switch => "switch",
        }
    }
}

/// What an agent did to the person's timer.
#[derive(Clone, Debug, FromRow)]
pub struct AgentTimerOp {
    pub op_id: String,
    pub user_id: String,
    pub org_id: String,
    pub key_id: Option<String>,
    pub kind: Named<TimerOpKind>,
    /// The timer before, `None` for a start.
    pub previous: Option<Json<TimerData>>,
    /// The version it left, `None` after a stop.
    pub after_version: Option<i32>,
}

pub async fn timer_op_of(db: impl Executor<'_>, op_id: &str) -> Result<Option<AgentTimerOp>> {
    Ok(db::query_as(
        "select op_id, user_id, org_id, key_id, kind, previous, after_version
         from agent_timer_ops where op_id = $1",
    )
    .bind(op_id)
    .fetch_optional(db)
    .await?)
}

/// Puts the timer back as it was before `op`. Call before the person's entry lock.
pub async fn restore_timer(tx: &mut Connection, op: &AgentTimerOp) -> Result<()> {
    let changed =
        |message: Text| broken(AgentReason::ChangedSince, message).with("entries", Value::Array(vec![]));
    let current: Option<(i32,)> =
        db::query_as("select version from active_timers where user_id = $1 for update")
            .bind(&op.user_id)
            .fetch_optional(&mut *tx)
            .await?;
    let stopped = op.kind.0 == TimerOpKind::Stop;
    if !stopped && (current.is_none() || current.map(|c| c.0) != op.after_version) {
        return Err(changed(Text::new(
            "Die Uhr wurde seitdem geändert.",
            "The timer has changed since then.",
        ))
        .into());
    }
    if op.kind.0 == TimerOpKind::Start {
        db::query("delete from active_timers where user_id = $1").bind(&op.user_id).execute(&mut *tx).await?;
    } else {
        let previous =
            op.previous.as_ref().ok_or_else(|| Error::fault("a stop or switch without a timer"))?;
        put_timer(&mut *tx, &op.user_id, &op.org_id, previous, None, !stopped).await?.ok_or_else(|| {
            changed(Text::new("Inzwischen läuft eine andere Uhr.", "Another timer is running by now."))
        })?;
    }
    db::query("delete from agent_timer_ops where op_id = $1").bind(&op.op_id).execute(tx).await?;
    Ok(())
}
