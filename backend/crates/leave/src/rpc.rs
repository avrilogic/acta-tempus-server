//! The services of this area. They translate between protobuf and the use cases
//! and decide nothing.

use std::sync::Arc;

use acta_platform::access::{Access, Need};
use acta_platform::holiday_regions::{self, load_holiday_regions};
use acta_platform::language::say;
use acta_platform::rpc::{actor, timestamp};
use acta_platform::zone::parse_date;
use acta_platform::{App, Error, Result};
use acta_rules::agent::text::utf16_len;
use acta_rules::i18n::Text;
use acta_rules::leave::balance::{AdjustmentKind, AdjustmentLike, YearBalance};
use acta_rules::leave::dates::year_of;
use acta_rules::leave::days::{
    AbsenceType, CostedDay, DayCost, DayHoliday, DayInput, DayReason, HolidaySource, LeaveStatus,
};
use acta_rules::leave::entitlement::{
    EmploymentEntitlement, EntitlementResult, EntitlementRule, TwelfthsReason,
};
use acta_rules::leave::requests::{LeavePreview, LeaveRange, LeaveRow, PreviewDay, PreviewReason};
use acta_rules::permissions::Ability;
use acta_rules::text;
use buffa::{EnumValue, Inline, MessageField};
use buffa_types::google::protobuf::Timestamp;
use connectrpc::{RequestContext, Response, Router, ServiceRequest, ServiceResult};
use jiff::civil::Date;

use crate::holidays::{self, ConfigChange, SyncConfig};
use crate::leave_account::{self, EmploymentYear, NewAdjustment, YearChange};
use crate::leave_requests::{self, PendingRequest, TeamDay, TeamDayKind, TeamHeaderDay, TeamMember};
use crate::pb::{self, HolidaysServiceExt, LeaveServiceExt};

/// What each call needs; the server refuses what is not here. Whose leave it
/// is about decides the rest, in the use cases.
pub const ACCESS: &Access = &[
    ("acta.leave.v1.LeaveService/Preview", Need::SignedIn),
    ("acta.leave.v1.LeaveService/Create", Need::SignedIn),
    ("acta.leave.v1.LeaveService/Update", Need::SignedIn),
    ("acta.leave.v1.LeaveService/Withdraw", Need::SignedIn),
    ("acta.leave.v1.LeaveService/HalfDay", Need::SignedIn),
    ("acta.leave.v1.LeaveService/Get", Need::SignedIn),
    ("acta.leave.v1.LeaveService/List", Need::SignedIn),
    ("acta.leave.v1.LeaveService/Decide", Need::SignedIn),
    ("acta.leave.v1.LeaveService/Pending", Need::SignedIn),
    ("acta.leave.v1.LeaveService/Team", Need::SignedIn),
    ("acta.leave.v1.LeaveService/Days", Need::SignedIn),
    ("acta.leave.v1.LeaveService/Balance", Need::SignedIn),
    ("acta.leave.v1.LeaveService/SetYear", Need::SignedIn),
    ("acta.leave.v1.LeaveService/AddAdjustment", Need::SignedIn),
    ("acta.leave.v1.LeaveService/DeleteAdjustment", Need::SignedIn),
    ("acta.leave.v1.LeaveService/PreviousEmployer", Need::SignedIn),
    ("acta.leave.v1.LeaveService/SetPreviousEmployer", Need::SignedIn),
    ("acta.leave.v1.LeaveService/Certificate", Need::SignedIn),
    ("acta.leave.v1.HolidaysService/Overview", Need::Can(Ability::AdminAccess)),
    ("acta.leave.v1.HolidaysService/Preview", Need::Can(Ability::AdminAccess)),
    ("acta.leave.v1.HolidaysService/UpdateConfig", Need::Can(Ability::AdminAccess)),
    ("acta.leave.v1.HolidaysService/Sync", Need::Can(Ability::AdminAccess)),
    ("acta.leave.v1.HolidaysService/RefreshRegions", Need::Can(Ability::AdminAccess)),
    ("acta.leave.v1.HolidaysService/Regions", Need::Can(Ability::HolidaysManage)),
    ("acta.leave.v1.HolidaysService/SetSubscription", Need::Can(Ability::HolidaysManage)),
];

/// Adds the services of this area.
pub fn register(app: &App, router: Router) -> Router {
    let router = Arc::new(Leave(app.clone())).register(router);
    Arc::new(Holidays(app.clone())).register(router)
}

