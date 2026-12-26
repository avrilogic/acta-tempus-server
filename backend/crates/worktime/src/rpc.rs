//! The services of this area. They translate between protobuf and the use cases
//! and decide nothing.

use std::sync::Arc;

use acta_entries::entry_store::EntryRow;
use acta_leave::leave::WorkTimeContract;
use acta_platform::access::{Access, Need};
use acta_platform::rpc::{actor, millis, timestamp};
use acta_platform::zone::{Zone, parse_date};
use acta_platform::{App, Error, Result, now_ms};
use acta_rules::leave::days::{AbsenceType, SpecialDayKind, SpecialDayLike};
use acta_rules::org::{Ids, WorkAbsence, WorkAbsenceType, remaining_target_sec};
use acta_rules::permissions::Ability;
use acta_rules::worktime::contract_defaults::DefaultsSource;
use acta_rules::worktime::day::DayHint;
use acta_rules::worktime::mode::{ModeSource, RecordingMode};
use buffa::{EnumValue, Inline, MessageField, MessageFieldView};
use buffa_types::google::protobuf::{Timestamp, TimestampView};
use connectrpc::{RequestContext, Response, Router, ServiceRequest, ServiceResult};

use crate::attendance::{self, RecordPatch, RecordType, Resolution};
use crate::pb::{
    self, AttendanceServiceExt, NotificationRemindersServiceExt, WorktimeModelsServiceExt,
    WorktimeRecordingServiceExt, WorktimeServiceExt, WorktimeSpecialDaysServiceExt,
};
use crate::recording::{self, ModelFields, PersonSetting, WorkModel};
use crate::settings::{self, LeaveSettingsPatch};
use crate::special_days::{self, NewSpecialDay};
use crate::work_contracts::{self, NewContract};
use crate::worktime::{
    AttendanceRecord, DayMode, RecordedDay, RecordingModeRow, WorkAssignmentRow, attendance_today,
};
use crate::{INVALID, reminders};

/// What each call needs; the server refuses what is not here. Who may do what
/// for whom depends on the organisation's kind and the person: the use cases
/// decide it.
pub const ACCESS: &Access = &[
    ("acta.worktime.v1.AttendanceService/History", Need::SignedIn),
    ("acta.worktime.v1.AttendanceService/Today", Need::SignedIn),
    ("acta.worktime.v1.AttendanceService/CalendarMonth", Need::SignedIn),
    ("acta.worktime.v1.AttendanceService/ClockIn", Need::SignedIn),
    ("acta.worktime.v1.AttendanceService/ClockOut", Need::SignedIn),
    ("acta.worktime.v1.AttendanceService/ResolveUnresolved", Need::SignedIn),
    ("acta.worktime.v1.AttendanceService/CorrectRecord", Need::SignedIn),
    ("acta.worktime.v1.AttendanceService/DeleteRecord", Need::Can(Ability::AttendanceManageAll)),
    ("acta.worktime.v1.AttendanceService/AddAbsence", Need::SignedIn),
    ("acta.worktime.v1.AttendanceService/DeleteAbsence", Need::SignedIn),
    ("acta.worktime.v1.WorktimeService/GetSettings", Need::SignedIn),
    ("acta.worktime.v1.WorktimeService/GetOwnContracts", Need::SignedIn),
    ("acta.worktime.v1.WorktimeService/ListMemberWorktimes", Need::Can(Ability::UsersManage)),
    ("acta.worktime.v1.WorktimeService/UpsertContract", Need::SignedIn),
    ("acta.worktime.v1.WorktimeService/DeleteContract", Need::SignedIn),
    ("acta.worktime.v1.WorktimeService/ContractsForUser", Need::Can(Ability::AttendanceReadAll)),
    ("acta.worktime.v1.WorktimeService/ContractDefaults", Need::SignedIn),
    ("acta.worktime.v1.WorktimeService/UpdateSettings", Need::Can(Ability::SettingsManage)),
    ("acta.worktime.v1.WorktimeService/UpdateLeaveSettings", Need::Can(Ability::SettingsManage)),
    ("acta.worktime.v1.WorktimeService/AddHoliday", Need::Can(Ability::HolidaysManage)),
    ("acta.worktime.v1.WorktimeService/DeleteHoliday", Need::Can(Ability::HolidaysManage)),
    ("acta.worktime.v1.WorktimeSpecialDaysService/List", Need::Can(Ability::HolidaysManage)),
    ("acta.worktime.v1.WorktimeSpecialDaysService/Add", Need::Can(Ability::HolidaysManage)),
    ("acta.worktime.v1.WorktimeSpecialDaysService/Delete", Need::Can(Ability::HolidaysManage)),
    ("acta.worktime.v1.WorktimeRecordingService/Get", Need::SignedIn),
    ("acta.worktime.v1.WorktimeRecordingService/SetDefault", Need::SignedIn),
    ("acta.worktime.v1.WorktimeRecordingService/DeleteDefault", Need::SignedIn),
    ("acta.worktime.v1.WorktimeRecordingService/SetPerson", Need::SignedIn),
    ("acta.worktime.v1.WorktimeRecordingService/DeletePerson", Need::SignedIn),
    ("acta.worktime.v1.WorktimeModelsService/List", Need::SignedIn),
    ("acta.worktime.v1.WorktimeModelsService/Create", Need::SignedIn),
    ("acta.worktime.v1.WorktimeModelsService/Update", Need::SignedIn),
    ("acta.worktime.v1.WorktimeModelsService/SetMode", Need::SignedIn),
    ("acta.worktime.v1.WorktimeModelsService/DeleteMode", Need::SignedIn),
    ("acta.worktime.v1.WorktimeModelsService/Delete", Need::SignedIn),
    ("acta.worktime.v1.NotificationRemindersService/Run", Need::Can(Ability::AdminAccess)),
];

