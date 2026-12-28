//! The services of this area. They translate between protobuf and the use cases
//! and decide nothing.

use std::sync::Arc;

use acta_platform::access::{Access, Need};
use acta_platform::platform_settings::get_platform_settings;
use acta_platform::rpc::{actor, timestamp};
use acta_platform::{App, Error};
use acta_rules::agent::postgate::UpdateKind;
use acta_rules::agent::program::Place;
use acta_rules::agent::report::{ReportKind, ReportSource};
use acta_rules::i18n::Text;
use acta_rules::permissions::Ability;
use buffa::{EnumValue, MessageField, MessageFieldView, ProtoBox};
use buffa_types::google::protobuf::Timestamp;
use connectrpc::{RequestContext, Response, Router, ServiceRequest, ServiceResult};
use http::Uri;

use crate::agent_reports::{self, ForwardState, ReportFilter, ReportStatus};
use crate::api_keys::{self, ApiKeyScope, ApiKeyState, InactiveReason, KeyPatch, NewKey};
use crate::pb::__buffa::view::ProgramAskView;
use crate::pb::{self, AgentReportsServiceExt, ApiKeysServiceExt};
use crate::programs::{self, Ask};

/// What each call needs; the server refuses what is not here.
pub const ACCESS: &Access = &[
    ("acta.agents.v1.ApiKeysService/List", Need::SignedIn),
    ("acta.agents.v1.ApiKeysService/Options", Need::SignedIn),
    ("acta.agents.v1.ApiKeysService/Create", Need::SignedIn),
    ("acta.agents.v1.ApiKeysService/Update", Need::SignedIn),
    ("acta.agents.v1.ApiKeysService/Revoke", Need::SignedIn),
    ("acta.agents.v1.ApiKeysService/AskProgram", Need::SignedIn),
    ("acta.agents.v1.ApiKeysService/AllowProgram", Need::SignedIn),
    ("acta.agents.v1.AgentReportsService/List", Need::Can(Ability::AdminAccess)),
    ("acta.agents.v1.AgentReportsService/Get", Need::Can(Ability::AdminAccess)),
    ("acta.agents.v1.AgentReportsService/SetStatus", Need::Can(Ability::AdminAccess)),
    ("acta.agents.v1.AgentReportsService/Remove", Need::Can(Ability::AdminAccess)),
    ("acta.agents.v1.AgentReportsService/Mine", Need::SignedIn),
];

/// Adds the services of this area.
pub fn register(app: &App, router: Router) -> Router {
    let router = Arc::new(ApiKeys(app.clone())).register(router);
    Arc::new(AgentReports(app.clone())).register(router)
}

fn instant<P: ProtoBox<Timestamp>>(ms: Option<i64>) -> MessageField<Timestamp, P> {
    ms.map(timestamp).into()
}

/// A word the contract does not know, or none where one is needed.
fn unknown() -> Error {
    Error::invalid(Text::new("Ungültige Eingabe.", "Invalid input."))
}

// ── API keys ────────────────────────────────────────────────────────────────

#[derive(Clone)]
struct ApiKeys(App);

fn ask_of(ask: &MessageFieldView<ProgramAskView<'_>>) -> Ask {
    let Some(ask) = ask.as_option() else { return Ask::default() };
    Ask {
        client_id: ask.client_id.to_owned(),
        redirect_uri: ask.redirect_uri.to_owned(),
        response_type: ask.response_type.to_owned(),
        code_challenge: ask.code_challenge.to_owned(),
        code_challenge_method: ask.code_challenge_method.to_owned(),
        scope: ask.scope.to_owned(),
        state: ask.state.to_owned(),
        resource: ask.resource.to_owned(),
        device: ask.device.to_owned(),
    }
}

impl ApiKeys {
    fn issuer(&self, ctx: &RequestContext) -> String {
        programs::issuer(&self.0.config, ctx.headers(), &Uri::default())
    }
}

fn to_scope(scope: ApiKeyScope) -> EnumValue<pb::ApiKeyScope> {
    match scope {
        ApiKeyScope::Read => pb::ApiKeyScope::API_KEY_SCOPE_READ,
        ApiKeyScope::Describe => pb::ApiKeyScope::API_KEY_SCOPE_DESCRIBE,
        ApiKeyScope::Book => pb::ApiKeyScope::API_KEY_SCOPE_BOOK,
        ApiKeyScope::Clock => pb::ApiKeyScope::API_KEY_SCOPE_CLOCK,
        ApiKeyScope::Masterdata => pb::ApiKeyScope::API_KEY_SCOPE_MASTERDATA,
        ApiKeyScope::Computer => pb::ApiKeyScope::API_KEY_SCOPE_COMPUTER,
    }
    .into()
}

