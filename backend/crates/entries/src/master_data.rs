//! The only write path for customers, projects and activities (specs/015 R3):
//! the app's forms, the onboarding, the default activities of a new
//! organisation and agents. Each write runs in the caller's transaction, checks
//! the shared rules, keeps customer and lead inside the organisation, logs one
//! `master_data_changes` row per row with before and after, and sets the marker
//! `agent_via`. After the commit the caller tells the organisation
//! ([`publish_master_data`]).

use acta_platform::db::{self, AssertSqlSafe, Connection, DbError, Fetched, FromRow, Json, Pool};
use acta_platform::events::UserEvent;
use acta_platform::ids::new_id;
use acta_platform::storage::document_key;
use acta_platform::{App, Error, Result, now_ms};
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::Text;
use acta_rules::masterdata::{
    ActivityFields, ActivityInput, CustomerFields, CustomerInput, MasterDataEntity, ProjectFields,
    ProjectInput, ProjectStatus, Snapshot, activity_fields, customer_fields, project_fields,
};
use acta_rules::text;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::entry_history::ChangeKind;
use crate::entry_store::Writer;
use crate::{Named, broken};

/// A row as the tables have it.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct CustomerRow {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub city: String,
    pub color: String,
    pub initials: String,
    pub agent_via: Option<String>,
}

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct ProjectRow {
    pub id: String,
    pub title: String,
    pub customer_id: Option<String>,
    pub status: Named<ProjectStatus>,
    pub budget_hours: f64,
    pub billable: bool,
    pub lead: Option<String>,
    pub description: String,
    pub agent_via: Option<String>,
}

#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct ActivityRow {
    pub id: String,
    pub name: String,
    pub color: String,
    pub icon: Option<String>,
    pub agent_via: Option<String>,
}

/// What the three kinds have in common.
pub(crate) trait Row: Fetched {
    const ENTITY: MasterDataEntity;
    /// "Diesen Kunden", for "… gibt es in dieser Organisation nicht."
    const WHAT: Text;
    /// The field of a refusal that names the row.
    const ID_FIELD: &'static str;
    type Fields: Serialize + DeserializeOwned + Send + Sync;
    fn fields(&self) -> Self::Fields;
    /// Overwrites the row; logs nothing.
    fn store(
        tx: &mut Connection,
        id: &str,
        fields: &Self::Fields,
        agent_via: Option<&str>,
    ) -> impl Future<Output = Result<Self>> + Send;
    fn agent_via(&self) -> Option<&str>;
}

impl Row for CustomerRow {
    const ENTITY: MasterDataEntity = MasterDataEntity::Customer;
    const WHAT: Text = Text::new("Diesen Kunden", "This customer");
    const ID_FIELD: &'static str = "customerId";
    type Fields = CustomerFields;
    async fn store(
        tx: &mut Connection,
        id: &str,
        f: &CustomerFields,
        agent_via: Option<&str>,
    ) -> Result<Self> {
        store_customer(tx, id, f, agent_via).await
    }
    fn fields(&self) -> CustomerFields {
        CustomerFields {
            name: self.name.clone(),
            short_name: self.short_name.clone(),
            city: self.city.clone(),
            color: self.color.clone(),
            initials: self.initials.clone(),
        }
    }
    fn agent_via(&self) -> Option<&str> {
        self.agent_via.as_deref()
    }
}

impl Row for ProjectRow {
    const ENTITY: MasterDataEntity = MasterDataEntity::Project;
    const WHAT: Text = Text::new("Dieses Projekt", "This project");
    const ID_FIELD: &'static str = "projectId";
    type Fields = ProjectFields;
    async fn store(
        tx: &mut Connection,
        id: &str,
        f: &ProjectFields,
        agent_via: Option<&str>,
    ) -> Result<Self> {
        store_project(tx, id, f, agent_via).await
    }
    fn fields(&self) -> ProjectFields {
        ProjectFields {
            title: self.title.clone(),
            customer_id: self.customer_id.clone(),
            status: self.status.0,
            budget_hours: self.budget_hours,
            billable: self.billable,
            lead: self.lead.clone(),
            description: self.description.clone(),
        }
    }
    fn agent_via(&self) -> Option<&str> {
        self.agent_via.as_deref()
    }
}

