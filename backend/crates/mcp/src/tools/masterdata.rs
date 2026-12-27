//! Master data over MCP (specs/015): every key reads customers, projects and
//! activities; with the right "Stammdaten" it creates and changes them through
//! the one write path (`master_data`). Nothing is deleted here.

use acta_entries::master_data::{
    ActivityRow, CustomerRow, MdWrite, assert_no_duplicate, create_activity, create_customer, create_project,
    md_write, publish_master_data, update_activity, update_customer, update_project,
};
use acta_platform::db::{self, Connection, Executor, FromRow};
use acta_platform::{Error, Result};
use acta_rules::agent::text::{cut, utf16_len};
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::Text;
use acta_rules::masterdata::{ActivityInput, CustomerInput, MasterDataEntity, ProjectInput};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, done, present};
use crate::shape::{answer, decode_offset, encode_offset, number};

const LIST_DESCRIPTION_CAP: usize = 300;
const MAX_PAGE: i64 = 100;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Projects {
    #[serde(default)]
    include_inactive: bool,
    customer_id: Option<String>,
    status: Option<String>,
    limit: Option<i64>,
    cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OneProject {
    project_id: String,
}

/// The fields of a new customer, or with `customerId` the changed ones.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Customer {
    request_id: String,
    customer_id: Option<String>,
    name: Option<String>,
    short_name: Option<String>,
    city: Option<String>,
    color: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    request_id: String,
    project_id: Option<String>,
    title: Option<String>,
    #[serde(default, deserialize_with = "present")]
    customer_id: Option<Option<String>>,
    status: Option<String>,
    budget_hours: Option<f64>,
    billable: Option<bool>,
    /// `"me"` or null.
    #[serde(default, deserialize_with = "present")]
    lead: Option<Option<String>>,
    description: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    request_id: String,
    activity_id: Option<String>,
    name: Option<String>,
    color: Option<String>,
}

fn agent_of(via: Option<&str>) -> Value {
    via.filter(|via| !via.is_empty()).map_or(Value::Null, |via| json!({ "via": via }))
}

pub fn customer_view(row: &CustomerRow, project_count: Option<i64>) -> Value {
    let mut view = json!({
        "id": row.id, "name": row.name, "shortName": row.short_name, "city": row.city, "color": row.color,
    });
    if let Some(count) = project_count {
        view["projectCount"] = count.into();
    }
    view["agent"] = agent_of(row.agent_via.as_deref());
    view
}

pub fn activity_view(row: &ActivityRow) -> Value {
    json!({ "id": row.id, "name": row.name, "color": row.color, "agent": agent_of(row.agent_via.as_deref()) })
}

/// Which projects of the organisation; `id` keeps the whole description.
#[derive(Default)]
struct Which<'a> {
    id: Option<&'a str>,
    status: Option<Vec<&'a str>>,
    customer_id: Option<&'a str>,
    limit: Option<i64>,
    offset: i64,
}

fn row_missing() -> Error {
    Error::fault("a create without its name")
}

