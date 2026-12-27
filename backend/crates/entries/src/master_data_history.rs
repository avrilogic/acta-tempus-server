//! History and undo of customers, projects and activities (specs/015 R4, R5).
//! An agent's operation is taken back while every row it touched still has the
//! state it left; a row it created goes only while nothing refers to it.

use std::collections::HashSet;

use acta_platform::db::{self, AssertSqlSafe, Connection, FromRow, Json, Pool};
use acta_platform::ids::new_id;
use acta_platform::{Error, Result};
use acta_rules::agent::AgentReason;
use acta_rules::i18n::Text;
use acta_rules::masterdata::{MasterDataEntity, Snapshot, same_snapshot};
use serde_json::Value;

use crate::entry_history::ChangeKind;
use crate::entry_store::{Writer, is_agent_via};
use crate::master_data::{
    ActivityRow, CustomerRow, MdWrite, ProjectRow, Row, find, log, snapshot_of_row, table,
};
use crate::{Named, broken};

#[derive(Clone, Debug, FromRow)]
pub struct MdChangeRow {
    pub seq: i64,
    pub op_id: String,
    pub org_id: String,
    pub entity: Named<MasterDataEntity>,
    pub row_id: String,
    pub kind: Named<ChangeKind>,
    pub at: i64,
    pub actor_id: Option<String>,
    pub via: String,
    pub key_id: Option<String>,
    pub revert_of: Option<String>,
    pub before: Option<Json<Snapshot>>,
    pub after: Option<Json<Snapshot>>,
}

macro_rules! change_columns {
    () => {
        "c.seq, c.op_id, c.org_id, c.entity, c.row_id, c.kind, c.at, c.actor_id, c.via, c.key_id, c.revert_of,
         c.before, c.after"
    };
}

/// What refers to a row, by kind: a created row is removed by an undo only
/// without any (R5). Runs after the row's `for update`, which waits for every
/// insert that refers to it. The timers include those a switch or an agent's
/// timer operation would restore: removing the row would make that undo fail.
pub async fn references_of(
    tx: &mut Connection,
    entity: MasterDataEntity,
    id: &str,
) -> Result<Vec<(String, i64)>> {
    let sql = match entity {
        MasterDataEntity::Customer => "select 'projects', count(*) from projects where customer_id = $1",
        MasterDataEntity::Project => {
            "select 'entries', count(*) from time_entries where project_id = $1
             union all
             select 'timers', (select count(*) from active_timers where project_id = $1)
               + (select count(*) from active_timers where undo -> 'previous' ->> 'projectId' = $1)
               + (select count(*) from agent_timer_ops where previous ->> 'projectId' = $1)
             union all select 'documents', count(*) from documents where project_id = $1
             union all select 'screenshots', count(*) from screenshots where project_id = $1"
        }
        MasterDataEntity::Activity => {
            "select 'entries', count(*) from time_entries where activity_id = $1
             union all
             select 'timers', (select count(*) from active_timers where activity_id = $1)
               + (select count(*) from active_timers where undo -> 'previous' ->> 'activityId' = $1)
               + (select count(*) from agent_timer_ops where previous ->> 'activityId' = $1)"
        }
    };
    Ok(db::query_as(sql).bind(id).fetch_all(tx).await?)
}

#[derive(Clone, Debug)]
pub struct MdRevertResult {
    pub operation_id: String,
    pub org_id: String,
    pub customers: Vec<CustomerRow>,
    pub projects: Vec<ProjectRow>,
    pub activities: Vec<ActivityRow>,
    pub removed: Vec<(MasterDataEntity, String)>,
}

