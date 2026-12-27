use acta_accounts::deletion::PROJECT_HAS_BOOKINGS;
use acta_platform::db::Json;
use acta_platform::language::say;
use acta_platform::rpc::actor;
use acta_platform::{Error, Kind, Result};
use acta_rules::agent::AgentReason;
use acta_rules::i18n::Text;
use acta_rules::masterdata::{
    ActivityInput, CustomerInput, MasterDataEntity, ProjectInput, ProjectStatus, Snapshot,
};
use acta_rules::permissions::Ability;
use buffa::EnumValue;
use connectrpc::{
    ConnectError, ErrorCode, ErrorDetail, RequestContext, Response, ServiceRequest, ServiceResult,
};
use serde_json::Value;

use super::entries::{listed, summary};
use super::{Area, change_kind, instant, int32};
use crate::entry_store::Writer;
use crate::master_data::{
    self, ActivityRow, CustomerRow, ProjectRow, load_master_data, publish_master_data, remove_document_files,
    write_master_data,
};
use crate::master_data_history::{MdHistoryItem, revert_master_data_operation, row_history};
use crate::{entries, pb, rule};

impl From<CustomerRow> for pb::Customer {
    fn from(c: CustomerRow) -> Self {
        Self {
            id: c.id,
            name: c.name,
            short_name: c.short_name,
            city: c.city,
            color: c.color,
            initials: c.initials,
            agent_via: c.agent_via,
            ..Default::default()
        }
    }
}

impl From<ProjectRow> for pb::Project {
    fn from(p: ProjectRow) -> Self {
        Self {
            id: p.id,
            title: p.title,
            customer_id: p.customer_id,
            status: to_status(p.status.0),
            budget_hours: p.budget_hours,
            billable: p.billable,
            lead: p.lead,
            description: p.description,
            agent_via: p.agent_via,
            ..Default::default()
        }
    }
}

impl From<ActivityRow> for pb::Activity {
    fn from(a: ActivityRow) -> Self {
        Self {
            id: a.id,
            name: a.name,
            color: a.color,
            icon: a.icon,
            agent_via: a.agent_via,
            ..Default::default()
        }
    }
}

fn to_status(status: ProjectStatus) -> EnumValue<pb::ProjectStatus> {
    match status {
        ProjectStatus::Active => pb::ProjectStatus::PROJECT_STATUS_ACTIVE,
        ProjectStatus::Paused => pb::ProjectStatus::PROJECT_STATUS_PAUSED,
        ProjectStatus::Internal => pb::ProjectStatus::PROJECT_STATUS_INTERNAL,
        ProjectStatus::Done => pb::ProjectStatus::PROJECT_STATUS_DONE,
    }
    .into()
}

/// The rules check it by its name; one the contract does not know has none.
fn status(status: &EnumValue<pb::ProjectStatus>) -> &'static str {
    use pb::ProjectStatus::*;
    match status.as_known() {
        Some(PROJECT_STATUS_UNSPECIFIED | PROJECT_STATUS_ACTIVE) => ProjectStatus::Active.as_str(),
        Some(PROJECT_STATUS_PAUSED) => ProjectStatus::Paused.as_str(),
        Some(PROJECT_STATUS_INTERNAL) => ProjectStatus::Internal.as_str(),
        Some(PROJECT_STATUS_DONE) => ProjectStatus::Done.as_str(),
        None => "",
    }
}

fn to_entity(entity: MasterDataEntity) -> EnumValue<pb::MasterDataEntity> {
    match entity {
        MasterDataEntity::Customer => pb::MasterDataEntity::MASTER_DATA_ENTITY_CUSTOMER,
        MasterDataEntity::Project => pb::MasterDataEntity::MASTER_DATA_ENTITY_PROJECT,
        MasterDataEntity::Activity => pb::MasterDataEntity::MASTER_DATA_ENTITY_ACTIVITY,
    }
    .into()
}

fn manage(entity: MasterDataEntity) -> Ability {
    match entity {
        MasterDataEntity::Customer => Ability::CustomersManage,
        MasterDataEntity::Project => Ability::ProjectsManage,
        MasterDataEntity::Activity => Ability::ActivitiesManage,
    }
}