// ── Requests ─────────────────────────────────────────────────────────────────

fn invalid() -> Error {
    Error::invalid(Text::new("Ungültige Eingabe.", "Invalid input."))
}

fn year(year: i32) -> Result<i32> {
    (1970..=2100).contains(&year).then_some(year).ok_or_else(invalid)
}

/// Days of an account, `min` to 366.
fn amount(days: f64, min: f64) -> Result<f64> {
    (min..=366.0).contains(&days).then_some(days).ok_or_else(invalid)
}

fn note(text: Option<&str>) -> Result<Option<&str>> {
    if text.is_some_and(|text| utf16_len(text) > 500) { Err(invalid()) } else { Ok(text) }
}

fn range(from: &str, to: &str, half_start: bool, half_end: bool) -> Result<LeaveRange> {
    Ok(LeaveRange { from: parse_date(from)?, to: parse_date(to)?, half_start, half_end })
}

/// Set, cleared or left as it is.
fn change(days: Option<f64>, clear: bool) -> Result<Option<Option<f64>>> {
    if clear {
        return Ok(Some(None));
    }
    Ok(days.map(|days| amount(days, -366.0)).transpose()?.map(Some))
}

fn adjustment_kind(kind: EnumValue<pb::AdjustmentKind>) -> Result<AdjustmentKind> {
    match kind.as_known().ok_or_else(invalid)? {
        pb::AdjustmentKind::ADJUSTMENT_KIND_PREVIOUS_EMPLOYER => Ok(AdjustmentKind::PreviousEmployer),
        pb::AdjustmentKind::ADJUSTMENT_KIND_PAYOUT => Ok(AdjustmentKind::Payout),
        pb::AdjustmentKind::ADJUSTMENT_KIND_CORRECTION => Ok(AdjustmentKind::Correction),
        pb::AdjustmentKind::ADJUSTMENT_KIND_FORFEITURE => Ok(AdjustmentKind::Forfeiture),
        pb::AdjustmentKind::ADJUSTMENT_KIND_UNSPECIFIED => Err(invalid()),
    }
}

// ── Answers ──────────────────────────────────────────────────────────────────

fn at(ms: Option<i64>) -> MessageField<Timestamp, Inline<Timestamp>> {
    ms.map(timestamp).into()
}

fn key(day: Option<Date>) -> Option<String> {
    day.map(|day| day.to_string())
}

fn to_status(status: LeaveStatus) -> EnumValue<pb::LeaveStatus> {
    match status {
        LeaveStatus::Requested => pb::LeaveStatus::LEAVE_STATUS_REQUESTED,
        LeaveStatus::Approved => pb::LeaveStatus::LEAVE_STATUS_APPROVED,
        LeaveStatus::Declined => pb::LeaveStatus::LEAVE_STATUS_DECLINED,
        LeaveStatus::Withdrawn => pb::LeaveStatus::LEAVE_STATUS_WITHDRAWN,
    }
    .into()
}

fn status_or_none(status: Option<LeaveStatus>) -> EnumValue<pb::LeaveStatus> {
    status.map(to_status).unwrap_or_default()
}

fn to_leave(l: LeaveRow) -> pb::Leave {
    pb::Leave {
        id: l.id,
        user_id: l.user_id,
        from: l.range.from.to_string(),
        to: l.range.to.to_string(),
        half_start: l.range.half_start,
        half_end: l.range.half_end,
        status: to_status(l.status),
        note: l.note,
        decision_note: l.decision_note,
        version: l.version,
        created_at: timestamp(l.created_at).into(),
        updated_at: timestamp(l.updated_at).into(),
        ..Default::default()
    }
}

fn to_pending(r: PendingRequest) -> pb::PendingLeave {
    let l = r.leave;
    pb::PendingLeave {
        id: l.id,
        user_id: l.user_id,
        from: l.range.from.to_string(),
        to: l.range.to.to_string(),
        half_start: l.range.half_start,
        half_end: l.range.half_end,
        status: to_status(l.status),
        note: l.note,
        decision_note: l.decision_note,
        version: l.version,
        created_at: timestamp(l.created_at).into(),
        updated_at: timestamp(l.updated_at).into(),
        name: r.name,
        days: r.days,
        ..Default::default()
    }
}