/// Adds the services of this area.
pub fn register(app: &App, router: Router) -> Router {
    let router = Arc::new(Attendance(app.clone())).register(router);
    let router = Arc::new(Worktime(app.clone())).register(router);
    let router = Arc::new(SpecialDays(app.clone())).register(router);
    let router = Arc::new(RecordingModes(app.clone())).register(router);
    let router = Arc::new(Models(app.clone())).register(router);
    Arc::new(Reminders(app.clone())).register(router)
}

// ── Requests ─────────────────────────────────────────────────────────────────

/// A word the contract does not know, or none where one is needed.
fn invalid() -> Error {
    Error::invalid(INVALID)
}

fn instant(at: &MessageFieldView<TimestampView<'_>>) -> Option<i64> {
    at.as_option().map(|t| millis(t.seconds, t.nanos))
}

/// `None` = unspecified.
fn mode(value: EnumValue<pb::RecordingMode>) -> Result<Option<RecordingMode>> {
    match value.as_known().ok_or_else(invalid)? {
        pb::RecordingMode::RECORDING_MODE_UNSPECIFIED => Ok(None),
        pb::RecordingMode::RECORDING_MODE_ENTRIES => Ok(Some(RecordingMode::Entries)),
        pb::RecordingMode::RECORDING_MODE_CLOCK => Ok(Some(RecordingMode::Clock)),
    }
}

fn record_type(value: EnumValue<pb::RecordType>) -> Result<Option<RecordType>> {
    match value.as_known().ok_or_else(invalid)? {
        pb::RecordType::RECORD_TYPE_UNSPECIFIED => Ok(None),
        pb::RecordType::RECORD_TYPE_WORK => Ok(Some(RecordType::Work)),
        pb::RecordType::RECORD_TYPE_BUSINESS_TRIP => Ok(Some(RecordType::BusinessTrip)),
    }
}

/// Set, cleared or left as it is.
fn change<T>(value: Option<T>, clear: bool) -> Option<Option<T>> {
    if clear { Some(None) } else { value.map(Some) }
}

// ── Answers ──────────────────────────────────────────────────────────────────

fn at(ms: Option<i64>) -> MessageField<Timestamp, Inline<Timestamp>> {
    ms.map(timestamp).into()
}

fn to_mode(mode: RecordingMode) -> EnumValue<pb::RecordingMode> {
    match mode {
        RecordingMode::Entries => pb::RecordingMode::RECORDING_MODE_ENTRIES,
        RecordingMode::Clock => pb::RecordingMode::RECORDING_MODE_CLOCK,
    }
    .into()
}

fn to_source(source: ModeSource) -> EnumValue<pb::ModeSource> {
    match source {
        ModeSource::Person => pb::ModeSource::MODE_SOURCE_PERSON,
        ModeSource::Model => pb::ModeSource::MODE_SOURCE_MODEL,
        ModeSource::Organisation => pb::ModeSource::MODE_SOURCE_ORGANISATION,
        ModeSource::Default => pb::ModeSource::MODE_SOURCE_DEFAULT,
    }
    .into()
}