/// A row of the history; what an old snapshot does not say stays empty.
fn snapshot(entity: MasterDataEntity, id: &str, s: &Snapshot) -> pb::MasterDataSnapshot {
    use pb::master_data_snapshot::Row;
    let given = |field: &str| s.get(field).and_then(Value::as_str).map(str::to_owned);
    let text = |field: &str| given(field).unwrap_or_default();
    let id = id.to_owned();
    let agent_via = given("agentVia");
    let row = match entity {
        MasterDataEntity::Customer => Row::from(pb::Customer {
            id,
            name: text("name"),
            short_name: text("shortName"),
            city: text("city"),
            color: text("color"),
            initials: text("initials"),
            agent_via,
            ..Default::default()
        }),
        MasterDataEntity::Project => Row::from(pb::Project {
            id,
            title: text("title"),
            customer_id: given("customerId"),
            status: ProjectStatus::parse(&text("status")).map(to_status).unwrap_or_default(),
            budget_hours: s.get("budgetHours").and_then(Value::as_f64).unwrap_or_default(),
            billable: s.get("billable").and_then(Value::as_bool).unwrap_or_default(),
            lead: given("lead"),
            description: text("description"),
            agent_via,
            ..Default::default()
        }),
        MasterDataEntity::Activity => Row::from(pb::Activity {
            id,
            name: text("name"),
            color: text("color"),
            icon: given("icon"),
            agent_via,
            ..Default::default()
        }),
    };
    pb::MasterDataSnapshot { row: Some(row), ..Default::default() }
}

fn change(item: MdHistoryItem) -> pb::MasterDataChange {
    let c = item.change;
    let state = |s: Option<Json<Snapshot>>| s.map(|s| snapshot(c.entity.0, &c.row_id, &s));
    pb::MasterDataChange {
        seq: int32(c.seq),
        kind: change_kind(c.kind.0),
        at: instant(c.at),
        before: state(c.before).into(),
        after: state(c.after).into(),
        operation_id: c.op_id,
        via: c.via,
        key_name: item.key_name,
        actor_name: item.actor_name,
        revert_of: c.revert_of,
        revertible: item.revertible,
        ..Default::default()
    }
}

/// A broken master-data rule as an error of its field (specs/015 FR-023), so
/// the form shows it there: `fields` are the form's, the first one takes what
/// belongs to none.
fn field_error(e: Error, fields: &[&str]) -> ConnectError {
    let Some(rule) = rule(&e) else { return e.into() };
    let named = rule.detail.get("field").and_then(Value::as_str);
    let field = named.filter(|f| fields.contains(f)).or(fields.first().copied()).unwrap_or_default();
    let violation = pb::FieldViolation { field: field.to_owned(), ..Default::default() };
    ConnectError::new(ErrorCode::InvalidArgument, say(&rule.message))
        .with_detail(ErrorDetail::from_message("acta.entries.v1.FieldViolation", &violation))
}

const CUSTOMER: &[&str] = &["name", "shortName", "city", "color"];
const PROJECT: &[&str] = &["title", "customerId", "status", "budgetHours", "billable", "lead", "description"];
const ACTIVITY: &[&str] = &["name", "color"];

/// A row that is not there (any more).
fn gone(e: Error) -> Error {
    match rule(&e) {
        Some(rule) => Error::not_found(rule.message.clone()),
        None => e,
    }
}

fn org(org_id: Option<&String>) -> Result<&str> {
    org_id
        .map(String::as_str)
        .ok_or_else(|| Error::forbidden(Text::new("Keine Organisation", "No organisation")))
}

impl pb::MasterDataService for Area {
    async fn list(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::MasterDataServiceListRequest>,
    ) -> ServiceResult<pb::MasterDataServiceListResponse> {
        // Without an organisation there is nothing, and nothing changes.
        let Some(org_id) = actor(&ctx)?.org_id.as_deref() else {
            return Response::ok(pb::MasterDataServiceListResponse::default());
        };
        let data = load_master_data(&self.0, org_id, r.known_version).await?;
        fn rows<R, T: From<R>>(rows: Option<Vec<R>>) -> Vec<T> {
            rows.into_iter().flatten().map(T::from).collect()
        }
        Response::ok(pb::MasterDataServiceListResponse {
            unchanged: data.customers.is_none(),
            version: data.version,
            customers: rows(data.customers),
            projects: rows(data.projects),
            activities: rows(data.activities),
            ..Default::default()
        })
    }