impl Call<'_> {
    /// Projects as the tools show them, by customer and title.
    async fn project_views(&self, db: impl Executor<'_>, which: Which<'_>) -> Result<Vec<Value>> {
        #[derive(FromRow)]
        struct Row {
            id: String,
            title: String,
            customer: Option<String>,
            customer_id: Option<String>,
            status: String,
            billable: bool,
            budget_hours: f64,
            booked_sec: i64,
            lead: Option<String>,
            lead_name: Option<String>,
            description: String,
            agent_via: Option<String>,
        }
        let rows: Vec<Row> = db::query_as(
            "select p.id, p.title, c.name as customer, p.customer_id, p.status, p.billable, p.budget_hours,
                    (select coalesce(sum(e.duration_sec), 0) from time_entries e where e.project_id = p.id)::bigint
                      as booked_sec,
                    p.lead, u.first_name || ' ' || u.last_name as lead_name, p.description, p.agent_via
             from projects p
             left join customers c on c.id = p.customer_id
             left join users u on u.id = p.lead
             where p.org_id = $1 and ($2::text is null or p.id = $2)
               and ($3::text[] is null or p.status = any($3)) and ($4::text is null or p.customer_id = $4)
             order by c.name asc nulls first, p.title, p.id
             limit $5 offset $6",
        )
        .bind(self.p.org_id())
        .bind(which.id)
        .bind(which.status)
        .bind(which.customer_id)
        .bind(which.limit)
        .bind(which.offset)
        .fetch_all(db)
        .await?;
        let view = |r: Row| {
            let long = which.id.is_none() && utf16_len(&r.description) > LIST_DESCRIPTION_CAP;
            json!({
                "id": r.id,
                "title": r.title,
                "customer": r.customer,
                "customerId": r.customer_id,
                "status": r.status,
                "billable": r.billable,
                "budgetHours": number(r.budget_hours),
                "bookedHours": number((r.booked_sec as f64 / 36.0).round() / 100.0),
                "lead": r.lead_name.as_deref().map(str::trim),
                "leadIsMe": r.lead.as_deref() == Some(self.p.user_id()),
                "description": if long { cut(&r.description, LIST_DESCRIPTION_CAP) } else { &r.description },
                "descriptionCut": long,
                "agent": agent_of(r.agent_via.as_deref()),
            })
        };
        Ok(rows.into_iter().map(view).collect())
    }

    pub async fn project_view(&self, db: impl Executor<'_>, id: &str) -> Result<Value> {
        let view = self.project_views(db, Which { id: Some(id), ..Default::default() }).await?.pop();
        view.ok_or_else(|| {
            AgentRuleError::new(
                AgentReason::NotFound,
                Text::new("Dieses Projekt gibt es nicht.", "This project does not exist."),
            )
            .with("projectId", id)
            .into()
        })
    }

    pub async fn list_projects(&self, args: Projects) -> Result<Value> {
        let offset = args.cursor.as_deref().filter(|c| !c.is_empty()).map_or(Ok(0), decode_offset)?;
        // Callers of the earlier list_projects pass neither and get everything (US2-1).
        let paged = args.limit.is_some() || args.cursor.is_some();
        let limit = args.limit.unwrap_or(MAX_PAGE);
        let which = Which {
            id: None,
            status: match args.status.as_deref() {
                Some(status) => Some(vec![status]),
                None => (!args.include_inactive).then(|| vec!["active", "internal"]),
            },
            customer_id: args.customer_id.as_deref(),
            limit: paged.then_some(limit + 1),
            offset,
        };
        let activities = db::query_as("select id, name from activities where org_id = $1 order by name, id")
            .bind(self.p.org_id())
            .fetch_all(&self.app.db);
        let activities = async { Ok::<Vec<(String, String)>, Error>(activities.await?) };
        let (mut projects, activities) =
            tokio::try_join!(self.project_views(&self.app.db, which), activities)?;
        let more = paged && projects.len() as i64 > limit;
        if more {
            projects.pop();
        }
        let activities: Vec<Value> =
            activities.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect();
        Ok(answer(json!({
            "projects": projects,
            "activities": activities,
            "nextCursor": more.then(|| encode_offset(offset + limit)),
        })))
    }

    pub async fn get_project(&self, args: OneProject) -> Result<Value> {
        Ok(answer(json!({ "project": self.project_view(&self.app.db, &args.project_id).await? })))
    }

    pub async fn list_customers(&self) -> Result<Value> {
        #[derive(FromRow)]
        struct Row {
            #[sqlx(flatten)]
            customer: CustomerRow,
            projects: i64,
        }
        let rows: Vec<Row> = db::query_as(
            "select c.id, c.name, c.short_name, c.city, c.color, c.initials, c.agent_via,
                    count(p.id) as projects
             from customers c left join projects p on p.customer_id = c.id and p.org_id = c.org_id
             where c.org_id = $1 group by c.id order by c.name, c.id",
        )
        .bind(self.p.org_id())
        .fetch_all(&self.app.db)
        .await?;
        let views: Vec<Value> = rows.iter().map(|r| customer_view(&r.customer, Some(r.projects))).collect();
        Ok(answer(json!({ "customers": views })))
    }

    pub async fn list_activities(&self) -> Result<Value> {
        let rows: Vec<ActivityRow> = db::query_as(
            "select id, name, color, icon, agent_via from activities where org_id = $1 order by name, id",
        )
        .bind(self.p.org_id())
        .fetch_all(&self.app.db)
        .await?;
        Ok(answer(json!({ "activities": rows.iter().map(activity_view).collect::<Vec<_>>() })))
    }

    /// One write of master data, told to the organisation afterwards.
    async fn master_data(
        &self,
        request_id: &str,
        tool: &str,
        body: impl AsyncFnOnce(&mut MdWrite<'_>) -> Result<Value>,
    ) -> Result<Value> {
        let writer = self.writer();
        let write = async |tx: &mut Connection| body(&mut md_write(tx, self.p.org_id(), &writer)).await;
        let result = self.write(request_id, tool, None, write).await?;
        if done(&result) {
            publish_master_data(self.app, self.p.org_id()).await;
        }
        Ok(answer(result))
    }

    pub async fn customer(&self, tool: &str, args: Customer) -> Result<Value> {
        let input = CustomerInput {
            name: args.name.as_deref(),
            short_name: args.short_name.as_deref(),
            city: args.city.as_deref(),
            color: args.color.as_deref(),
        };
        self.master_data(&args.request_id, tool, async |w: &mut MdWrite<'_>| {
            let row = match &args.customer_id {
                Some(id) => update_customer(w, id, &input).await?,
                None => {
                    let name = input.name.ok_or_else(row_missing)?;
                    assert_no_duplicate(w, MasterDataEntity::Customer, name, None).await?;
                    create_customer(w, &input).await?
                }
            };
            Ok(json!({ "ok": true, "customer": customer_view(&row, None), "operationId": w.operation_id }))
        })
        .await
    }

    pub async fn project(&self, tool: &str, args: Project) -> Result<Value> {
        let input = ProjectInput {
            title: args.title.as_deref(),
            customer_id: args.customer_id.as_ref().map(Option::as_deref),
            status: args.status.as_deref(),
            budget_hours: args.budget_hours,
            billable: args.billable,
            lead: args.lead.as_ref().map(|lead| lead.as_ref().map(|_| self.p.user_id())),
            description: args.description.as_deref(),
        };
        self.master_data(&args.request_id, tool, async |w: &mut MdWrite<'_>| {
            let row = match &args.project_id {
                Some(id) => update_project(w, id, &input).await?,
                None => {
                    let title = input.title.ok_or_else(row_missing)?;
                    let customer_id = input.customer_id.flatten();
                    assert_no_duplicate(w, MasterDataEntity::Project, title, customer_id).await?;
                    create_project(w, &input).await?
                }
            };
            let project = self.project_view(&mut *w.tx, &row.id).await?;
            Ok(json!({ "ok": true, "project": project, "operationId": w.operation_id }))
        })
        .await
    }

    pub async fn activity(&self, tool: &str, args: Activity) -> Result<Value> {
        let input = ActivityInput { name: args.name.as_deref(), color: args.color.as_deref() };
        self.master_data(&args.request_id, tool, async |w: &mut MdWrite<'_>| {
            let row = match &args.activity_id {
                Some(id) => update_activity(w, id, &input).await?,
                None => {
                    let name = input.name.ok_or_else(row_missing)?;
                    assert_no_duplicate(w, MasterDataEntity::Activity, name, None).await?;
                    create_activity(w, &input, None).await?
                }
            };
            Ok(json!({ "ok": true, "activity": activity_view(&row), "operationId": w.operation_id }))
        })
        .await
    }
}