fn to_hint(hint: DayHint) -> EnumValue<pb::DayHint> {
    match hint {
        DayHint::Break => pb::DayHint::DAY_HINT_BREAK,
        DayHint::Continuous => pb::DayHint::DAY_HINT_CONTINUOUS,
        DayHint::OpenTimer => pb::DayHint::DAY_HINT_OPEN_TIMER,
        DayHint::ProjectsOverPresence => pb::DayHint::DAY_HINT_PROJECTS_OVER_PRESENCE,
    }
    .into()
}

fn to_record(zone: &Zone, r: AttendanceRecord) -> pb::AttendanceRecord {
    let r#type = match r.r#type.as_str() {
        "business_trip" => pb::RecordType::RECORD_TYPE_BUSINESS_TRIP,
        _ => pb::RecordType::RECORD_TYPE_WORK,
    };
    pb::AttendanceRecord {
        id: r.id,
        user_id: r.user_id,
        org_id: r.org_id,
        date: zone.date_of(r.date.0).to_string(),
        r#type: r#type.into(),
        clocked_in: timestamp(r.clocked_in).into(),
        clocked_out: at(r.clocked_out),
        note: r.note,
        unresolved: r.unresolved,
        created_at: timestamp(r.created_at).into(),
        updated_at: timestamp(r.updated_at).into(),
        ..Default::default()
    }
}

fn to_absence(a: WorkAbsence) -> pb::WorkAbsence {
    let r#type = match a.r#type {
        WorkAbsenceType::Vacation => pb::AbsenceType::ABSENCE_TYPE_VACATION,
        WorkAbsenceType::Holiday => pb::AbsenceType::ABSENCE_TYPE_HOLIDAY,
        WorkAbsenceType::Sick => pb::AbsenceType::ABSENCE_TYPE_SICK,
        WorkAbsenceType::Other => pb::AbsenceType::ABSENCE_TYPE_OTHER,
    };
    let kind = if a.closure {
        pb::AbsenceKind::ABSENCE_KIND_CLOSURE
    } else {
        pb::AbsenceKind::ABSENCE_KIND_UNSPECIFIED
    };
    pb::WorkAbsence {
        id: a.id,
        org_id: a.org_id,
        user_id: a.user_id,
        date: a.date.to_string(),
        r#type: r#type.into(),
        half_day: a.half_day,
        note: a.note,
        kind: kind.into(),
        ..Default::default()
    }
}

fn to_day(zone: &Zone, RecordedDay { day, records }: RecordedDay) -> pb::AttendanceDay {
    let block = |(start, end)| pb::Block {
        start: timestamp(start).into(),
        end: timestamp(end).into(),
        ..Default::default()
    };
    pb::AttendanceDay {
        date: day.date.to_string(),
        records: records.into_iter().map(|r| to_record(zone, r)).collect(),
        absence: day.absence.map(to_absence).into(),
        is_work_day: day.is_work_day,
        is_employed: day.is_employed,
        target_sec: day.target_sec,
        credit_sec: day.credit_sec,
        actual_sec: day.actual_sec,
        saldo_sec: day.saldo_sec,
        mode: to_mode(day.mode),
        mode_source: to_source(day.mode_source),
        model_name: day.model_name,
        presence_sec: day.presence_sec,
        entries_sec: day.entries_sec,
        blocks: day.blocks.into_iter().map(block).collect(),
        first_start: at(day.first_start),
        last_end: at(day.last_end),
        break_sec: day.break_sec,
        hints: day.hints.into_iter().map(to_hint).collect(),
        ..Default::default()
    }
}

fn to_booked(e: EntryRow) -> pb::BookedEntry {
    pb::BookedEntry {
        id: e.id,
        project_id: e.project_id,
        started_at: timestamp(e.started_at).into(),
        duration_sec: e.duration_sec,
        ..Default::default()
    }
}

fn to_contract(c: WorkTimeContract) -> pb::WorkTimeContract {
    pb::WorkTimeContract {
        id: c.id,
        user_id: c.user_id,
        org_id: c.org_id,
        valid_from: timestamp(c.valid_from).into(),
        weekly_hours_target: c.weekly_hours_target,
        note: c.note,
        leave_days_per_year: c.leave_days_per_year,
        work_days: c.work_days.unwrap_or_default(),
        employer: c.employer,
        created_at: timestamp(c.created_at).into(),
        ..Default::default()
    }
}