/// Takes back one operation in the caller's transaction as a new operation with
/// `revert_of`. `allow` sees the operation's rows first and refuses when the
/// caller may not take it back. A broken rule is `not_found`, `changed_since`
/// or `referenced`; the caller then rolls everything back.
pub async fn revert_master_data_operation(
    tx: &mut Connection,
    op_id: &str,
    writer: &Writer,
    allow: impl FnOnce(&[MdChangeRow]) -> Result<()>,
) -> Result<MdRevertResult> {
    let refused = |reason, message: Text| broken(reason, message).with("operationId", op_id);
    let rows: Vec<MdChangeRow> = db::query_as(concat!(
        "select ",
        change_columns!(),
        " from master_data_changes c where c.op_id = $1 order by c.seq"
    ))
    .bind(op_id)
    .fetch_all(&mut *tx)
    .await?;
    let Some(first) = rows.first() else {
        return Err(refused(
            AgentReason::NotFound,
            Text::new("Diese Änderung gibt es nicht.", "This change does not exist."),
        )
        .into());
    };
    allow(&rows)?;
    if rows.iter().any(|r| r.revert_of.is_some()) {
        return Err(refused(
            AgentReason::Invalid,
            Text::new("Ein Rückgängig lässt sich nicht zurücknehmen.", "An undo cannot be undone."),
        )
        .into());
    }
    if !rows.iter().all(|r| is_agent_via(&r.via)) {
        let message = Text::new(
            "Nur Änderungen von Agenten lassen sich zurücknehmen.",
            "Only changes of agents can be undone.",
        );
        return Err(refused(AgentReason::Invalid, message).into());
    }
    let reverted: bool =
        db::query_scalar("select exists (select 1 from master_data_changes where revert_of = $1)")
            .bind(op_id)
            .fetch_one(&mut *tx)
            .await?;
    if reverted {
        let message =
            Text::new("Diese Änderung ist schon zurückgenommen.", "This change has been undone already.");
        return Err(refused(AgentReason::ChangedSince, message).into());
    }

    let undo = Writer { revert_of: Some(op_id.to_owned()), ..writer.clone() };
    let mut w = MdWrite { tx, org_id: &first.org_id, writer: &undo, operation_id: new_id("op") };
    let mut result = MdRevertResult {
        operation_id: w.operation_id.clone(),
        org_id: first.org_id.clone(),
        customers: vec![],
        projects: vec![],
        activities: vec![],
        removed: vec![],
    };
    // Newest first, so a row touched twice ends in its first state.
    for change in rows.iter().rev() {
        let restored = match change.entity.0 {
            MasterDataEntity::Customer => {
                revert_row(&mut w, change).await?.map(|row| result.customers.push(row))
            }
            MasterDataEntity::Project => {
                revert_row(&mut w, change).await?.map(|row| result.projects.push(row))
            }
            MasterDataEntity::Activity => {
                revert_row(&mut w, change).await?.map(|row| result.activities.push(row))
            }
        };
        if restored.is_none() {
            result.removed.push((change.entity.0, change.row_id.clone()));
        }
    }
    Ok(result)
}

/// Brings one row back to its state before `change`; `None` when the change had
/// created it and it is gone now.
async fn revert_row<R: Row>(w: &mut MdWrite<'_>, change: &MdChangeRow) -> Result<Option<R>> {
    let id = change.row_id.as_str();
    let changed_since = || {
        broken(
            AgentReason::ChangedSince,
            Text::new("Der Eintrag wurde seitdem geändert.", "The entry has changed since then."),
        )
        .with("entity", R::ENTITY.as_str())
        .with("id", id)
    };
    let current: R = find(w.tx, w.org_id, id, true).await?.ok_or_else(changed_since)?;
    if change.kind.0 == ChangeKind::Deleted {
        return Err(changed_since().into());
    }
    // Later operations on the row that still stand: one that was taken back and
    // its undo leave the row as it was, everything else blocks this (FR-032).
    let later: bool = db::query_scalar(
        "select exists (
           select 1 from master_data_changes l
           where l.entity = $1 and l.row_id = $2 and l.seq > $3 and l.op_id <> $4 and l.revert_of is null
             and not exists (select 1 from master_data_changes r where r.org_id = l.org_id and r.revert_of = l.op_id))",
    )
    .bind(R::ENTITY.as_str())
    .bind(id)
    .bind(change.seq)
    .bind(&change.op_id)
    .fetch_one(&mut *w.tx)
    .await?;
    let now = snapshot_of_row(&current)?;
    if later || !same_snapshot(R::ENTITY, Some(&now), change.after.as_deref()) {
        return Err(changed_since().into());
    }

    if change.kind.0 == ChangeKind::Created {
        let references = references_of(w.tx, R::ENTITY, id).await?;
        if references.iter().any(|(_, n)| *n > 0) {
            let message = Text::new(
                "Der Eintrag wird schon verwendet und bleibt deshalb bestehen.",
                "The entry is in use and therefore stays.",
            );
            let refusal =
                broken(AgentReason::Referenced, message).with("entity", R::ENTITY.as_str()).with("id", id);
            return Err(references.into_iter().fold(refusal, |e, (what, n)| e.with(&what, n)).into());
        }
        let (table, _) = table(R::ENTITY);
        db::query(AssertSqlSafe(format!("delete from {table} where id = $1")))
            .bind(id)
            .execute(&mut *w.tx)
            .await?;
        log(w, R::ENTITY, id, ChangeKind::Deleted, Some(now), None).await?;
        return Ok(None);
    }

    let Some(Json(mut before)) = change.before.clone() else {
        return Err(Error::fault("an updated row without its state before"));
    };
    let named = |before: &Snapshot, field: &str| {
        before.get(field).and_then(Value::as_str).filter(|id| !id.is_empty()).map(str::to_owned)
    };
    if R::ENTITY == MasterDataEntity::Project {
        // Its customer or lead of then may be gone.
        let (customer_id, lead) = (named(&before, "customerId"), named(&before, "lead"));
        let (customer, member): (bool, bool) = db::query_as(
            "select $1::text is null or exists (select 1 from customers where id = $1 and org_id = $3),
                    exists (select 1 from memberships where user_id = $2 and org_id = $3)",
        )
        .bind(customer_id)
        .bind(lead)
        .bind(w.org_id)
        .fetch_one(&mut *w.tx)
        .await?;
        if !customer {
            return Err(changed_since().into());
        }
        if !member {
            before.insert("lead".to_owned(), Value::Null);
        }
    }
    let agent_via = named(&before, "agentVia");
    let fields: R::Fields = serde_json::from_value(Value::Object(before))?;
    let row = R::store(w.tx, id, &fields, agent_via.as_deref()).await?;
    let after = snapshot_of_row(&row)?;
    log(w, R::ENTITY, id, ChangeKind::Updated, Some(now), Some(after)).await?;
    Ok(Some(row))
}

