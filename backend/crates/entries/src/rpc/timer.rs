use acta_platform::now_ms;
use acta_platform::rpc::actor;
use acta_rules::worktime::segments::RunState;
use connectrpc::{RequestContext, Response, ServiceRequest, ServiceResult};

use super::entries::entry;
use super::{Area, id, instant, ms};
use crate::pb;
use crate::timer::{self, Task};
use crate::timer_booking::{TimerPatch, TimerRow};

pub fn state(t: TimerRow) -> pb::TimerState {
    let state = match t.state.0 {
        RunState::Running => pb::RunState::RUN_STATE_RUNNING,
        RunState::Paused => pb::RunState::RUN_STATE_PAUSED,
    };
    pb::TimerState {
        state: state.into(),
        project_id: t.project_id,
        activity_id: t.activity_id,
        description: t.description,
        billable: t.billable,
        started_at: instant(t.started_at),
        segment_started_at: instant(t.segment_started_at),
        accumulated_ms: t.accumulated_ms as f64,
        version: t.version,
        ..Default::default()
    }
}

impl pb::TimerService for Area {
    async fn get(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::TimerServiceGetRequest>,
    ) -> ServiceResult<pb::TimerServiceGetResponse> {
        let row = timer::get(&self.0, &actor(&ctx)?.id).await?;
        Response::ok(pb::TimerServiceGetResponse {
            timer: row.map(state).into(),
            server_now: instant(now_ms()),
            ..Default::default()
        })
    }

    async fn start(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::TimerServiceStartRequest>,
    ) -> ServiceResult<pb::TimerServiceStartResponse> {
        let task = Task {
            project_id: r.project_id.to_owned(),
            activity_id: id(r.activity_id),
            description: r.description.to_owned(),
            billable: r.billable,
        };
        let row = timer::start(&self.0, actor(&ctx)?, task, ms(&r.started_at)).await?;
        Response::ok(pb::TimerServiceStartResponse {
            timer: state(row).into(),
            server_now: instant(now_ms()),
            ..Default::default()
        })
    }

    async fn pause(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::TimerServicePauseRequest>,
    ) -> ServiceResult<pb::TimerServicePauseResponse> {
        let row = timer::pause(&self.0, actor(&ctx)?, r.version).await?;
        Response::ok(pb::TimerServicePauseResponse {
            timer: state(row).into(),
            server_now: instant(now_ms()),
            ..Default::default()
        })
    }

    async fn resume(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::TimerServiceResumeRequest>,
    ) -> ServiceResult<pb::TimerServiceResumeResponse> {
        let row = timer::resume(&self.0, actor(&ctx)?, r.version).await?;
        Response::ok(pb::TimerServiceResumeResponse {
            timer: state(row).into(),
            server_now: instant(now_ms()),
            ..Default::default()
        })
    }

    async fn update(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::TimerServiceUpdateRequest>,
    ) -> ServiceResult<pb::TimerServiceUpdateResponse> {
        let patch = TimerPatch {
            project_id: id(r.project_id),
            activity_id: r.activity_id.map(|a| id(Some(a))),
            description: r.description.map(str::to_owned),
            billable: if r.clear_billable { Some(None) } else { r.billable.map(Some) },
            shifted: None,
        };
        let row = timer::update(&self.0, actor(&ctx)?, r.version, patch, ms(&r.started_at)).await?;
        Response::ok(pb::TimerServiceUpdateResponse {
            timer: state(row).into(),
            server_now: instant(now_ms()),
            ..Default::default()
        })
    }

    async fn stop(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::TimerServiceStopRequest>,
    ) -> ServiceResult<pb::TimerServiceStopResponse> {
        let entries = timer::stop(&self.0, actor(&ctx)?, r.version).await?;
        Response::ok(pb::TimerServiceStopResponse {
            entries: entries.into_iter().map(|e| entry(&self.0.zone, e)).collect(),
            server_now: instant(now_ms()),
            ..Default::default()
        })
    }

    async fn switch(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::TimerServiceSwitchRequest>,
    ) -> ServiceResult<pb::TimerServiceSwitchResponse> {
        let task = Task {
            project_id: r.project_id.to_owned(),
            activity_id: id(r.activity_id),
            description: r.description.to_owned(),
            billable: r.billable,
        };
        let (row, entries) = timer::switch(&self.0, actor(&ctx)?, r.version, task).await?;
        Response::ok(pb::TimerServiceSwitchResponse {
            timer: state(row).into(),
            entries: entries.into_iter().map(|e| entry(&self.0.zone, e)).collect(),
            server_now: instant(now_ms()),
            ..Default::default()
        })
    }

    async fn undo_switch(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::TimerServiceUndoSwitchRequest>,
    ) -> ServiceResult<pb::TimerServiceUndoSwitchResponse> {
        let row = timer::undo_switch(&self.0, actor(&ctx)?, r.version).await?;
        Response::ok(pb::TimerServiceUndoSwitchResponse {
            timer: state(row).into(),
            server_now: instant(now_ms()),
            ..Default::default()
        })
    }
}