fn from_scopes(scopes: &[EnumValue<pb::ApiKeyScope>]) -> Result<Vec<ApiKeyScope>, Error> {
    let scope = |s: &EnumValue<pb::ApiKeyScope>| match s.as_known() {
        Some(pb::ApiKeyScope::API_KEY_SCOPE_READ) => Ok(ApiKeyScope::Read),
        Some(pb::ApiKeyScope::API_KEY_SCOPE_DESCRIBE) => Ok(ApiKeyScope::Describe),
        Some(pb::ApiKeyScope::API_KEY_SCOPE_BOOK) => Ok(ApiKeyScope::Book),
        Some(pb::ApiKeyScope::API_KEY_SCOPE_CLOCK) => Ok(ApiKeyScope::Clock),
        Some(pb::ApiKeyScope::API_KEY_SCOPE_MASTERDATA) => Ok(ApiKeyScope::Masterdata),
        Some(pb::ApiKeyScope::API_KEY_SCOPE_COMPUTER) => Ok(ApiKeyScope::Computer),
        Some(pb::ApiKeyScope::API_KEY_SCOPE_UNSPECIFIED) | None => Err(unknown()),
    };
    scopes.iter().map(scope).collect()
}

impl From<api_keys::KeyListItem> for pb::ApiKey {
    fn from(k: api_keys::KeyListItem) -> Self {
        let (state, inactive_reason) = match k.state {
            ApiKeyState::Active => (pb::ApiKeyState::API_KEY_STATE_ACTIVE, None),
            ApiKeyState::Expired => (pb::ApiKeyState::API_KEY_STATE_EXPIRED, None),
            ApiKeyState::Revoked => (pb::ApiKeyState::API_KEY_STATE_REVOKED, None),
            ApiKeyState::Inactive(reason) => {
                let reason = match reason {
                    InactiveReason::Membership => "membership",
                    InactiveReason::AgentAccess => "agentAccess",
                };
                (pb::ApiKeyState::API_KEY_STATE_INACTIVE, Some(reason.to_owned()))
            }
        };
        pb::ApiKey {
            id: k.id,
            name: k.name,
            prefix: k.prefix,
            org_id: k.org_id,
            org_name: k.org_name,
            scopes: k.scopes.into_iter().map(to_scope).collect(),
            write_window_days: k.write_window_days,
            effective_window_days: k.effective_window_days,
            expires_at: instant(k.expires_at),
            created_at: timestamp(k.created_at).into(),
            last_used_at: instant(k.last_used_at),
            revoked_at: instant(k.revoked_at),
            state: state.into(),
            inactive_reason,
            program: k.program,
            ..Default::default()
        }
    }
}

impl From<api_keys::OrgOption> for pb::KeyOrganisation {
    fn from(o: api_keys::OrgOption) -> Self {
        let kind = if o.personal { pb::OrgKind::ORG_KIND_PERSONAL } else { pb::OrgKind::ORG_KIND_TEAM };
        pb::KeyOrganisation {
            id: o.id,
            name: o.name,
            kind: kind.into(),
            allowed: o.allowed,
            ceiling: o.ceiling,
            unlimited_allowed: o.unlimited_allowed,
            masterdata_allowed: o.masterdata_allowed,
            ..Default::default()
        }
    }
}

impl pb::ApiKeysService for ApiKeys {
    async fn list(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::ApiKeysServiceListRequest>,
    ) -> ServiceResult<pb::ApiKeysServiceListResponse> {
        let keys = api_keys::list_keys(&self.0, actor(&ctx)?).await?;
        Response::ok(pb::ApiKeysServiceListResponse {
            keys: keys.into_iter().map(Into::into).collect(),
            ..Default::default()
        })
    }

    async fn options(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::OptionsRequest>,
    ) -> ServiceResult<pb::OptionsResponse> {
        let organisations = api_keys::key_options(&self.0, actor(&ctx)?).await?;
        Response::ok(pb::OptionsResponse {
            organisations: organisations.into_iter().map(Into::into).collect(),
            mcp_enabled: get_platform_settings(&self.0).await?.mcp_enabled,
            ..Default::default()
        })
    }

    async fn create(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::CreateRequest>,
    ) -> ServiceResult<pb::CreateResponse> {
        if r.never_expires && r.expires_in_days != 0 {
            return Err(api_keys::invalid_lifetime().into());
        }
        let input = NewKey {
            name: r.name.to_owned(),
            org_id: r.org_id.to_owned(),
            scopes: from_scopes(&r.scopes)?,
            write_window_days: r.write_window_days,
            expires_in_days: (!r.never_expires).then_some(r.expires_in_days),
        };
        let created = api_keys::create_key(&self.0, actor(&ctx)?, &input).await?;
        Response::ok(pb::CreateResponse {
            id: created.id,
            key: created.key,
            prefix: created.prefix,
            ..Default::default()
        })
    }