    async fn history(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::MasterDataServiceHistoryRequest>,
    ) -> ServiceResult<pb::MasterDataServiceHistoryResponse> {
        use pb::MasterDataEntity::*;
        let org_id = org(actor(&ctx)?.org_id.as_ref())?;
        let entity = match r.entity.as_known() {
            Some(MASTER_DATA_ENTITY_CUSTOMER) => MasterDataEntity::Customer,
            Some(MASTER_DATA_ENTITY_PROJECT) => MasterDataEntity::Project,
            Some(MASTER_DATA_ENTITY_ACTIVITY) => MasterDataEntity::Activity,
            Some(MASTER_DATA_ENTITY_UNSPECIFIED) | None => {
                return Err(Error::invalid(Text::same("Invalid entity")).into());
            }
        };
        let changes = row_history(&self.0.db, org_id, entity, r.id).await?;
        Response::ok(pb::MasterDataServiceHistoryResponse {
            changes: changes.into_iter().map(change).collect(),
            ..Default::default()
        })
    }

    async fn revert(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::MasterDataServiceRevertRequest>,
    ) -> ServiceResult<pb::MasterDataServiceRevertResponse> {
        let me = actor(&ctx)?;
        let org_id = org(me.org_id.as_ref())?;
        let mut tx = self.0.db.begin().await.map_err(Error::from)?;
        let done = revert_master_data_operation(&mut tx, r.operation_id, &Writer::app(&me.id), |rows| {
            if rows.iter().any(|r| r.org_id != org_id) {
                return Err(Error::not_found(Text::new(
                    "Diese Änderung gibt es nicht.",
                    "This change does not exist.",
                )));
            }
            if !rows.iter().all(|r| me.can(manage(r.entity.0))) {
                return Err(Error::forbidden(Text::new(
                    "Dafür fehlt dir das Recht.",
                    "You do not have the right to do this.",
                )));
            }
            Ok(())
        })
        .await
        .map_err(|e| match rule(&e) {
            Some(r) if r.reason == AgentReason::NotFound => Error::not_found(r.message.clone()),
            Some(r) => Error::conflict(r.message.clone()),
            None => e,
        })?;
        tx.commit().await.map_err(Error::from)?;
        publish_master_data(&self.0, org_id).await;
        let removed = done.removed.into_iter().map(|(entity, id)| pb::RemovedRow {
            entity: to_entity(entity),
            id,
            ..Default::default()
        });
        Response::ok(pb::MasterDataServiceRevertResponse { removed: removed.collect(), ..Default::default() })
    }
}

impl pb::ProjectsService for Area {
    async fn get(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ProjectsServiceGetRequest>,
    ) -> ServiceResult<pb::ProjectsServiceGetResponse> {
        let limit = r.entry_limit.map(|n| i64::from(n.max(0)));
        let page = entries::of_project(&self.0, actor(&ctx)?, r.id, limit).await?;
        Response::ok(pb::ProjectsServiceGetResponse {
            entries: page.entries.into_iter().map(|e| listed(&self.0.zone, e)).collect(),
            people: page.people.into_iter().map(summary).collect(),
            spent_sec: int32(page.spent_sec),
            ..Default::default()
        })
    }

    async fn create(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ProjectsServiceCreateRequest>,
    ) -> ServiceResult<pb::ProjectsServiceCreateResponse> {
        let me = actor(&ctx)?;
        let input = ProjectInput {
            title: Some(r.title),
            customer_id: Some(r.customer_id),
            status: Some(status(&r.status)),
            budget_hours: Some(r.budget_hours),
            billable: Some(r.billable.unwrap_or(true)),
            lead: Some(r.lead),
            description: Some(r.description),
        };
        let row = write_master_data(&self.0, me.org()?, &Writer::app(&me.id), async |w| {
            master_data::create_project(w, &input).await
        })
        .await
        .map_err(|e| field_error(e, PROJECT))?;
        Response::ok(pb::ProjectsServiceCreateResponse {
            project: pb::Project::from(row).into(),
            ..Default::default()
        })
    }

    async fn update(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ProjectsServiceUpdateRequest>,
    ) -> ServiceResult<pb::ProjectsServiceUpdateResponse> {
        let me = actor(&ctx)?;
        let input = ProjectInput {
            title: Some(r.title),
            customer_id: Some(r.customer_id),
            status: Some(status(&r.status)),
            budget_hours: Some(r.budget_hours),
            billable: Some(r.billable.unwrap_or(true)),
            lead: Some(r.lead),
            description: Some(r.description),
        };
        let row = write_master_data(&self.0, me.org()?, &Writer::app(&me.id), async |w| {
            master_data::update_project(w, r.id, &input).await
        })
        .await
        .map_err(|e| field_error(e, PROJECT))?;
        Response::ok(pb::ProjectsServiceUpdateResponse {
            project: pb::Project::from(row).into(),
            ..Default::default()
        })
    }