fn to_day_holiday(h: DayHoliday) -> pb::DayHoliday {
    let source = match h.source {
        HolidaySource::Imported => pb::HolidaySource::HOLIDAY_SOURCE_IMPORTED,
        HolidaySource::Organization => pb::HolidaySource::HOLIDAY_SOURCE_ORGANIZATION,
        HolidaySource::Person => pb::HolidaySource::HOLIDAY_SOURCE_PERSON,
    };
    pb::DayHoliday { half: h.half, name: h.name, source: source.into(), ..Default::default() }
}

fn to_day_input(input: DayInput) -> pb::DayInput {
    let closure = input.closure.map(|c| pb::DayClosure {
        id: c.id,
        half: c.half,
        note: c.note,
        personal: c.personal,
        ..Default::default()
    });
    let absence = input.absence.map(|a| pb::DayAbsence {
        id: a.id,
        r#type: match a.r#type {
            AbsenceType::Sick => pb::AbsenceType::ABSENCE_TYPE_SICK,
            AbsenceType::Other | AbsenceType::Vacation => pb::AbsenceType::ABSENCE_TYPE_OTHER,
        }
        .into(),
        half: a.half,
        note: a.note,
        ..Default::default()
    });
    let leave = input.leave.map(|l| pb::DayLeave {
        id: l.id,
        half: l.half,
        status: to_status(l.status),
        note: l.note,
        legacy: l.legacy,
        ..Default::default()
    });
    pb::DayInput {
        employed: input.employed,
        work_day: input.work_day,
        holiday: input.holiday.map(to_day_holiday).into(),
        closure: closure.into(),
        absence: absence.into(),
        leave: leave.into(),
        ..Default::default()
    }
}

fn to_day_cost(cost: DayCost) -> pb::DayCost {
    let reason = match cost.reason {
        DayReason::NotEmployed => pb::DayReason::DAY_REASON_NOT_EMPLOYED,
        DayReason::NonWorkDay => pb::DayReason::DAY_REASON_NON_WORK_DAY,
        DayReason::Holiday => pb::DayReason::DAY_REASON_HOLIDAY,
        DayReason::Sick => pb::DayReason::DAY_REASON_SICK,
        DayReason::Other => pb::DayReason::DAY_REASON_OTHER,
        DayReason::Closure => pb::DayReason::DAY_REASON_CLOSURE,
        DayReason::Leave => pb::DayReason::DAY_REASON_LEAVE,
        DayReason::Work => pb::DayReason::DAY_REASON_WORK,
    };
    pb::DayCost {
        capacity: cost.capacity,
        holiday: cost.holiday,
        absence: cost.absence,
        closure: cost.closure,
        leave: cost.leave,
        reason: reason.into(),
        ..Default::default()
    }
}

fn to_costed_day(day: CostedDay) -> pb::CostedDay {
    pb::CostedDay {
        key: day.key.to_string(),
        input: to_day_input(day.input).into(),
        cost: to_day_cost(day.cost).into(),
        ..Default::default()
    }
}

fn to_preview_day(day: PreviewDay) -> pb::PreviewDay {
    let reason = match day.reason {
        PreviewReason::Leave => pb::PreviewReason::PREVIEW_REASON_LEAVE,
        PreviewReason::NotEmployed => pb::PreviewReason::PREVIEW_REASON_NOT_EMPLOYED,
        PreviewReason::NonWorkDay => pb::PreviewReason::PREVIEW_REASON_NON_WORK_DAY,
        PreviewReason::Holiday => pb::PreviewReason::PREVIEW_REASON_HOLIDAY,
        PreviewReason::Sick => pb::PreviewReason::PREVIEW_REASON_SICK,
        PreviewReason::Other => pb::PreviewReason::PREVIEW_REASON_OTHER,
        PreviewReason::Closure => pb::PreviewReason::PREVIEW_REASON_CLOSURE,
        PreviewReason::Overlap => pb::PreviewReason::PREVIEW_REASON_OVERLAP,
    };
    let closure =
        day.closure.map(|c| pb::PreviewClosure { note: c.note, half: c.half, ..Default::default() });
    pb::PreviewDay {
        key: day.key.to_string(),
        cost: day.cost,
        reason: reason.into(),
        half_leave: day.half_leave,
        holiday: day.holiday.map(to_day_holiday).into(),
        closure: closure.into(),
        ..Default::default()
    }
}