    async fn update(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::UpdateRequest>,
    ) -> ServiceResult<pb::UpdateResponse> {
        let patch = KeyPatch {
            name: r.name.map(str::to_owned),
            scopes: (!r.scopes.is_empty()).then(|| from_scopes(&r.scopes)).transpose()?,
            write_window_days: if r.write_window_unlimited {
                Some(None)
            } else {
                r.write_window_days.map(Some)
            },
        };
        api_keys::update_key(&self.0, actor(&ctx)?, r.id, &patch).await?;
        Response::ok(pb::UpdateResponse::default())
    }

    async fn revoke(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::RevokeRequest>,
    ) -> ServiceResult<pb::RevokeResponse> {
        api_keys::revoke_key(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::RevokeResponse::default())
    }

    async fn ask_program(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::AskProgramRequest>,
    ) -> ServiceResult<pb::AskProgramResponse> {
        let program = programs::look_at(&self.0.config, &ask_of(&r.ask), &self.issuer(&ctx))?;
        Response::ok(pb::AskProgramResponse {
            name: program.name,
            host: match program.place {
                Place::Here => String::new(),
                Place::Web(host) => host,
            },
            scopes: program.scopes.into_iter().map(to_scope).collect(),
            suggested: program.suggested.into_iter().map(to_scope).collect(),
            refuse_url: program.refuse_url,
            ..Default::default()
        })
    }

    async fn allow_program(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::AllowProgramRequest>,
    ) -> ServiceResult<pb::AllowProgramResponse> {
        let scopes = from_scopes(&r.scopes)?;
        let me = actor(&ctx)?;
        let yes = programs::Yes { name: r.name, org_id: r.org_id, scopes: &scopes };
        let url = programs::allow(&self.0, me, &ask_of(&r.ask), yes, &self.issuer(&ctx)).await?;
        Response::ok(pb::AllowProgramResponse { redirect_url: url, ..Default::default() })
    }
}

// ── Reports ─────────────────────────────────────────────────────────────────

#[derive(Clone)]
struct AgentReports(App);

fn to_source(source: ReportSource) -> EnumValue<pb::ReportSource> {
    match source {
        ReportSource::Agent => pb::ReportSource::REPORT_SOURCE_AGENT,
        ReportSource::Person => pb::ReportSource::REPORT_SOURCE_PERSON,
    }
    .into()
}

fn to_kind(kind: ReportKind) -> EnumValue<pb::ReportKind> {
    match kind {
        ReportKind::Bug => pb::ReportKind::REPORT_KIND_BUG,
        ReportKind::Idea => pb::ReportKind::REPORT_KIND_IDEA,
        ReportKind::Note => pb::ReportKind::REPORT_KIND_NOTE,
    }
    .into()
}

fn to_status(status: Option<ReportStatus>) -> EnumValue<pb::ReportStatus> {
    match status {
        Some(ReportStatus::Open) => pb::ReportStatus::REPORT_STATUS_OPEN,
        Some(ReportStatus::Done) => pb::ReportStatus::REPORT_STATUS_DONE,
        Some(ReportStatus::Discarded) => pb::ReportStatus::REPORT_STATUS_DISCARDED,
        None => pb::ReportStatus::REPORT_STATUS_UNSPECIFIED,
    }
    .into()
}

fn to_forward(forward: ForwardState) -> EnumValue<pb::ForwardState> {
    match forward {
        ForwardState::None => pb::ForwardState::FORWARD_STATE_NONE,
        ForwardState::Pending => pb::ForwardState::FORWARD_STATE_PENDING,
        ForwardState::Failed => pb::ForwardState::FORWARD_STATE_FAILED,
        ForwardState::Done => pb::ForwardState::FORWARD_STATE_DONE,
    }
    .into()
}

fn to_update_kind(kind: UpdateKind) -> EnumValue<pb::UpdateKind> {
    match kind {
        UpdateKind::Reply => pb::UpdateKind::UPDATE_KIND_REPLY,
        UpdateKind::Status => pb::UpdateKind::UPDATE_KIND_STATUS,
        UpdateKind::Forwarded => pb::UpdateKind::UPDATE_KIND_FORWARDED,
        UpdateKind::Deleted => pb::UpdateKind::UPDATE_KIND_DELETED,
    }
    .into()
}