    async fn delete(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ProjectsServiceDeleteRequest>,
    ) -> ServiceResult<pb::ProjectsServiceDeleteResponse> {
        let me = actor(&ctx)?;
        let documents = write_master_data(&self.0, me.org()?, &Writer::app(&me.id), async |w| {
            master_data::delete_project(w, r.id).await
        })
        .await
        .map_err(gone)?
        .ok_or_else(|| Error::new(Kind::Conflict, PROJECT_HAS_BOOKINGS))?;
        remove_document_files(&self.0, &documents).await;
        Response::ok(pb::ProjectsServiceDeleteResponse::default())
    }
}

impl pb::CustomersService for Area {
    async fn create(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::CustomersServiceCreateRequest>,
    ) -> ServiceResult<pb::CustomersServiceCreateResponse> {
        let me = actor(&ctx)?;
        let input = CustomerInput {
            name: Some(r.name),
            short_name: Some(r.short_name),
            city: Some(r.city),
            color: Some(r.color),
        };
        let row = write_master_data(&self.0, me.org()?, &Writer::app(&me.id), async |w| {
            master_data::create_customer(w, &input).await
        })
        .await
        .map_err(|e| field_error(e, CUSTOMER))?;
        Response::ok(pb::CustomersServiceCreateResponse {
            customer: pb::Customer::from(row).into(),
            ..Default::default()
        })
    }

    async fn update(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::CustomersServiceUpdateRequest>,
    ) -> ServiceResult<pb::CustomersServiceUpdateResponse> {
        let me = actor(&ctx)?;
        let input = CustomerInput {
            name: Some(r.name),
            short_name: Some(r.short_name),
            city: Some(r.city),
            color: Some(r.color),
        };
        let row = write_master_data(&self.0, me.org()?, &Writer::app(&me.id), async |w| {
            master_data::update_customer(w, r.id, &input).await
        })
        .await
        .map_err(|e| field_error(e, CUSTOMER))?;
        Response::ok(pb::CustomersServiceUpdateResponse {
            customer: pb::Customer::from(row).into(),
            ..Default::default()
        })
    }

    async fn delete(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::CustomersServiceDeleteRequest>,
    ) -> ServiceResult<pb::CustomersServiceDeleteResponse> {
        let me = actor(&ctx)?;
        write_master_data(&self.0, me.org()?, &Writer::app(&me.id), async |w| {
            master_data::delete_customer(w, r.id).await
        })
        .await
        .map_err(gone)?;
        Response::ok(pb::CustomersServiceDeleteResponse::default())
    }
}

impl pb::ActivitiesService for Area {
    async fn create(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ActivitiesServiceCreateRequest>,
    ) -> ServiceResult<pb::ActivitiesServiceCreateResponse> {
        let me = actor(&ctx)?;
        let input = ActivityInput { name: Some(r.name), color: Some(r.color) };
        let row = write_master_data(&self.0, me.org()?, &Writer::app(&me.id), async |w| {
            master_data::create_activity(w, &input, None).await
        })
        .await
        .map_err(|e| field_error(e, ACTIVITY))?;
        Response::ok(pb::ActivitiesServiceCreateResponse {
            activity: pb::Activity::from(row).into(),
            ..Default::default()
        })
    }

    async fn update(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ActivitiesServiceUpdateRequest>,
    ) -> ServiceResult<pb::ActivitiesServiceUpdateResponse> {
        let me = actor(&ctx)?;
        let input = ActivityInput { name: Some(r.name), color: Some(r.color) };
        let row = write_master_data(&self.0, me.org()?, &Writer::app(&me.id), async |w| {
            master_data::update_activity(w, r.id, &input).await
        })
        .await
        .map_err(|e| field_error(e, ACTIVITY))?;
        Response::ok(pb::ActivitiesServiceUpdateResponse {
            activity: pb::Activity::from(row).into(),
            ..Default::default()
        })
    }

    async fn delete(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ActivitiesServiceDeleteRequest>,
    ) -> ServiceResult<pb::ActivitiesServiceDeleteResponse> {
        let me = actor(&ctx)?;
        write_master_data(&self.0, me.org()?, &Writer::app(&me.id), async |w| {
            master_data::delete_activity(w, r.id).await
        })
        .await
        .map_err(gone)?;
        Response::ok(pb::ActivitiesServiceDeleteResponse::default())
    }
}