fn to_preview(p: LeavePreview) -> pb::LeaveServicePreviewResponse {
    let years = p.years.into_iter().map(|y| pb::PreviewYear {
        year: y.year,
        cost: y.cost,
        has_account: y.has_account,
        available_after: y.available_after,
        ..Default::default()
    });
    let overlaps = p.overlaps.into_iter().map(|o| pb::Overlap {
        id: o.id,
        from: o.from.to_string(),
        to: o.to.to_string(),
        ..Default::default()
    });
    let colleagues = p.colleagues.into_iter().map(|c| pb::Colleague {
        name: c.name,
        from: c.from.to_string(),
        to: c.to.to_string(),
        ..Default::default()
    });
    pb::LeaveServicePreviewResponse {
        days: p.days.into_iter().map(to_preview_day).collect(),
        total: p.total,
        years: years.collect(),
        overlaps: overlaps.collect(),
        past_locked: p.past_locked,
        needs_approval: p.needs_approval,
        colleagues: colleagues.collect(),
        ..Default::default()
    }
}

fn to_header_day(day: TeamHeaderDay) -> pb::TeamHeaderDay {
    let holiday = day.holiday.map(|(name, half)| pb::TeamHoliday { name, half, ..Default::default() });
    let closure = day.closure.map(|(note, half)| pb::TeamClosure { note, half, ..Default::default() });
    pb::TeamHeaderDay {
        key: day.key.to_string(),
        holiday: holiday.into(),
        closure: closure.into(),
        away: day.away,
        ..Default::default()
    }
}

fn to_team_day(day: TeamDay) -> (String, pb::TeamDay) {
    let kind = match day.kind {
        TeamDayKind::Leave => pb::TeamDayKind::TEAM_DAY_KIND_LEAVE,
        TeamDayKind::Requested => pb::TeamDayKind::TEAM_DAY_KIND_REQUESTED,
        TeamDayKind::Sick => pb::TeamDayKind::TEAM_DAY_KIND_SICK,
        TeamDayKind::Other => pb::TeamDayKind::TEAM_DAY_KIND_OTHER,
        TeamDayKind::Away => pb::TeamDayKind::TEAM_DAY_KIND_AWAY,
        TeamDayKind::Closure => pb::TeamDayKind::TEAM_DAY_KIND_CLOSURE,
    };
    let team_day =
        pb::TeamDay { kind: kind.into(), half: day.half, leave_id: day.leave_id, ..Default::default() };
    (day.key.to_string(), team_day)
}

fn to_team_member(m: TeamMember) -> pb::TeamMember {
    pb::TeamMember {
        id: m.id,
        name: m.name,
        color: m.color,
        days: m.days.into_iter().map(to_team_day).collect(),
        ..Default::default()
    }
}

fn to_employment(e: EmploymentEntitlement) -> pb::EmploymentEntitlement {
    let rule = match e.rule {
        EntitlementRule::Full => pb::EntitlementRule::ENTITLEMENT_RULE_FULL,
        EntitlementRule::Twelfths => pb::EntitlementRule::ENTITLEMENT_RULE_TWELFTHS,
    };
    let reason = match e.reason {
        None => pb::TwelfthsReason::TWELFTHS_REASON_UNSPECIFIED,
        Some(TwelfthsReason::JoinedSecondHalf) => pb::TwelfthsReason::TWELFTHS_REASON_JOINED_SECOND_HALF,
        Some(TwelfthsReason::LeftBeforeWaiting) => pb::TwelfthsReason::TWELFTHS_REASON_LEFT_BEFORE_WAITING,
        Some(TwelfthsReason::LeftFirstHalf) => pb::TwelfthsReason::TWELFTHS_REASON_LEFT_FIRST_HALF,
    };
    let rates = e.rates.into_iter().map(|r| pb::EntitlementRate {
        from: r.from.to_string(),
        to: r.to.to_string(),
        days: r.days,
        ..Default::default()
    });
    pb::EmploymentEntitlement {
        start: e.start.to_string(),
        end: key(e.end),
        employer: e.employer,
        has_account: e.has_account,
        waiting_end: e.waiting_end.to_string(),
        rule: rule.into(),
        reason: reason.into(),
        months: e.months,
        rates: rates.collect(),
        raw: e.raw,
        rounded_up: e.rounded_up,
        days: e.days,
        previous_employer: e.previous_employer,
        owed: e.owed,
        ..Default::default()
    }
}

fn to_entitlement(e: EntitlementResult) -> pb::Entitlement {
    pb::Entitlement {
        year: e.year,
        has_account: e.has_account,
        total: e.total,
        employments: e.employments.into_iter().map(to_employment).collect(),
        ..Default::default()
    }
}