fn to_action(action: &str) -> EnumValue<pb::JobAction> {
    match action {
        "create" => pb::JobAction::JOB_ACTION_CREATE,
        "append" => pb::JobAction::JOB_ACTION_APPEND,
        "attach" => pb::JobAction::JOB_ACTION_ATTACH,
        "comment" => pb::JobAction::JOB_ACTION_COMMENT,
        "close" => pb::JobAction::JOB_ACTION_CLOSE,
        "reopen" => pb::JobAction::JOB_ACTION_REOPEN,
        _ => pb::JobAction::JOB_ACTION_UNSPECIFIED,
    }
    .into()
}

fn to_filter(r: &pb::AgentReportsServiceListRequestView<'_>) -> Result<ReportFilter, Error> {
    use pb::ReportStatusFilter::*;
    let status = match r.status.as_known().ok_or_else(unknown)? {
        REPORT_STATUS_FILTER_UNSPECIFIED | REPORT_STATUS_FILTER_OPEN => Some(ReportStatus::Open),
        REPORT_STATUS_FILTER_DONE => Some(ReportStatus::Done),
        REPORT_STATUS_FILTER_DISCARDED => Some(ReportStatus::Discarded),
        REPORT_STATUS_FILTER_ALL => None,
    };
    let kind = match r.kind.as_known().ok_or_else(unknown)? {
        pb::ReportKind::REPORT_KIND_UNSPECIFIED => None,
        pb::ReportKind::REPORT_KIND_BUG => Some(ReportKind::Bug),
        pb::ReportKind::REPORT_KIND_IDEA => Some(ReportKind::Idea),
        pb::ReportKind::REPORT_KIND_NOTE => Some(ReportKind::Note),
    };
    let source = match r.source.as_known().ok_or_else(unknown)? {
        pb::ReportSource::REPORT_SOURCE_UNSPECIFIED => None,
        pb::ReportSource::REPORT_SOURCE_AGENT => Some(ReportSource::Agent),
        pb::ReportSource::REPORT_SOURCE_PERSON => Some(ReportSource::Person),
    };
    Ok(ReportFilter { status, kind, source })
}

impl From<agent_reports::ReportListItem> for pb::ReportListItem {
    fn from(r: agent_reports::ReportListItem) -> Self {
        pb::ReportListItem {
            id: r.id,
            number: r.number,
            source: to_source(r.source),
            kind: to_kind(r.kind),
            title: r.title,
            status: to_status(Some(r.status)),
            count: r.count,
            client: r.client,
            person_name: r.person_name,
            org_name: r.org_name,
            key_name: r.key_name,
            page: r.page,
            screenshot: r.screenshot,
            created_at: timestamp(r.created_at).into(),
            last_at: timestamp(r.last_at).into(),
            gitea_issue: r.gitea_issue,
            gitea_url: r.gitea_url,
            postgate_number: r.postgate_number,
            forward: to_forward(r.forward),
            ..Default::default()
        }
    }
}

impl From<agent_reports::ReportSend> for pb::ReportSend {
    fn from(s: agent_reports::ReportSend) -> Self {
        pb::ReportSend {
            at: timestamp(s.at).into(),
            repeat: s.repeat,
            reopened: s.reopened,
            text: s.text,
            tool: s.tool,
            arguments: s.arguments,
            result: s.result,
            ..Default::default()
        }
    }
}

impl From<agent_reports::ReportJob> for pb::ReportJob {
    fn from(j: agent_reports::ReportJob) -> Self {
        pb::ReportJob {
            action: to_action(&j.action),
            attempts: j.attempts,
            next_at: timestamp(j.next_at).into(),
            last_error: j.last_error,
            ..Default::default()
        }
    }
}

impl From<agent_reports::ReportUpdate> for pb::ReportUpdate {
    fn from(u: agent_reports::ReportUpdate) -> Self {
        pb::ReportUpdate {
            kind: to_update_kind(u.kind),
            status: to_status(u.status),
            text: u.text,
            author: u.author,
            issue_url: u.issue_url,
            at: timestamp(u.at).into(),
            ..Default::default()
        }
    }
}

impl From<agent_reports::ReportUpdate> for pb::MyReportUpdate {
    fn from(u: agent_reports::ReportUpdate) -> Self {
        pb::MyReportUpdate {
            kind: to_update_kind(u.kind),
            status: to_status(u.status),
            text: u.text,
            author: u.author,
            at: timestamp(u.at).into(),
            ..Default::default()
        }
    }
}