fn to_special_day(d: SpecialDayLike) -> pb::SpecialDay {
    let kind = match d.kind {
        SpecialDayKind::Holiday => pb::SpecialDayKind::SPECIAL_DAY_KIND_HOLIDAY,
        SpecialDayKind::Closure => pb::SpecialDayKind::SPECIAL_DAY_KIND_CLOSURE,
    };
    pb::SpecialDay {
        id: d.id,
        user_id: d.user_id,
        kind: kind.into(),
        half_day: d.half_day,
        date_from: d.date_from.to_string(),
        date_to: d.date_to.to_string(),
        yearly: d.yearly,
        note: d.note,
        ..Default::default()
    }
}

fn to_today(m: DayMode) -> pb::RecordingToday {
    pb::RecordingToday {
        mode: to_mode(m.mode),
        source: to_source(m.source),
        model_id: m.model_id,
        model_name: m.model_name,
        ..Default::default()
    }
}

fn to_mode_row(r: &RecordingModeRow) -> pb::ModeRow {
    pb::ModeRow {
        id: r.id.clone(),
        model_id: r.model_id.clone(),
        valid_from: r.valid_from.to_string(),
        mode: to_mode(r.mode),
        ..Default::default()
    }
}

fn to_assignment(a: WorkAssignmentRow) -> pb::Assignment {
    pb::Assignment {
        id: a.id,
        user_id: a.user_id,
        valid_from: a.valid_from.to_string(),
        model_id: a.model_id,
        mode: a.mode.map(to_mode).unwrap_or_default(),
        ..Default::default()
    }
}

fn to_model(m: WorkModel) -> pb::WorkModel {
    pb::WorkModel {
        id: m.defaults.id,
        name: m.name,
        mode: to_mode(m.mode),
        modes: m.modes.iter().map(to_mode_row).collect(),
        weekly_hours: m.defaults.weekly_hours,
        work_days: m.defaults.work_days.unwrap_or_default(),
        leave_days: m.defaults.leave_days,
        people: m.people,
        ..Default::default()
    }
}

// ── AttendanceService ────────────────────────────────────────────────────────

#[derive(Clone)]
struct Attendance(App);

impl Attendance {
    fn days(&self, days: Vec<RecordedDay>) -> Vec<pb::AttendanceDay> {
        days.into_iter().map(|d| to_day(&self.0.zone, d)).collect()
    }
}

impl pb::AttendanceService for Attendance {
    async fn history(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::HistoryRequest>,
    ) -> ServiceResult<pb::HistoryResponse> {
        let (Some(from), Some(to)) = (instant(&r.from), instant(&r.to)) else {
            return Err(invalid().into());
        };
        let days = attendance::history(&self.0, actor(&ctx)?, from, to, r.user_id).await?;
        Response::ok(pb::HistoryResponse { days: self.days(days), ..Default::default() })
    }

    async fn today(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::TodayRequest>,
    ) -> ServiceResult<pb::TodayResponse> {
        let (me, now) = (actor(&ctx)?, now_ms());
        let server_now = timestamp(now).into();
        let Some(org_id) = me.org_id.as_deref() else {
            return Response::ok(pb::TodayResponse { server_now, ..Default::default() });
        };
        let today = attendance_today(&self.0, Ids { org_id, user_id: &me.id }, now).await?;
        let zone = &self.0.zone;
        let open = today.day.records.iter().find(|r| r.clocked_out.is_none()).cloned();
        Response::ok(pb::TodayResponse {
            daily_target_sec: remaining_target_sec(today.day.day.target_sec, today.day.day.credit_sec),
            day: to_day(zone, today.day).into(),
            server_now,
            open_record: open.map(|r| to_record(zone, r)).into(),
            unresolved_prev: today.unresolved_prev.map(|r| to_record(zone, r)).into(),
            ..Default::default()
        })
    }

    async fn calendar_month(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::CalendarMonthRequest>,
    ) -> ServiceResult<pb::CalendarMonthResponse> {
        let days = attendance::calendar_month(&self.0, actor(&ctx)?, r.year, r.month, r.user_id).await?;
        Response::ok(pb::CalendarMonthResponse { days: self.days(days), ..Default::default() })
    }