fn to_adjustment(a: AdjustmentLike) -> pb::Adjustment {
    let kind = match a.kind {
        AdjustmentKind::PreviousEmployer => pb::AdjustmentKind::ADJUSTMENT_KIND_PREVIOUS_EMPLOYER,
        AdjustmentKind::Payout => pb::AdjustmentKind::ADJUSTMENT_KIND_PAYOUT,
        AdjustmentKind::Correction => pb::AdjustmentKind::ADJUSTMENT_KIND_CORRECTION,
        AdjustmentKind::Forfeiture => pb::AdjustmentKind::ADJUSTMENT_KIND_FORFEITURE,
    };
    pb::Adjustment {
        id: a.id,
        year: a.year,
        kind: kind.into(),
        days: a.days,
        note: a.note,
        date: key(a.date),
        created_by: a.created_by,
        created_at: timestamp(a.created_at).into(),
        ..Default::default()
    }
}

fn to_balance(b: YearBalance) -> pb::YearBalance {
    let by_hand = b.r#override.map(|o| pb::EntitlementOverride {
        days: o.days,
        note: o.note,
        by: o.by,
        at: at(o.at),
        ..Default::default()
    });
    pb::YearBalance {
        year: b.year,
        has_account: b.has_account,
        entitlement: to_entitlement(b.entitlement).into(),
        r#override: by_hand.into(),
        entitlement_days: b.entitlement_days,
        carry_in: b.carry_in,
        carry_in_manual: b.carry_in_manual,
        carry_until: key(b.carry_until),
        carry_used: b.carry_used,
        carry_left: b.carry_left,
        carry_expired: b.carry_expired,
        adjustments: b.adjustments.into_iter().map(to_adjustment).collect(),
        adjustments_total: b.adjustments_total,
        taken: b.taken,
        planned: b.planned,
        requested: b.requested,
        closure_days: b.closure_days,
        available: b.available,
        ..Default::default()
    }
}

fn to_employment_year(e: EmploymentYear) -> pb::EmploymentYear {
    pb::EmploymentYear {
        start: e.start.to_string(),
        end: key(e.end),
        employer: e.employer,
        from: e.from.to_string(),
        to: e.to.to_string(),
        owed: e.owed,
        granted: e.granted,
        paid_out: e.paid_out,
        ..Default::default()
    }
}

// ── LeaveService ─────────────────────────────────────────────────────────────

#[derive(Clone)]
struct Leave(App);

impl pb::LeaveService for Leave {
    async fn preview(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServicePreviewRequest>,
    ) -> ServiceResult<pb::LeaveServicePreviewResponse> {
        let range = range(r.from, r.to, r.half_start, r.half_end)?;
        let preview = leave_requests::preview_leave(&self.0, actor(&ctx)?, r.user_id, range, r.id).await?;
        Response::ok(to_preview(preview))
    }

    async fn create(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceCreateRequest>,
    ) -> ServiceResult<pb::LeaveServiceCreateResponse> {
        let range = range(r.from, r.to, r.half_start, r.half_end)?;
        let note = note(r.note)?.unwrap_or_default();
        let saved = leave_requests::create_leave(&self.0, actor(&ctx)?, r.user_id, range, note).await?;
        Response::ok(pb::LeaveServiceCreateResponse {
            id: saved.id,
            version: saved.version,
            status: status_or_none(saved.status),
            ..Default::default()
        })
    }

    async fn update(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceUpdateRequest>,
    ) -> ServiceResult<pb::LeaveServiceUpdateResponse> {
        let range = range(r.from, r.to, r.half_start, r.half_end)?;
        let note = note(r.note)?;
        let saved = leave_requests::update_leave(&self.0, actor(&ctx)?, r.id, r.version, range, note).await?;
        Response::ok(pb::LeaveServiceUpdateResponse {
            id: saved.id,
            version: saved.version,
            status: status_or_none(saved.status),
            ..Default::default()
        })
    }

    async fn withdraw(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceWithdrawRequest>,
    ) -> ServiceResult<pb::LeaveServiceWithdrawResponse> {
        leave_requests::withdraw_leave(&self.0, actor(&ctx)?, r.id, Some(r.version)).await?;
        Response::ok(pb::LeaveServiceWithdrawResponse { id: r.id.to_owned(), ..Default::default() })
    }