impl Row for ActivityRow {
    const ENTITY: MasterDataEntity = MasterDataEntity::Activity;
    const WHAT: Text = Text::new("Diese Tätigkeit", "This activity");
    const ID_FIELD: &'static str = "activityId";
    type Fields = ActivityFields;
    async fn store(
        tx: &mut Connection,
        id: &str,
        f: &ActivityFields,
        agent_via: Option<&str>,
    ) -> Result<Self> {
        store_activity(tx, id, f, agent_via).await
    }
    fn fields(&self) -> ActivityFields {
        ActivityFields { name: self.name.clone(), color: self.color.clone(), icon: self.icon.clone() }
    }
    fn agent_via(&self) -> Option<&str> {
        self.agent_via.as_deref()
    }
}

/// Table and columns of a kind, in the order of the row above.
pub(crate) fn table(entity: MasterDataEntity) -> (&'static str, &'static str) {
    match entity {
        MasterDataEntity::Customer => ("customers", "id, name, short_name, city, color, initials, agent_via"),
        MasterDataEntity::Project => (
            "projects",
            "id, title, customer_id, status, budget_hours, billable, lead, description, agent_via",
        ),
        MasterDataEntity::Activity => ("activities", "id, name, color, icon, agent_via"),
    }
}

/// One write: inside `tx`, for `org_id`, by `writer`, as part of `operation_id`,
/// which every row of one action shares.
pub struct MdWrite<'a> {
    pub tx: &'a mut Connection,
    pub org_id: &'a str,
    pub writer: &'a Writer,
    pub operation_id: String,
}

/// A fresh write context.
pub fn md_write<'a>(tx: &'a mut Connection, org_id: &'a str, writer: &'a Writer) -> MdWrite<'a> {
    MdWrite { tx, org_id, writer, operation_id: new_id("op") }
}

/// The history's form of a row: its compared fields plus `agentVia`.
fn snap(fields: &impl Serialize, agent_via: Option<&str>) -> Result<Snapshot> {
    let Value::Object(mut snapshot) = serde_json::to_value(fields)? else {
        return Err(Error::fault("master data that is no object"));
    };
    snapshot.insert("agentVia".to_owned(), agent_via.into());
    Ok(snapshot)
}

pub(crate) fn snapshot_of_row<R: Row>(row: &R) -> Result<Snapshot> {
    snap(&row.fields(), row.agent_via())
}