    async fn clock_in(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ClockInRequest>,
    ) -> ServiceResult<pb::ClockInResponse> {
        let r#type = record_type(r.r#type)?.unwrap_or(RecordType::Work);
        let (id, clocked_in) = attendance::clock_in(&self.0, actor(&ctx)?, r#type, r.note).await?;
        let clocked_in = timestamp(clocked_in).into();
        Response::ok(pb::ClockInResponse { id, clocked_in, ..Default::default() })
    }

    async fn clock_out(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ClockOutRequest>,
    ) -> ServiceResult<pb::ClockOutResponse> {
        let (clocked_out, entries) = attendance::clock_out(&self.0, actor(&ctx)?, r.id, r.note).await?;
        Response::ok(pb::ClockOutResponse {
            clocked_out: timestamp(clocked_out).into(),
            entries: entries.into_iter().map(to_booked).collect(),
            ..Default::default()
        })
    }

    async fn resolve_unresolved(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ResolveUnresolvedRequest>,
    ) -> ServiceResult<pb::ResolveUnresolvedResponse> {
        let how = match r.action.as_known().ok_or_else(invalid)? {
            pb::ResolveAction::RESOLVE_ACTION_CORRECT => {
                Resolution::Correct(instant(&r.clocked_out).ok_or_else(invalid)?)
            }
            pb::ResolveAction::RESOLVE_ACTION_BUSINESS_TRIP => Resolution::BusinessTrip,
            pb::ResolveAction::RESOLVE_ACTION_IGNORE => Resolution::Ignore,
            pb::ResolveAction::RESOLVE_ACTION_UNSPECIFIED => return Err(invalid().into()),
        };
        attendance::resolve_unresolved(&self.0, actor(&ctx)?, r.id, how).await?;
        Response::ok(pb::ResolveUnresolvedResponse::default())
    }

    async fn correct_record(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::CorrectRecordRequest>,
    ) -> ServiceResult<pb::CorrectRecordResponse> {
        let patch = RecordPatch {
            clocked_in: instant(&r.clocked_in),
            clocked_out: instant(&r.clocked_out),
            r#type: record_type(r.r#type)?,
            note: r.note.map(str::to_owned),
        };
        attendance::correct_record(&self.0, actor(&ctx)?, r.id, &patch).await?;
        Response::ok(pb::CorrectRecordResponse::default())
    }

    async fn delete_record(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeleteRecordRequest>,
    ) -> ServiceResult<pb::DeleteRecordResponse> {
        attendance::delete_record(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::DeleteRecordResponse::default())
    }

    async fn add_absence(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::AddAbsenceRequest>,
    ) -> ServiceResult<pb::AddAbsenceResponse> {
        let r#type = match r.r#type.as_known().ok_or_else(invalid)? {
            pb::AbsenceType::ABSENCE_TYPE_VACATION => AbsenceType::Vacation,
            pb::AbsenceType::ABSENCE_TYPE_SICK => AbsenceType::Sick,
            pb::AbsenceType::ABSENCE_TYPE_OTHER => AbsenceType::Other,
            // Holidays are kept as special days.
            pb::AbsenceType::ABSENCE_TYPE_HOLIDAY | pb::AbsenceType::ABSENCE_TYPE_UNSPECIFIED => {
                return Err(invalid().into());
            }
        };
        let id =
            attendance::add_absence(&self.0, actor(&ctx)?, parse_date(r.date)?, r#type, r.half_day, r.note)
                .await?;
        Response::ok(pb::AddAbsenceResponse { id, ..Default::default() })
    }

    async fn delete_absence(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeleteAbsenceRequest>,
    ) -> ServiceResult<pb::DeleteAbsenceResponse> {
        attendance::delete_absence(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::DeleteAbsenceResponse::default())
    }
}

// ── WorktimeService ──────────────────────────────────────────────────────────

#[derive(Clone)]
struct Worktime(App);

impl pb::WorktimeService for Worktime {
    async fn get_settings(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::GetSettingsRequest>,
    ) -> ServiceResult<pb::GetSettingsResponse> {
        let (org, kept) = settings::get_settings(&self.0, actor(&ctx)?).await?;
        let (special_days, members) = kept.map(|k| (k.special_days, k.members)).unwrap_or_default();
        let member = |(id, name)| pb::MemberName { id, name, ..Default::default() };
        Response::ok(pb::GetSettingsResponse {
            work_days: org.work_days(),
            weekly_hours_target: org.weekly_hours_target,
            leave_approval: org.leave_approval,
            leave_carryover_until: org.leave_carryover_until,
            default_leave_days: org.default_leave_days,
            special_days: special_days.into_iter().map(to_special_day).collect(),
            members: members.into_iter().map(member).collect(),
            ..Default::default()
        })
    }

