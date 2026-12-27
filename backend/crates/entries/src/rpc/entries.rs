use acta_platform::Error;
use acta_platform::rpc::actor;
use acta_platform::zone::{Zone, parse_date};
use acta_rules::i18n::Text;
use connectrpc::{RequestContext, Response, ServiceRequest, ServiceResult};

use super::{Area, change_kind, id, instant, int32, ms};
use crate::entries_query::{
    Dimension, EntryFilter, ListedEntry, SummaryRow, load_spent_by_project, summarize_entries,
};
use crate::entry_history::{HistoryRow, revert_agent_day};
use crate::entry_store::{EntryPatch, EntryRow, EntrySnapshot};
use crate::{entries, pb};

pub fn entry(zone: &Zone, e: EntryRow) -> pb::Entry {
    pb::Entry {
        id: e.id,
        user_id: e.user_id,
        project_id: e.project_id,
        activity_id: e.activity_id,
        date: zone.date_of(e.date.0).to_string(),
        started_at: instant(e.started_at),
        duration_sec: e.duration_sec,
        description: e.description,
        billable: e.billable,
        transferred: e.transferred,
        version: e.version,
        agent_via: e.agent_via,
        ..Default::default()
    }
}

pub fn listed(zone: &Zone, e: ListedEntry) -> pb::Entry {
    pb::Entry { document_count: e.document_count, ..entry(zone, e.entry) }
}

pub fn summary(row: SummaryRow) -> pb::SummaryRow {
    pb::SummaryRow {
        day: row.day,
        user_id: row.user_id,
        project_id: row.project_id,
        activity_id: row.activity_id,
        duration_sec: int32(row.duration_sec),
        billable_sec: int32(row.billable_sec),
        count: int32(row.count),
        last_started_at: instant(row.last_started_at),
        agent_via: row.agent_via,
        ..Default::default()
    }
}

fn snapshot(s: EntrySnapshot) -> pb::EntrySnapshot {
    pb::EntrySnapshot {
        project_id: s.project_id,
        activity_id: s.activity_id,
        started_at: instant(s.started_at),
        duration_sec: s.duration_sec,
        description: s.description,
        billable: s.billable,
        transferred: s.transferred,
        version: s.version,
        agent_via: s.agent_via.flatten(),
        ..Default::default()
    }
}

fn change(row: HistoryRow) -> pb::EntryChange {
    let c = row.change;
    pb::EntryChange {
        seq: int32(c.seq),
        operation_id: c.op_id,
        kind: change_kind(c.kind.0),
        at: instant(c.at),
        via: c.via,
        key_name: row.key_name,
        actor_name: row.actor_name,
        revert_of: c.revert_of,
        before: c.before.map(|s| snapshot(s.0)).into(),
        after: c.after.map(|s| snapshot(s.0)).into(),
        revertible: row.revertible,
        ..Default::default()
    }
}

impl pb::EntriesService for Area {
    async fn list(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::EntriesServiceListRequest>,
    ) -> ServiceResult<pb::EntriesServiceListResponse> {
        // Without an end the range is as invalid as one that is too long.
        let (from, to) = (ms(&r.from).unwrap_or(0), ms(&r.to).unwrap_or(0));
        let entries = entries::list(&self.0, actor(&ctx)?, from, to).await?;
        Response::ok(pb::EntriesServiceListResponse {
            entries: entries.into_iter().map(|e| listed(&self.0.zone, e)).collect(),
            ..Default::default()
        })
    }