fn to_detail(d: agent_reports::ReportDetail) -> Result<pb::GetResponse, Error> {
    let r = d.report;
    Ok(pb::GetResponse {
        source: to_source(r.source()?),
        kind: to_kind(r.kind()?),
        status: to_status(Some(r.status()?)),
        id: r.id,
        number: r.number,
        title: r.title,
        text: r.text,
        tool: r.tool,
        arguments: r.arguments,
        result: r.result,
        note: r.note,
        closed_at: instant(r.closed_at),
        closed_by: r.closed_by,
        closed_by_name: d.closed_by_name,
        person_name: r.person_name,
        org_name: r.org_name,
        key_name: r.key_name,
        key_prefix: r.key_prefix,
        client: r.client,
        app_version: r.app_version,
        count: r.count,
        created_at: timestamp(r.created_at).into(),
        last_at: timestamp(r.last_at).into(),
        gitea_issue: r.gitea_issue,
        gitea_url: r.gitea_url,
        postgate_number: r.postgate_number,
        postgate_deleted_at: instant(r.postgate_deleted_at),
        page: r.page,
        browser: r.browser,
        screenshot_type: r.screenshot_type,
        screenshot_size: r.screenshot_size,
        sends: d.sends.into_iter().map(Into::into).collect(),
        jobs: d.jobs.into_iter().map(Into::into).collect(),
        updates: d.updates.into_iter().map(Into::into).collect(),
        forward: to_forward(d.forward),
        forward_configured: d.forward_configured,
        ..Default::default()
    })
}

fn to_mine(m: agent_reports::MyReport) -> Result<pb::MyReport, Error> {
    let r = m.report;
    Ok(pb::MyReport {
        source: to_source(r.source()?),
        kind: to_kind(r.kind()?),
        status: to_status(Some(r.status()?)),
        id: r.id,
        number: r.number,
        title: r.title,
        key_name: r.key_name,
        created_at: timestamp(r.created_at).into(),
        last_at: timestamp(r.last_at).into(),
        count: r.count,
        text: r.text,
        tool: r.tool,
        arguments: r.arguments,
        result: r.result,
        page: r.page,
        screenshot: r.screenshot_type.is_some(),
        updates: m.updates.into_iter().map(Into::into).collect(),
        ..Default::default()
    })
}

fn no_report() -> Error {
    Error::not_found(Text::new("Meldung nicht gefunden.", "Report not found."))
}

impl pb::AgentReportsService for AgentReports {
    async fn list(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::AgentReportsServiceListRequest>,
    ) -> ServiceResult<pb::AgentReportsServiceListResponse> {
        let list = agent_reports::list_reports(&self.0, to_filter(&r)?).await?;
        let counts = pb::ReportCounts {
            open: list.counts.open,
            done: list.counts.done,
            discarded: list.counts.discarded,
            ..Default::default()
        };
        Response::ok(pb::AgentReportsServiceListResponse {
            reports: list.reports.into_iter().map(Into::into).collect(),
            counts: counts.into(),
            forward_configured: list.forward_configured,
            ..Default::default()
        })
    }

    async fn get(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::GetRequest>,
    ) -> ServiceResult<pb::GetResponse> {
        let detail = agent_reports::get_report(&self.0, r.id).await?.ok_or_else(no_report)?;
        Response::ok(to_detail(detail)?)
    }

    async fn set_status(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SetStatusRequest>,
    ) -> ServiceResult<pb::SetStatusResponse> {
        let status = match r.status.as_known() {
            Some(pb::ReportStatus::REPORT_STATUS_OPEN) => ReportStatus::Open,
            Some(pb::ReportStatus::REPORT_STATUS_DONE) => ReportStatus::Done,
            Some(pb::ReportStatus::REPORT_STATUS_DISCARDED) => ReportStatus::Discarded,
            Some(pb::ReportStatus::REPORT_STATUS_UNSPECIFIED) | None => return Err(unknown().into()),
        };
        if !agent_reports::set_report_status(&self.0, &actor(&ctx)?.id, r.id, status, r.note).await? {
            return Err(no_report().into());
        }
        Response::ok(pb::SetStatusResponse::default())
    }

    async fn remove(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::RemoveRequest>,
    ) -> ServiceResult<pb::RemoveResponse> {
        if !agent_reports::remove_report(&self.0, r.id).await? {
            return Err(no_report().into());
        }
        Response::ok(pb::RemoveResponse::default())
    }

    async fn mine(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::MineRequest>,
    ) -> ServiceResult<pb::MineResponse> {
        let mine = agent_reports::list_mine(&self.0, actor(&ctx)?).await?;
        Response::ok(pb::MineResponse {
            reports: mine.into_iter().map(to_mine).collect::<Result<_, _>>()?,
            ..Default::default()
        })
    }
}
