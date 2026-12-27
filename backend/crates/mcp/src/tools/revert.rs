//! `revert_change` (specs/013 US5): the agent takes back one of the operations
//! it made with this key, under the rules of every write (window,
//! `transferred`) and only while nobody changed the entries since.

use acta_agents::api_keys::ApiKeyScope;
use acta_entries::entry_history::revert_operation;
use acta_entries::entry_store::publish_entries;
use acta_entries::master_data::{publish_master_data, remove_document_files};
use acta_entries::master_data_history::revert_master_data_operation;
use acta_platform::Result;
use acta_platform::db::{self, Connection};
use acta_platform::events::UserEvent;
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::Text;
use serde::Deserialize;
use serde_json::{Value, json};

use super::masterdata::{activity_view, customer_view};
use super::{Call, done};
use crate::shape::{answer, shape_entries};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revert {
    request_id: String,
    operation_id: String,
}

fn unknown(operation_id: &str) -> AgentRuleError {
    AgentRuleError::new(
        AgentReason::NotFound,
        Text::new("Diese Änderung gibt es nicht.", "This change does not exist."),
    )
    .with("operationId", operation_id)
}

impl Call<'_> {
    /// Only this key's own operations exist for it.
    fn mine(&self, key_id: Option<&str>, user_id: Option<&str>, org_id: &str) -> bool {
        key_id == Some(&self.p.key.id) && user_id == Some(self.p.user_id()) && org_id == self.p.org_id()
    }

    async fn revert_entries(
        &self,
        tx: &mut Connection,
        op_id: &str,
        documents: &mut Vec<String>,
    ) -> Result<Value> {
        if !self.p.can_write() {
            return Err(unknown(op_id).into());
        }
        let reverted = revert_operation(
            tx,
            op_id,
            &self.writer(),
            |rows, timer| {
                let own = rows.iter().all(|r| self.mine(r.key_id.as_deref(), Some(&r.user_id), &r.org_id))
                    && timer.is_none_or(|t| self.mine(t.key_id.as_deref(), Some(&t.user_id), &t.org_id));
                if own { Ok(()) } else { Err(unknown(op_id).into()) }
            },
            |row, back| {
                self.assert_writable_entry(row)?;
                if let Some(back) = back {
                    self.assert_writable(back.started_at)?;
                }
                Ok(())
            },
        )
        .await?;
        let mut result = json!({
            "ok": true,
            "entries": shape_entries(&self.app.zone, self.p, &reverted.entries, &mut *tx).await?,
            "removed": reverted.removed,
        });
        if reverted.timer {
            result["timer"] = self.timer_view(tx).await?.json;
        }
        result["operationId"] = json!(reverted.operation_id);
        *documents = reverted.documents;
        Ok(result)
    }

    /// A master-data operation of this key (specs/015 R10): only with the right
    /// "Stammdaten".
    async fn revert_master_data(&self, tx: &mut Connection, op_id: &str) -> Result<Value> {
        let reverted = revert_master_data_operation(tx, op_id, &self.writer(), |rows| {
            let own = rows.iter().all(|r| self.mine(r.key_id.as_deref(), r.actor_id.as_deref(), &r.org_id));
            if own && self.p.may(ApiKeyScope::Masterdata) { Ok(()) } else { Err(unknown(op_id).into()) }
        })
        .await?;
        let mut projects = vec![];
        for project in &reverted.projects {
            projects.push(self.project_view(&mut *tx, &project.id).await?);
        }
        let removed: Vec<Value> = reverted
            .removed
            .iter()
            .map(|(entity, id)| json!({ "entity": entity.as_str(), "id": id }))
            .collect();
        Ok(json!({
            "ok": true,
            "masterData": true,
            "customers": reverted.customers.iter().map(|c| customer_view(c, None)).collect::<Vec<_>>(),
            "projects": projects,
            "activities": reverted.activities.iter().map(activity_view).collect::<Vec<_>>(),
            "removed": removed,
            "operationId": reverted.operation_id,
        }))
    }

    pub async fn revert_change(&self, args: Revert) -> Result<Value> {
        let op_id = &args.operation_id;
        let mut documents = vec![];
        let result = self
            .write(&args.request_id, "revert_change", None, async |tx: &mut Connection| {
                let master_data: Option<i32> =
                    db::query_scalar("select 1 from master_data_changes where op_id = $1 limit 1")
                        .bind(op_id)
                        .fetch_optional(&mut *tx)
                        .await?;
                match master_data {
                    Some(_) => self.revert_master_data(tx, op_id).await,
                    None => self.revert_entries(tx, op_id, &mut documents).await,
                }
            })
            .await?;
        remove_document_files(self.app, &documents).await;
        if done(&result) && result["masterData"].is_boolean() {
            publish_master_data(self.app, self.p.org_id()).await;
        } else if done(&result) {
            publish_entries(&self.app.events, std::slice::from_ref(&self.p.key.user_id)).await;
            if result["timer"].is_object() {
                self.app.events.publish(self.p.user_id(), UserEvent::Timer).await;
            }
        }
        Ok(answer(result))
    }
}