pub(crate) async fn log(
    w: &mut MdWrite<'_>,
    entity: MasterDataEntity,
    row_id: &str,
    kind: ChangeKind,
    before: Option<Snapshot>,
    after: Option<Snapshot>,
) -> Result<()> {
    db::query(
        "insert into master_data_changes
           (op_id, org_id, entity, row_id, kind, at, actor_id, via, key_id, revert_of, before, after)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(&w.operation_id)
    .bind(w.org_id)
    .bind(entity.as_str())
    .bind(row_id)
    .bind(match kind {
        ChangeKind::Created => "created",
        ChangeKind::Updated => "updated",
        ChangeKind::Deleted => "deleted",
    })
    .bind(now_ms())
    .bind(&w.writer.user_id)
    .bind(&w.writer.via)
    .bind(&w.writer.key_id)
    .bind(&w.writer.revert_of)
    .bind(before.map(Json))
    .bind(after.map(Json))
    .execute(&mut *w.tx)
    .await?;
    Ok(())
}

fn not_found(what: &Text, field: &str, id: &str) -> AgentRuleError {
    let message = what.within(
        |what| format!("{what} gibt es in dieser Organisation nicht."),
        |what| format!("{what} does not exist in this organisation."),
    );
    broken(AgentReason::NotFound, message).with("field", field).with("id", id)
}

/// The customer must belong to the organisation (FR-023). `FOR KEY SHARE`
/// keeps it until the commit, so a concurrent delete waits instead of failing
/// this write on the foreign key; take it before the project's lock (a customer
/// delete locks the customer first, then its projects).
async fn assert_customer(w: &mut MdWrite<'_>, customer_id: Option<&str>) -> Result<()> {
    let Some(id) = customer_id.filter(|id| !id.is_empty()) else { return Ok(()) };
    let row: Option<(i32,)> =
        db::query_as("select 1 from customers where id = $1 and org_id = $2 for key share")
            .bind(id)
            .bind(w.org_id)
            .fetch_optional(&mut *w.tx)
            .await?;
    row.map(|_| ()).ok_or_else(|| not_found(&CustomerRow::WHAT, CustomerRow::ID_FIELD, id).into())
}

/// The lead must be a member of the organisation (FR-023).
async fn assert_lead(w: &mut MdWrite<'_>, lead: Option<&str>) -> Result<()> {
    let Some(id) = lead else { return Ok(()) };
    let row: Option<(i32,)> = db::query_as("select 1 from memberships where user_id = $1 and org_id = $2")
        .bind(id)
        .bind(w.org_id)
        .fetch_optional(&mut *w.tx)
        .await?;
    row.map(|_| ()).ok_or_else(|| not_found(&Text::new("Diese Person", "This person"), "lead", id).into())
}

/// An agent's create is refused when a row of the same name exists (R6);
/// creates in one organisation are checked one after the other.
pub async fn assert_no_duplicate(
    w: &mut MdWrite<'_>,
    entity: MasterDataEntity,
    name: &str,
    customer_id: Option<&str>,
) -> Result<()> {
    db::lock(w.tx, &[format!("md:{}", w.org_id)]).await?;
    // Both sides lowered by the database, so its collation decides alike (R6).
    // Projects of different customers may share a title.
    macro_rules! same_name {
        ($name:literal, $from:literal, $more:literal) => {
            db::sql(
                concat!(
                    "select id, ",
                    $name,
                    " from ",
                    $from,
                    " where org_id = $1 and lower(trim(",
                    $name,
                    ")) = lower(trim($2)) ",
                    $more,
                    " order by id limit 1"
                ),
                concat!(
                    "select id, ",
                    $name,
                    " from ",
                    $from,
                    " where org_id = $1 and trim(",
                    $name,
                    ") = trim($2) collate nocase_unicode ",
                    $more,
                    " order by id limit 1"
                ),
            )
        };
    }
    let sql = match entity {
        MasterDataEntity::Customer => same_name!("name", "customers", ""),
        MasterDataEntity::Project => {
            same_name!("title", "projects", "and coalesce(customer_id, '') = coalesce($3, '')")
        }
        MasterDataEntity::Activity => same_name!("name", "activities", ""),
    };
    let mut query = db::query_as(sql).bind(w.org_id).bind(name);
    if entity == MasterDataEntity::Project {
        query = query.bind(customer_id);
    }
    let existing: Option<(String, String)> = query.fetch_optional(&mut *w.tx).await?;
    match existing {
        Some((id, name)) => {
            Err(broken(AgentReason::Duplicate, text!("„{name}“ gibt es schon.", "“{name}” exists already."))
                .with("entity", entity.as_str())
                .with("id", id)
                .with("name", name)
                .into())
        }
        None => Ok(()),
    }
}

/// A row of the organisation, under lock when asked for.
pub(crate) async fn find<R: Row>(
    db: &mut Connection,
    org_id: &str,
    id: &str,
    lock: bool,
) -> Result<Option<R>> {
    let (table, columns) = table(R::ENTITY);
    let lock = if lock { "for update" } else { "" };
    let sql = format!("select {columns} from {table} where id = $1 and org_id = $2 {lock}");
    Ok(db::query_as(AssertSqlSafe(sql)).bind(id).bind(org_id).fetch_optional(db).await?)
}

async fn lock<R: Row>(w: &mut MdWrite<'_>, id: &str) -> Result<R> {
    let row = find(w.tx, w.org_id, id, true).await?;
    row.ok_or_else(|| not_found(&R::WHAT, R::ID_FIELD, id).into())
}

/// Logs what `store` wrote in place of `current`.
async fn log_update<R: Row>(w: &mut MdWrite<'_>, id: &str, current: &R, row: &R) -> Result<()> {
    let (before, after) = (snapshot_of_row(current)?, snapshot_of_row(row)?);
    log(w, R::ENTITY, id, ChangeKind::Updated, Some(before), Some(after)).await
}

// ── Customers ────────────────────────────────────────────────────────────────

pub async fn create_customer(w: &mut MdWrite<'_>, input: &CustomerInput<'_>) -> Result<CustomerRow> {
    let f = customer_fields(None, input)?;
    let row: CustomerRow = db::query_as(
        "insert into customers (id, org_id, name, short_name, city, color, initials, agent_via)
         values ($1, $2, $3, $4, $5, $6, $7, $8)
         returning id, name, short_name, city, color, initials, agent_via",
    )
    .bind(new_id("cust"))
    .bind(w.org_id)
    .bind(f.name)
    .bind(f.short_name)
    .bind(f.city)
    .bind(f.color)
    .bind(f.initials)
    .bind(w.writer.agent_via())
    .fetch_one(&mut *w.tx)
    .await?;
    let after = snapshot_of_row(&row)?;
    log(w, MasterDataEntity::Customer, &row.id, ChangeKind::Created, None, Some(after)).await?;
    Ok(row)
}

async fn store_customer(
    tx: &mut Connection,
    id: &str,
    f: &CustomerFields,
    agent_via: Option<&str>,
) -> Result<CustomerRow> {
    Ok(db::query_as(
        "update customers set name = $2, short_name = $3, city = $4, color = $5, initials = $6, agent_via = $7
         where id = $1 returning id, name, short_name, city, color, initials, agent_via",
    )
    .bind(id)
    .bind(&f.name)
    .bind(&f.short_name)
    .bind(&f.city)
    .bind(&f.color)
    .bind(&f.initials)
    .bind(agent_via)
    .fetch_one(tx)
    .await?)
}

pub async fn update_customer(
    w: &mut MdWrite<'_>,
    id: &str,
    input: &CustomerInput<'_>,
) -> Result<CustomerRow> {
    let current: CustomerRow = lock(w, id).await?;
    let before = current.fields();
    let fields = customer_fields(Some(&before), input)?;
    // Nothing changed: no row, no marker, as if not saved (data-model).
    if fields == before {
        return Ok(current);
    }
    let row = store_customer(w.tx, id, &fields, w.writer.agent_via()).await?;
    log_update(w, id, &current, &row).await?;
    Ok(row)
}

/// Deletes a customer; its projects lose it, and each such change is logged too.
pub async fn delete_customer(w: &mut MdWrite<'_>, id: &str) -> Result<()> {
    let current: CustomerRow = lock(w, id).await?;
    let affected: Vec<ProjectRow> = db::query_as(
        "select id, title, customer_id, status, budget_hours, billable, lead, description, agent_via
         from projects where customer_id = $1 and org_id = $2 order by id for update",
    )
    .bind(id)
    .bind(w.org_id)
    .fetch_all(&mut *w.tx)
    .await?;
    for project in affected {
        let fields = ProjectFields { customer_id: None, ..project.fields() };
        let row = store_project(w.tx, &project.id, &fields, w.writer.agent_via()).await?;
        log_update(w, &project.id, &project, &row).await?;
    }
    db::query("delete from customers where id = $1").bind(id).execute(&mut *w.tx).await?;
    let before = snapshot_of_row(&current)?;
    log(w, MasterDataEntity::Customer, id, ChangeKind::Deleted, Some(before), None).await
}

// ── Projects ─────────────────────────────────────────────────────────────────

pub async fn create_project(w: &mut MdWrite<'_>, input: &ProjectInput<'_>) -> Result<ProjectRow> {
    let f = project_fields(None, input)?;
    assert_customer(w, f.customer_id.as_deref()).await?;
    assert_lead(w, f.lead.as_deref()).await?;
    let row: ProjectRow = db::query_as(
        "insert into projects
           (id, org_id, title, customer_id, status, budget_hours, billable, lead, description, agent_via)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         returning id, title, customer_id, status, budget_hours, billable, lead, description, agent_via",
    )
    .bind(new_id("p"))
    .bind(w.org_id)
    .bind(f.title)
    .bind(f.customer_id)
    .bind(f.status.as_str())
    .bind(f.budget_hours)
    .bind(f.billable)
    .bind(f.lead)
    .bind(f.description)
    .bind(w.writer.agent_via())
    .fetch_one(&mut *w.tx)
    .await?;
    let after = snapshot_of_row(&row)?;
    log(w, MasterDataEntity::Project, &row.id, ChangeKind::Created, None, Some(after)).await?;
    Ok(row)
}

async fn store_project(
    tx: &mut Connection,
    id: &str,
    f: &ProjectFields,
    agent_via: Option<&str>,
) -> Result<ProjectRow> {
    Ok(db::query_as(
        "update projects set title = $2, customer_id = $3, status = $4, budget_hours = $5, billable = $6,
           lead = $7, description = $8, agent_via = $9
         where id = $1
         returning id, title, customer_id, status, budget_hours, billable, lead, description, agent_via",
    )
    .bind(id)
    .bind(&f.title)
    .bind(&f.customer_id)
    .bind(f.status.as_str())
    .bind(f.budget_hours)
    .bind(f.billable)
    .bind(&f.lead)
    .bind(&f.description)
    .bind(agent_via)
    .fetch_one(tx)
    .await?)
}

pub async fn update_project(w: &mut MdWrite<'_>, id: &str, input: &ProjectInput<'_>) -> Result<ProjectRow> {
    assert_customer(w, input.customer_id.flatten().map(str::trim)).await?;
    let current: ProjectRow = lock(w, id).await?;
    let before = current.fields();
    let fields = project_fields(Some(&before), input)?;
    if fields.lead != before.lead {
        assert_lead(w, fields.lead.as_deref()).await?;
    }
    // Nothing changed: no row, no marker, as if not saved (data-model).
    if fields == before {
        return Ok(current);
    }
    let row = store_project(w.tx, id, &fields, w.writer.agent_via()).await?;
    log_update(w, id, &current, &row).await?;
    Ok(row)
}

/// Deletes a project unless it has bookings (the database refuses those, no
/// check-then-delete race). Returns the ids of its documents, whose files the
/// caller removes after the commit ([`remove_document_files`]), or `None` when
/// it has bookings.
pub async fn delete_project(w: &mut MdWrite<'_>, id: &str) -> Result<Option<Vec<String>>> {
    let current: ProjectRow = lock(w, id).await?;
    let documents: Vec<String> =
        db::query_scalar("select id from documents where project_id = $1 order by id")
            .bind(id)
            .fetch_all(&mut *w.tx)
            .await?;
    let mut savepoint = w.tx.begin().await?;
    let deleted = db::query("delete from projects where id = $1").bind(id).execute(&mut *savepoint).await;
    match deleted.map_err(Error::from) {
        Ok(_) => savepoint.commit().await?,
        Err(e) => {
            savepoint.rollback().await?;
            return if e.is_foreign_key_violation() { Ok(None) } else { Err(e) };
        }
    }
    let before = snapshot_of_row(&current)?;
    log(w, MasterDataEntity::Project, id, ChangeKind::Deleted, Some(before), None).await?;
    Ok(Some(documents))
}

/// Removes the files of deleted documents; after the commit. A file that stays
/// behind is only garbage.
pub async fn remove_document_files(app: &App, ids: &[String]) {
    for id in ids {
        if let Err(e) = app.storage.delete(&document_key(id)).await {
            tracing::warn!(document = id, error = %e, "file of a deleted document not removed");
        }
    }
}

// ── Activities ───────────────────────────────────────────────────────────────

/// `id`: only for the activities a new organisation starts with.
pub async fn create_activity(
    w: &mut MdWrite<'_>,
    input: &ActivityInput<'_>,
    id: Option<String>,
) -> Result<ActivityRow> {
    let f = activity_fields(None, input)?;
    let row: ActivityRow = db::query_as(
        "insert into activities (id, org_id, name, color, icon, agent_via) values ($1, $2, $3, $4, $5, $6)
         returning id, name, color, icon, agent_via",
    )
    .bind(id.unwrap_or_else(|| new_id("act")))
    .bind(w.org_id)
    .bind(f.name)
    .bind(f.color)
    .bind(f.icon)
    .bind(w.writer.agent_via())
    .fetch_one(&mut *w.tx)
    .await?;
    let after = snapshot_of_row(&row)?;
    log(w, MasterDataEntity::Activity, &row.id, ChangeKind::Created, None, Some(after)).await?;
    Ok(row)
}

async fn store_activity(
    tx: &mut Connection,
    id: &str,
    f: &ActivityFields,
    agent_via: Option<&str>,
) -> Result<ActivityRow> {
    Ok(db::query_as(
        "update activities set name = $2, color = $3, icon = $4, agent_via = $5
         where id = $1 returning id, name, color, icon, agent_via",
    )
    .bind(id)
    .bind(&f.name)
    .bind(&f.color)
    .bind(&f.icon)
    .bind(agent_via)
    .fetch_one(tx)
    .await?)
}

pub async fn update_activity(
    w: &mut MdWrite<'_>,
    id: &str,
    input: &ActivityInput<'_>,
) -> Result<ActivityRow> {
    let current: ActivityRow = lock(w, id).await?;
    let before = current.fields();
    let fields = activity_fields(Some(&before), input)?;
    // Nothing changed: no row, no marker, as if not saved (data-model).
    if fields == before {
        return Ok(current);
    }
    let row = store_activity(w.tx, id, &fields, w.writer.agent_via()).await?;
    log_update(w, id, &current, &row).await?;
    Ok(row)
}

pub async fn delete_activity(w: &mut MdWrite<'_>, id: &str) -> Result<()> {
    let current: ActivityRow = lock(w, id).await?;
    db::query("delete from activities where id = $1").bind(id).execute(&mut *w.tx).await?;
    let before = snapshot_of_row(&current)?;
    log(w, MasterDataEntity::Activity, id, ChangeKind::Deleted, Some(before), None).await
}

// ── Reading ──────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct MasterData {
    /// Changes with every write to the organisation's master data.
    pub version: String,
    /// `None`: the version is the one the caller knows. Else each by name.
    pub customers: Option<Vec<CustomerRow>>,
    pub projects: Option<Vec<ProjectRow>>,
    pub activities: Option<Vec<ActivityRow>>,
}