    async fn get_own_contracts(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::GetOwnContractsRequest>,
    ) -> ServiceResult<pb::GetOwnContractsResponse> {
        let own = work_contracts::get_own_contracts(&self.0, actor(&ctx)?).await?;
        Response::ok(pb::GetOwnContractsResponse {
            contracts: own.contracts.into_iter().map(to_contract).collect(),
            contracts_editable: own.editable,
            active_weekly_hours: own.active_weekly_hours,
            ..Default::default()
        })
    }

    async fn list_member_worktimes(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::ListMemberWorktimesRequest>,
    ) -> ServiceResult<pb::ListMemberWorktimesResponse> {
        let member = |m: settings::MemberWorktime| {
            let (active_weekly_hours, active_contract_id) = m.active_contract.unzip();
            pb::MemberWorktime {
                user_id: m.user_id,
                recording: to_today(m.recording).into(),
                has_contract: m.has_contract,
                active_weekly_hours,
                active_contract_id,
                ..Default::default()
            }
        };
        let members = settings::list_member_worktimes(&self.0, actor(&ctx)?).await?;
        Response::ok(pb::ListMemberWorktimesResponse {
            members: members.into_iter().map(member).collect(),
            ..Default::default()
        })
    }

    async fn upsert_contract(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::UpsertContractRequest>,
    ) -> ServiceResult<pb::UpsertContractResponse> {
        let contract = NewContract {
            user_id: r.user_id,
            valid_from: parse_date(r.valid_from)?,
            weekly_hours_target: r.weekly_hours_target,
            note: r.note,
            leave_days_per_year: r.leave_days_per_year,
            work_days: &r.work_days,
            employer: r.employer,
        };
        let id = work_contracts::upsert_contract(&self.0, actor(&ctx)?, contract).await?;
        Response::ok(pb::UpsertContractResponse { id, ..Default::default() })
    }

    async fn delete_contract(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeleteContractRequest>,
    ) -> ServiceResult<pb::DeleteContractResponse> {
        work_contracts::delete_contract(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::DeleteContractResponse::default())
    }

    async fn contracts_for_user(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ContractsForUserRequest>,
    ) -> ServiceResult<pb::ContractsForUserResponse> {
        let contracts = work_contracts::get_contracts_for_user(&self.0, actor(&ctx)?, r.user_id).await?;
        Response::ok(pb::ContractsForUserResponse {
            contracts: contracts.into_iter().map(to_contract).collect(),
            ..Default::default()
        })
    }

    async fn contract_defaults(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ContractDefaultsRequest>,
    ) -> ServiceResult<pb::ContractDefaultsResponse> {
        let d =
            recording::contract_defaults(&self.0, actor(&ctx)?, r.user_id, parse_date(r.valid_from)?).await?;
        let source = match d.source {
            DefaultsSource::Model => pb::DefaultsSource::DEFAULTS_SOURCE_MODEL,
            DefaultsSource::Contract => pb::DefaultsSource::DEFAULTS_SOURCE_CONTRACT,
            DefaultsSource::Organisation => pb::DefaultsSource::DEFAULTS_SOURCE_ORGANISATION,
        };
        Response::ok(pb::ContractDefaultsResponse {
            weekly_hours: d.weekly_hours,
            work_days: d.work_days.unwrap_or_default(),
            leave_days: d.leave_days,
            source: source.into(),
            ..Default::default()
        })
    }

    async fn update_settings(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::UpdateSettingsRequest>,
    ) -> ServiceResult<pb::UpdateSettingsResponse> {
        settings::update_work_settings(&self.0, actor(&ctx)?, r.weekly_hours_target, &r.work_days).await?;
        Response::ok(pb::UpdateSettingsResponse::default())
    }

    async fn update_leave_settings(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::UpdateLeaveSettingsRequest>,
    ) -> ServiceResult<pb::UpdateLeaveSettingsResponse> {
        let patch = LeaveSettingsPatch {
            leave_approval: r.leave_approval,
            leave_carryover_until: r.leave_carryover_until.map(str::to_owned),
            default_leave_days: change(r.default_leave_days, r.clear_default_leave_days),
        };
        settings::update_leave_settings(&self.0, actor(&ctx)?, &patch).await?;
        Response::ok(pb::UpdateLeaveSettingsResponse::default())
    }