    async fn half_day(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceHalfDayRequest>,
    ) -> ServiceResult<pb::LeaveServiceHalfDayResponse> {
        let day = parse_date(r.day)?;
        let saved = leave_requests::set_half_day(&self.0, actor(&ctx)?, r.id, r.version, day, r.half).await?;
        Response::ok(pb::LeaveServiceHalfDayResponse {
            id: saved.id,
            version: saved.version,
            split_id: saved.split_id,
            status: status_or_none(saved.status),
            ..Default::default()
        })
    }

    async fn get(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceGetRequest>,
    ) -> ServiceResult<pb::LeaveServiceGetResponse> {
        let leave = leave_requests::get_leave(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::LeaveServiceGetResponse { leave: to_leave(leave).into(), ..Default::default() })
    }

    async fn list(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceListRequest>,
    ) -> ServiceResult<pb::LeaveServiceListResponse> {
        let (from, to) = (parse_date(r.from)?, parse_date(r.to)?);
        let me = actor(&ctx)?;
        let leaves =
            leave_requests::list_leaves(&self.0, me, r.user_id, from, to, r.include_declined).await?;
        Response::ok(pb::LeaveServiceListResponse {
            leaves: leaves.into_iter().map(to_leave).collect(),
            ..Default::default()
        })
    }

    async fn decide(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceDecideRequest>,
    ) -> ServiceResult<pb::LeaveServiceDecideResponse> {
        let note = note(r.note)?.unwrap_or_default();
        let version =
            leave_requests::decide_leave(&self.0, actor(&ctx)?, r.id, r.version, r.approve, note).await?;
        Response::ok(pb::LeaveServiceDecideResponse { id: r.id.to_owned(), version, ..Default::default() })
    }

    async fn pending(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::LeaveServicePendingRequest>,
    ) -> ServiceResult<pb::LeaveServicePendingResponse> {
        let requests = leave_requests::pending_requests(&self.0, actor(&ctx)?).await?;
        Response::ok(pb::LeaveServicePendingResponse {
            requests: requests.into_iter().map(to_pending).collect(),
            ..Default::default()
        })
    }

    async fn team(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceTeamRequest>,
    ) -> ServiceResult<pb::LeaveServiceTeamResponse> {
        let (from, to) = (parse_date(r.from)?, parse_date(r.to)?);
        let team = leave_requests::team_leave(&self.0, actor(&ctx)?, from, to).await?;
        Response::ok(pb::LeaveServiceTeamResponse {
            header: team.header.into_iter().map(to_header_day).collect(),
            members: team.members.into_iter().map(to_team_member).collect(),
            leaves: team.leaves.into_iter().map(to_leave).collect(),
            approver: team.approver,
            see_reasons: team.see_reasons,
            ..Default::default()
        })
    }

    async fn days(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceDaysRequest>,
    ) -> ServiceResult<pb::LeaveServiceDaysResponse> {
        let (from, to) = (parse_date(r.from)?, parse_date(r.to)?);
        let days = leave_account::person_days(&self.0, actor(&ctx)?, r.user_id, from, to).await?;
        Response::ok(pb::LeaveServiceDaysResponse {
            days: days.into_iter().map(to_costed_day).collect(),
            ..Default::default()
        })
    }

    async fn balance(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceBalanceRequest>,
    ) -> ServiceResult<pb::LeaveServiceBalanceResponse> {
        let balance = leave_account::year_balance(&self.0, actor(&ctx)?, r.user_id, year(r.year)?).await?;
        Response::ok(pb::LeaveServiceBalanceResponse {
            balance: to_balance(balance).into(),
            ..Default::default()
        })
    }

    async fn set_year(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceSetYearRequest>,
    ) -> ServiceResult<pb::LeaveServiceSetYearResponse> {
        let until = match r.carryover_until {
            None => None,
            Some("") => Some(None),
            Some(day) => Some(Some(parse_date(day)?)),
        };
        let change = YearChange {
            override_days: change(r.override_days, r.clear_override_days)?,
            override_note: note(r.override_note)?,
            carry_in: change(r.carry_in, r.clear_carry_in)?,
            carryover_until: until,
        };
        leave_account::set_year(&self.0, actor(&ctx)?, r.user_id, year(r.year)?, change).await?;
        Response::ok(pb::LeaveServiceSetYearResponse::default())
    }

