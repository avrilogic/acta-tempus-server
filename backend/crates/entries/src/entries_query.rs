//! Reading time entries: the entries themselves, and their sums for the pages
//! that show none.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use acta_platform::db::{self, Builder, Executor, FromRow};
use acta_platform::zone::{Midnight, Zone};
use acta_platform::{Actor, Result};
use acta_rules::permissions::Ability;

use crate::entry_store::{EntryRow, entry_columns};

#[derive(Clone, Copy, Debug, Default)]
pub struct EntryFilter<'a> {
    /// Entries that start at or after this instant.
    pub from: Option<i64>,
    /// Exclusive.
    pub to: Option<i64>,
    /// Only the person's own; who may not read all entries gets no others anyway.
    pub mine: bool,
    pub project_id: Option<&'a str>,
}

impl EntryFilter<'_> {
    /// `from … where …` over `time_entries e`, scoped to the organisation. Only
    /// the conditions that apply, so that each has its own plan.
    fn push(&self, sql: &mut Builder, me: &Actor, org_id: &str) {
        sql.push(" from time_entries e join projects p on p.id = e.project_id where p.org_id = ");
        sql.push_bind(org_id);
        if let Some(id) = self.project_id {
            sql.push(" and e.project_id = ").push_bind(id);
        }
        if self.mine || !me.can(Ability::EntriesReadAll) {
            sql.push(" and e.user_id = ").push_bind(me.id.as_str());
        }
        if let Some(from) = self.from {
            sql.push(" and e.date >= ").push_bind(Midnight(from));
        }
        if let Some(to) = self.to {
            sql.push(" and e.date < ").push_bind(Midnight(to));
        }
    }
}

#[derive(Clone, Debug, FromRow)]
pub struct ListedEntry {
    #[sqlx(flatten)]
    pub entry: EntryRow,
    /// Attachments on the entry (docu/feat/collaboration D6).
    pub document_count: i32,
}

/// Org-scoped time entries by start; with `newest` only so many, the newest
/// first.
pub async fn load_org_entries(
    db: impl Executor<'_>,
    me: &Actor,
    filter: EntryFilter<'_>,
    newest: Option<i64>,
) -> Result<Vec<ListedEntry>> {
    let Some(org_id) = me.org_id.as_deref() else { return Ok(vec![]) };
    let mut sql = Builder::new(concat!(
        "select ",
        entry_columns!("e"),
        ", (select count(*)::int from documents d where d.entry_id = e.id) as document_count"
    ));
    filter.push(&mut sql, me, org_id);
    match newest {
        Some(limit) => sql.push(" order by e.started_at desc, e.id desc limit ").push_bind(limit),
        None => sql.push(" order by e.started_at, e.id"),
    };
    Ok(sql.build_as().fetch_all(db).await?)
}

/// What the rows of a summary are about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimension {
    Day,
    Person,
    Project,
    Activity,
}

/// The sums of the entries that agree in the requested dimensions; the others
/// are `None`.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct SummaryRow {
    /// YYYY-MM-DD in the zone.
    pub day: Option<String>,
    pub user_id: Option<String>,
    pub project_id: Option<String>,
    pub activity_id: Option<String>,
    pub duration_sec: i64,
    pub billable_sec: i64,
    pub count: i64,
    pub last_started_at: i64,
    /// An agent that changed one of them last.
    pub agent_via: Option<String>,
}

/// Sums over the entries [`load_org_entries`] would return, one row per
/// combination of `by`; without any a single one, or none without entries.
pub async fn summarize_entries(
    db: impl Executor<'_>,
    zone: &Zone,
    me: &Actor,
    filter: EntryFilter<'_>,
    by: &[Dimension],
) -> Result<Vec<SummaryRow>> {
    let Some(org_id) = me.org_id.as_deref() else { return Ok(vec![]) };
    let mut sql = Builder::new("select ");
    let by_day = by.contains(&Dimension::Day);
    // SQLite knows no zones: it sums per start, and the days are made of that here.
    let days_here = by_day && db.is_sqlite();
    if days_here {
        sql.push("cast(e.date as text)");
    } else if by_day {
        let zone = zone.tz().iana_name().unwrap_or("UTC");
        sql.push("to_char(e.date at time zone ").push_bind(zone).push(", 'YYYY-MM-DD')");
    } else {
        sql.push("null::text");
    }
    sql.push(" as day");
    for (dimension, column) in [
        (Dimension::Person, "user_id"),
        (Dimension::Project, "project_id"),
        (Dimension::Activity, "activity_id"),
    ] {
        let source = if by.contains(&dimension) { "e." } else { "null::text as " };
        sql.push(", ").push(source).push(column);
    }
    sql.push(
        ", sum(e.duration_sec) as duration_sec,
           coalesce(sum(e.duration_sec) filter (where e.billable), 0) as billable_sec,
           count(*) as count, max(e.started_at) as last_started_at, max(e.agent_via) as agent_via",
    );
    filter.push(&mut sql, me, org_id);
    sql.push(" group by 1, 2, 3, 4 order by 1, 2, 3, 4 nulls last");
    let rows: Vec<SummaryRow> = sql.build_as().fetch_all(db).await?;
    if days_here { sum_days(zone, rows) } else { Ok(rows) }
}

/// Rows with the instant of their entries in place of the day, as rows per day.
fn sum_days(zone: &Zone, rows: Vec<SummaryRow>) -> Result<Vec<SummaryRow>> {
    let mut days: BTreeMap<_, SummaryRow> = BTreeMap::new();
    for mut row in rows {
        let start = row.day.take().unwrap_or_default().parse()?;
        row.day = Some(zone.date_of(start).to_string());
        // Without an activity last, as the query sorts.
        let activity = (row.activity_id.is_none(), row.activity_id.clone());
        match days.entry((row.day.clone(), row.user_id.clone(), row.project_id.clone(), activity)) {
            Entry::Vacant(day) => {
                day.insert(row);
            }
            Entry::Occupied(mut day) => {
                let day = day.get_mut();
                day.duration_sec += row.duration_sec;
                day.billable_sec += row.billable_sec;
                day.count += row.count;
                day.last_started_at = day.last_started_at.max(row.last_started_at);
                day.agent_via = day.agent_via.take().max(row.agent_via);
            }
        }
    }
    Ok(days.into_values().collect())
}

/// All-time seconds spent per project in the org (for budgets), whoever asks.
pub async fn load_spent_by_project(db: impl Executor<'_>, org_id: &str) -> Result<Vec<(String, i64)>> {
    Ok(db::query_as(
        "select e.project_id, sum(e.duration_sec)
         from time_entries e join projects p on p.id = e.project_id
         where p.org_id = $1 group by e.project_id order by e.project_id",
    )
    .bind(org_id)
    .fetch_all(db)
    .await?)
}