    async fn add_holiday(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::AddHolidayRequest>,
    ) -> ServiceResult<pb::AddHolidayResponse> {
        let holiday = NewSpecialDay {
            kind: SpecialDayKind::Holiday,
            half_day: r.half_day,
            date_from: parse_date(r.date)?,
            date_to: None,
            yearly: false,
            note: r.note,
            user_id: None,
        };
        let id = special_days::add_special_day(&self.0, actor(&ctx)?, holiday).await?;
        Response::ok(pb::AddHolidayResponse { id, ..Default::default() })
    }

    async fn delete_holiday(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeleteHolidayRequest>,
    ) -> ServiceResult<pb::DeleteHolidayResponse> {
        special_days::delete_special_day(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::DeleteHolidayResponse::default())
    }
}

// ── WorktimeSpecialDaysService ───────────────────────────────────────────────

#[derive(Clone)]
struct SpecialDays(App);

impl pb::WorktimeSpecialDaysService for SpecialDays {
    async fn list(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::WorktimeSpecialDaysServiceListRequest>,
    ) -> ServiceResult<pb::WorktimeSpecialDaysServiceListResponse> {
        let list = special_days::list_special_days(&self.0, actor(&ctx)?).await?;
        Response::ok(pb::WorktimeSpecialDaysServiceListResponse {
            special_days: list.into_iter().map(to_special_day).collect(),
            ..Default::default()
        })
    }

    async fn add(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::WorktimeSpecialDaysServiceAddRequest>,
    ) -> ServiceResult<pb::WorktimeSpecialDaysServiceAddResponse> {
        let kind = match r.kind.as_known().ok_or_else(invalid)? {
            pb::SpecialDayKind::SPECIAL_DAY_KIND_HOLIDAY => SpecialDayKind::Holiday,
            pb::SpecialDayKind::SPECIAL_DAY_KIND_CLOSURE => SpecialDayKind::Closure,
            pb::SpecialDayKind::SPECIAL_DAY_KIND_UNSPECIFIED => return Err(invalid().into()),
        };
        let new = NewSpecialDay {
            kind,
            half_day: r.half_day,
            date_from: parse_date(r.date_from)?,
            date_to: r.date_to.map(parse_date).transpose()?,
            yearly: r.yearly,
            note: r.note,
            user_id: r.user_id,
        };
        let id = special_days::add_special_day(&self.0, actor(&ctx)?, new).await?;
        Response::ok(pb::WorktimeSpecialDaysServiceAddResponse { id, ..Default::default() })
    }

    async fn delete(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::WorktimeSpecialDaysServiceDeleteRequest>,
    ) -> ServiceResult<pb::WorktimeSpecialDaysServiceDeleteResponse> {
        special_days::delete_special_day(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::WorktimeSpecialDaysServiceDeleteResponse::default())
    }
}

// ── WorktimeRecordingService ─────────────────────────────────────────────────

#[derive(Clone)]
struct RecordingModes(App);

impl pb::WorktimeRecordingService for RecordingModes {
    async fn get(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::WorktimeRecordingServiceGetRequest>,
    ) -> ServiceResult<pb::WorktimeRecordingServiceGetResponse> {
        let p = recording::get(&self.0, actor(&ctx)?, r.user_id).await?;
        let model = |(name, m): (String, acta_rules::worktime::contract_defaults::ModelDefaultsLike)| {
            pb::ModelName { id: m.id, name, ..Default::default() }
        };
        Response::ok(pb::WorktimeRecordingServiceGetResponse {
            today: to_today(p.today).into(),
            organisation: p.recording.organisation().map(to_mode_row).collect(),
            person: p.recording.assignments.into_iter().map(to_assignment).collect(),
            models: p.recording.models.into_iter().map(model).collect(),
            editable: p.editable,
            default_editable: p.default_editable,
            ..Default::default()
        })
    }

    async fn set_default(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SetDefaultRequest>,
    ) -> ServiceResult<pb::SetDefaultResponse> {
        let mode = mode(r.mode)?.ok_or_else(invalid)?;
        let id = recording::set_default(&self.0, actor(&ctx)?, parse_date(r.valid_from)?, mode).await?;
        Response::ok(pb::SetDefaultResponse { id, ..Default::default() })
    }