    async fn add_adjustment(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceAddAdjustmentRequest>,
    ) -> ServiceResult<pb::LeaveServiceAddAdjustmentResponse> {
        let new = NewAdjustment {
            year: year(r.year)?,
            kind: adjustment_kind(r.kind)?,
            days: amount(r.days, -366.0)?,
            date: r.date.map(parse_date).transpose()?,
            note: note(r.note)?.unwrap_or_default(),
        };
        let id = leave_account::add_adjustment(&self.0, actor(&ctx)?, r.user_id, new).await?;
        Response::ok(pb::LeaveServiceAddAdjustmentResponse { id, ..Default::default() })
    }

    async fn delete_adjustment(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceDeleteAdjustmentRequest>,
    ) -> ServiceResult<pb::LeaveServiceDeleteAdjustmentResponse> {
        leave_account::delete_adjustment(&self.0, actor(&ctx)?, r.id).await?;
        Response::ok(pb::LeaveServiceDeleteAdjustmentResponse::default())
    }

    async fn previous_employer(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServicePreviousEmployerRequest>,
    ) -> ServiceResult<pb::LeaveServicePreviousEmployerResponse> {
        let valid_from = parse_date(r.valid_from)?;
        let proposal =
            leave_account::propose_previous_employer(&self.0, actor(&ctx)?, r.user_id, valid_from).await?;
        let employments = proposal.employments.into_iter().map(|e| pb::PreviousEmployment {
            employer: e.employer,
            start: e.start.to_string(),
            end: key(e.end),
            granted: e.granted,
            paid_out: e.paid_out,
            ..Default::default()
        });
        Response::ok(pb::LeaveServicePreviousEmployerResponse {
            year: proposal.year,
            proposed: proposal.proposed,
            recorded: proposal.recorded,
            employments: employments.collect(),
            ..Default::default()
        })
    }

    async fn set_previous_employer(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceSetPreviousEmployerRequest>,
    ) -> ServiceResult<pb::LeaveServiceSetPreviousEmployerResponse> {
        let (valid_from, days) = (parse_date(r.valid_from)?, amount(r.days, 0.0)?);
        leave_account::set_previous_employer(&self.0, actor(&ctx)?, r.user_id, valid_from, days).await?;
        Response::ok(pb::LeaveServiceSetPreviousEmployerResponse::default())
    }

    async fn certificate(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveServiceCertificateRequest>,
    ) -> ServiceResult<pb::LeaveServiceCertificateResponse> {
        let start = r.start.map(parse_date).transpose()?;
        let c =
            leave_account::leave_certificate(&self.0, actor(&ctx)?, r.user_id, year(r.year)?, start).await?;
        let employments = c.employments.into_iter().map(|e| pb::EmploymentPeriod {
            start: e.start.to_string(),
            end: key(e.end),
            employer: e.employer,
            ..Default::default()
        });
        Response::ok(pb::LeaveServiceCertificateResponse {
            year: c.year,
            person: c.person,
            organization: c.organization,
            employment: c.employment.map(to_employment_year).into(),
            employments: employments.collect(),
            ..Default::default()
        })
    }
}

// ── HolidaysService ──────────────────────────────────────────────────────────

#[derive(Clone)]
struct Holidays(App);

fn to_region(r: holiday_regions::HolidayRegion) -> pb::HolidayRegion {
    pb::HolidayRegion {
        id: r.id,
        country_code: r.country_code,
        country_name: r.country_name,
        subdivision_code: r.subdivision_code,
        subdivision_name: r.subdivision_name,
        last_synced_at: at(r.last_synced_at),
        created_at: timestamp(r.created_at).into(),
        ..Default::default()
    }
}

fn to_config(c: SyncConfig) -> pb::HolidaySyncConfig {
    let status = match c.last_run_status.as_deref() {
        None => pb::SyncStatus::SYNC_STATUS_UNSPECIFIED,
        Some("success") => pb::SyncStatus::SYNC_STATUS_SUCCESS,
        Some(_) => pb::SyncStatus::SYNC_STATUS_ERROR,
    };
    pb::HolidaySyncConfig {
        cron_schedule: c.cron_schedule,
        is_active: c.is_active,
        years_ahead: c.years_ahead,
        last_run_at: at(c.last_run_at),
        last_run_status: status.into(),
        last_run_message: c.last_run_message,
        updated_at: timestamp(c.updated_at).into(),
        ..Default::default()
    }
}