#[derive(Clone, Debug)]
pub struct MdHistoryItem {
    pub change: MdChangeRow,
    pub key_name: Option<String>,
    pub actor_name: Option<String>,
    /// An agent's change whose row still has the state it left, not taken back
    /// yet.
    pub revertible: bool,
}

/// The changes of one row, newest first (at most 100).
pub async fn row_history(
    db: &Pool,
    org_id: &str,
    entity: MasterDataEntity,
    id: &str,
) -> Result<Vec<MdHistoryItem>> {
    #[derive(FromRow)]
    struct Listed {
        #[sqlx(flatten)]
        change: MdChangeRow,
        key_name: Option<String>,
        actor_name: Option<String>,
        reverted: bool,
    }
    let mut conn = db.acquire().await?;
    let rows: Vec<Listed> = db::query_as(concat!(
        "select ",
        change_columns!(),
        ", k.name as key_name, trim(u.first_name || ' ' || u.last_name) as actor_name,
           exists (select 1 from master_data_changes r where r.org_id = c.org_id and r.revert_of = c.op_id) as reverted
         from master_data_changes c
         left join users u on u.id = c.actor_id
         left join api_keys k on k.id = c.key_id
         where c.org_id = $1 and c.entity = $2 and c.row_id = $3
         order by c.seq desc limit 100"
    ))
    .bind(org_id)
    .bind(entity.as_str())
    .bind(id)
    .fetch_all(&mut conn)
    .await?;
    if rows.is_empty() {
        return Ok(vec![]);
    }
    let current = current_snapshot(&mut conn, org_id, entity, id).await?;

    // Operations that touched other rows too are judged on this row only here;
    // the undo itself checks every row.
    let mut standing: HashSet<String> = HashSet::new();
    let mut items = vec![];
    for Listed { change, key_name, actor_name, reverted } in rows {
        let stands = change.revert_of.is_none() && !reverted;
        let later = standing.iter().any(|op| *op != change.op_id);
        let revertible = stands
            && !later
            && is_agent_via(&change.via)
            && change.kind.0 != ChangeKind::Deleted
            && same_snapshot(entity, current.as_ref(), change.after.as_deref());
        if stands {
            standing.insert(change.op_id.clone());
        }
        items.push(MdHistoryItem { change, key_name, actor_name, revertible });
    }
    Ok(items)
}

async fn current_snapshot(
    db: &mut Connection,
    org_id: &str,
    entity: MasterDataEntity,
    id: &str,
) -> Result<Option<Snapshot>> {
    async fn of<R: Row>(db: &mut Connection, org_id: &str, id: &str) -> Result<Option<Snapshot>> {
        find::<R>(db, org_id, id, false).await?.as_ref().map(snapshot_of_row).transpose()
    }
    match entity {
        MasterDataEntity::Customer => of::<CustomerRow>(db, org_id, id).await,
        MasterDataEntity::Project => of::<ProjectRow>(db, org_id, id).await,
        MasterDataEntity::Activity => of::<ActivityRow>(db, org_id, id).await,
    }
}