    async fn delete_default(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeleteDefaultRequest>,
    ) -> ServiceResult<pb::DeleteDefaultResponse> {
        recording::delete_default(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::DeleteDefaultResponse::default())
    }

    async fn set_person(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SetPersonRequest>,
    ) -> ServiceResult<pb::SetPersonResponse> {
        let setting = PersonSetting {
            user_id: r.user_id,
            valid_from: parse_date(r.valid_from)?,
            model_id: r.model_id,
            mode: mode(r.mode)?,
            create_contract: r.create_contract,
        };
        let id = recording::set_person(&self.0, actor(&ctx)?, setting).await?;
        Response::ok(pb::SetPersonResponse { id, ..Default::default() })
    }

    async fn delete_person(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeletePersonRequest>,
    ) -> ServiceResult<pb::DeletePersonResponse> {
        recording::delete_person(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::DeletePersonResponse::default())
    }
}

// ── WorktimeModelsService ────────────────────────────────────────────────────

#[derive(Clone)]
struct Models(App);

impl pb::WorktimeModelsService for Models {
    async fn list(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::WorktimeModelsServiceListRequest>,
    ) -> ServiceResult<pb::WorktimeModelsServiceListResponse> {
        let models = recording::list_models(&self.0, actor(&ctx)?).await?;
        Response::ok(pb::WorktimeModelsServiceListResponse {
            models: models.into_iter().map(to_model).collect(),
            ..Default::default()
        })
    }

    async fn create(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::WorktimeModelsServiceCreateRequest>,
    ) -> ServiceResult<pb::WorktimeModelsServiceCreateResponse> {
        let fields = ModelFields {
            weekly_hours: Some(r.weekly_hours),
            work_days: change((!r.work_days.is_empty()).then(|| r.work_days.to_vec()), false),
            leave_days: Some(r.leave_days),
        };
        let mode = mode(r.mode)?.ok_or_else(invalid)?;
        let id = recording::create_model(&self.0, actor(&ctx)?, r.name, mode, &fields).await?;
        Response::ok(pb::WorktimeModelsServiceCreateResponse { id, ..Default::default() })
    }

    async fn update(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::WorktimeModelsServiceUpdateRequest>,
    ) -> ServiceResult<pb::WorktimeModelsServiceUpdateResponse> {
        let work_days = (!r.work_days.is_empty()).then(|| r.work_days.to_vec());
        let fields = ModelFields {
            weekly_hours: change(r.weekly_hours, r.clear_weekly_hours),
            work_days: change(work_days, r.clear_work_days),
            leave_days: change(r.leave_days, r.clear_leave_days),
        };
        recording::update_model(&self.0, actor(&ctx)?, r.id, r.name, &fields).await?;
        Response::ok(pb::WorktimeModelsServiceUpdateResponse::default())
    }

    async fn set_mode(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SetModeRequest>,
    ) -> ServiceResult<pb::SetModeResponse> {
        let mode = mode(r.mode)?.ok_or_else(invalid)?;
        let id =
            recording::set_model_mode(&self.0, actor(&ctx)?, r.id, parse_date(r.valid_from)?, mode).await?;
        Response::ok(pb::SetModeResponse { id, ..Default::default() })
    }

    async fn delete_mode(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeleteModeRequest>,
    ) -> ServiceResult<pb::DeleteModeResponse> {
        recording::delete_model_mode(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::DeleteModeResponse::default())
    }

    async fn delete(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::WorktimeModelsServiceDeleteRequest>,
    ) -> ServiceResult<pb::WorktimeModelsServiceDeleteResponse> {
        recording::delete_model(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::WorktimeModelsServiceDeleteResponse::default())
    }
}

// ── NotificationRemindersService ─────────────────────────────────────────────

#[derive(Clone)]
struct Reminders(App);

impl pb::NotificationRemindersService for Reminders {
    async fn run(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::RunRequest>,
    ) -> ServiceResult<pb::RunResponse> {
        actor(&ctx)?;
        let sent = reminders::run_reminders(&self.0, instant(&r.now).unwrap_or_else(now_ms)).await?;
        Response::ok(pb::RunResponse {
            timers: sent.timers,
            attendance: sent.attendance,
            missing: sent.missing,
            carryover: sent.carryover,
            pruned: sent.pruned,
            ..Default::default()
        })
    }
}