impl pb::HolidaysService for Holidays {
    async fn overview(
        &self,
        _: RequestContext,
        _: ServiceRequest<'_, pb::HolidaysServiceOverviewRequest>,
    ) -> ServiceResult<pb::HolidaysServiceOverviewResponse> {
        let (regions, config) =
            futures::try_join!(holidays::list_regions(&self.0), holidays::get_or_create_config(&self.0))?;
        Response::ok(pb::HolidaysServiceOverviewResponse {
            regions: regions.into_iter().map(to_region).collect(),
            sync_config: to_config(config).into(),
            ..Default::default()
        })
    }

    async fn preview(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::HolidaysServicePreviewRequest>,
    ) -> ServiceResult<pb::HolidaysServicePreviewResponse> {
        let year = r.year.unwrap_or_else(|| year_of(self.0.zone.today()));
        let (region, holidays) = holidays::preview(&self.0, r.region_id, year).await?;
        let holidays = holidays.into_iter().map(|h| pb::ImportedHoliday {
            id: h.id,
            region_id: h.region_id,
            date: h.date,
            name: h.name,
            r#type: h.r#type,
            ..Default::default()
        });
        Response::ok(pb::HolidaysServicePreviewResponse {
            region: to_region(region).into(),
            holidays: holidays.collect(),
            year,
            ..Default::default()
        })
    }

    async fn update_config(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::HolidaysServiceUpdateConfigRequest>,
    ) -> ServiceResult<pb::HolidaysServiceUpdateConfigResponse> {
        let change = ConfigChange {
            cron_schedule: r.cron_schedule,
            is_active: r.is_active,
            years_ahead: r.years_ahead,
        };
        holidays::update_config(&self.0, change).await?;
        Response::ok(pb::HolidaysServiceUpdateConfigResponse::default())
    }

    async fn sync(
        &self,
        _: RequestContext,
        _: ServiceRequest<'_, pb::HolidaysServiceSyncRequest>,
    ) -> ServiceResult<pb::HolidaysServiceSyncResponse> {
        let result = holidays::run_sync(&self.0).await;
        Response::ok(pb::HolidaysServiceSyncResponse {
            success: result.success,
            message: result.message,
            ..Default::default()
        })
    }

    async fn refresh_regions(
        &self,
        _: RequestContext,
        _: ServiceRequest<'_, pb::HolidaysServiceRefreshRegionsRequest>,
    ) -> ServiceResult<pb::HolidaysServiceRefreshRegionsResponse> {
        let (success, message) = match holidays::refresh_regions(&self.0).await {
            Ok((added, updated)) => (
                true,
                text!(
                    "{added} Regionen hinzugefügt, {updated} aktualisiert.",
                    "{added} regions added, {updated} updated."
                ),
            ),
            Err(e) => (false, text!("Fehler: {e}", "Error: {e}")),
        };
        Response::ok(pb::HolidaysServiceRefreshRegionsResponse {
            success,
            message: say(&message),
            ..Default::default()
        })
    }

    async fn regions(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::HolidaysServiceRegionsRequest>,
    ) -> ServiceResult<pb::HolidaysServiceRegionsResponse> {
        let found = load_holiday_regions(&self.0, actor(&ctx)?.org()?).await?;
        let subscribed_region_ids = found.subscribed_region_ids().map(str::to_owned).collect();
        let imported = found.imported_holidays.into_iter().map(|h| pb::ImportedHoliday {
            id: h.id,
            region_id: h.region_id,
            date: h.date,
            name: h.name,
            r#type: h.r#type,
            is_overridden: h.is_overridden,
            ..Default::default()
        });
        Response::ok(pb::HolidaysServiceRegionsResponse {
            all_regions: found.all_regions.into_iter().map(to_region).collect(),
            subscribed_region_ids,
            imported_holidays: imported.collect(),
            ..Default::default()
        })
    }

    async fn set_subscription(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::HolidaysServiceSetSubscriptionRequest>,
    ) -> ServiceResult<pb::HolidaysServiceSetSubscriptionResponse> {
        let org_id = actor(&ctx)?.org_id.as_deref();
        let org_id = org_id.ok_or_else(|| {
            Error::invalid(Text::new("Keine Organisation zugeordnet", "No organisation assigned"))
        })?;
        holidays::set_subscription(&self.0, org_id, r.region_id, r.subscribed).await?;
        Response::ok(pb::HolidaysServiceSetSubscriptionResponse::default())
    }
}