/// Customers, projects and activities of an organisation, or only the version
/// when it is still `known`. The version is read first: rows that changed in
/// between are newer than it, and whoever holds it only asks once more.
pub async fn load_master_data(app: &App, org_id: &str, known: Option<&str>) -> Result<MasterData> {
    // The highest `seq` alone could miss a write that took its number earlier
    // and committed later; with it the count goes up. A deleted account leaves
    // its projects without a lead and logs nothing: hence the leads.
    let version: String = db::query_scalar(
        "select $1 || ':' || coalesce(max(seq), 0) || '-' || count(*) || '-'
                || (select count(lead) from projects where org_id = $1)
         from master_data_changes where org_id = $1",
    )
    .bind(org_id)
    .fetch_one(&app.db)
    .await?;
    if known == Some(version.as_str()) {
        return Ok(MasterData { version, customers: None, projects: None, activities: None });
    }
    async fn list<R: Row>(db: &Pool, org_id: &str, name: &str) -> Result<Option<Vec<R>>> {
        let (table, columns) = table(R::ENTITY);
        let sql = format!("select {columns} from {table} where org_id = $1 order by {name}, id");
        Ok(Some(db::query_as(AssertSqlSafe(sql)).bind(org_id).fetch_all(db).await?))
    }
    let (customers, projects, activities) = tokio::try_join!(
        list(&app.db, org_id, "name"),
        list(&app.db, org_id, "title"),
        list(&app.db, org_id, "name"),
    )?;
    Ok(MasterData { version, customers, projects, activities })
}

/// Every member's open pages reload their master data (R8); call after the
/// commit. A failure is logged: the write has happened.
pub async fn publish_master_data(app: &App, org_id: &str) {
    let members: Result<Vec<String>, DbError> =
        db::query_scalar("select user_id from memberships where org_id = $1 order by user_id")
            .bind(org_id)
            .fetch_all(&app.db)
            .await;
    match members {
        Ok(ids) => app.events.publish_all(&ids, UserEvent::Masterdata).await,
        Err(e) => tracing::error!(error = %e, "master data: publish failed"),
    }
}

/// One master-data write in its own transaction, published after the commit.
pub async fn write_master_data<T>(
    app: &App,
    org_id: &str,
    writer: &Writer,
    write: impl AsyncFnOnce(&mut MdWrite<'_>) -> Result<T>,
) -> Result<T> {
    let mut tx = app.db.begin().await?;
    let result = write(&mut md_write(&mut tx, org_id, writer)).await?;
    tx.commit().await?;
    publish_master_data(app, org_id).await;
    Ok(result)
}