    async fn summary(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::EntriesServiceSummaryRequest>,
    ) -> ServiceResult<pb::EntriesServiceSummaryResponse> {
        use pb::SummaryDimension::*;
        let (app, me) = (&self.0, actor(&ctx)?);
        let by = r.by.iter().map(|d| match d.as_known() {
            Some(SUMMARY_DIMENSION_DAY) => Ok(Dimension::Day),
            Some(SUMMARY_DIMENSION_PERSON) => Ok(Dimension::Person),
            Some(SUMMARY_DIMENSION_PROJECT) => Ok(Dimension::Project),
            Some(SUMMARY_DIMENSION_ACTIVITY) => Ok(Dimension::Activity),
            Some(SUMMARY_DIMENSION_UNSPECIFIED) | None => {
                Err(Error::invalid(Text::same("Invalid dimension")))
            }
        });
        let by: Vec<Dimension> = by.collect::<Result<_, _>>()?;
        let filter = EntryFilter { from: ms(&r.from), to: ms(&r.to), mine: r.mine, project_id: None };
        let rows = async {
            if by.is_empty() {
                return Ok(vec![]);
            }
            summarize_entries(&app.db, &app.zone, me, filter, &by).await
        };
        let spent = async {
            match me.org_id.as_deref().filter(|_| r.spent) {
                Some(org_id) => load_spent_by_project(&app.db, org_id).await,
                None => Ok(vec![]),
            }
        };
        let (rows, spent) = tokio::try_join!(rows, spent)?;
        let spent = spent.into_iter().map(|(project_id, sec)| pb::ProjectSpent {
            project_id,
            spent_sec: int32(sec),
            ..Default::default()
        });
        Response::ok(pb::EntriesServiceSummaryResponse {
            rows: rows.into_iter().map(summary).collect(),
            spent: spent.collect(),
            ..Default::default()
        })
    }

    async fn create(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::EntriesServiceCreateRequest>,
    ) -> ServiceResult<pb::EntriesServiceCreateResponse> {
        let new = entries::Booking {
            id: id(r.id),
            project_id: r.project_id.to_owned(),
            activity_id: id(r.activity_id),
            started_at: ms(&r.started_at),
            duration_sec: r.duration_sec,
            description: r.description.to_owned(),
            billable: r.billable.unwrap_or(true),
        };
        let id = entries::create(&self.0, actor(&ctx)?, new).await?;
        Response::ok(pb::EntriesServiceCreateResponse { id, ..Default::default() })
    }

    async fn update(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::EntriesServiceUpdateRequest>,
    ) -> ServiceResult<pb::EntriesServiceUpdateResponse> {
        let patch = EntryPatch {
            project_id: r.project_id.map(str::to_owned),
            activity_id: r.activity_id.map(|a| id(Some(a))),
            started_at: ms(&r.started_at),
            duration_sec: r.duration_sec,
            description: r.description.map(str::to_owned),
            billable: r.billable,
        };
        entries::update(&self.0, actor(&ctx)?, r.id, patch, r.version).await?;
        Response::ok(pb::EntriesServiceUpdateResponse::default())
    }

    async fn delete(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::EntriesServiceDeleteRequest>,
    ) -> ServiceResult<pb::EntriesServiceDeleteResponse> {
        entries::delete(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::EntriesServiceDeleteResponse::default())
    }

    async fn history(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::EntriesServiceHistoryRequest>,
    ) -> ServiceResult<pb::EntriesServiceHistoryResponse> {
        let changes = entries::history(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::EntriesServiceHistoryResponse {
            changes: changes.into_iter().map(change).collect(),
            ..Default::default()
        })
    }

    async fn revert(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::EntriesServiceRevertRequest>,
    ) -> ServiceResult<pb::EntriesServiceRevertResponse> {
        let done = entries::revert(&self.0, actor(&ctx)?, r.operation_id).await?;
        Response::ok(pb::EntriesServiceRevertResponse {
            entries: done.entries.into_iter().map(|e| e.id).collect(),
            removed: done.removed,
            ..Default::default()
        })
    }

    async fn revert_agent_day(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::EntriesServiceRevertAgentDayRequest>,
    ) -> ServiceResult<pb::EntriesServiceRevertAgentDayResponse> {
        let (reverted, skipped) = revert_agent_day(&self.0, actor(&ctx)?, parse_date(r.day)?).await?;
        let skipped = skipped.into_iter().map(|s| pb::SkippedEntry {
            entry_id: s.entry_id,
            reason: s.reason.as_str().to_owned(),
            ..Default::default()
        });
        Response::ok(pb::EntriesServiceRevertAgentDayResponse {
            reverted,
            skipped: skipped.collect(),
            ..Default::default()
        })
    }
}
