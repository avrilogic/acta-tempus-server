use acta_platform::events::UserEvent;
use acta_platform::rpc::{actor, timestamp};
use acta_platform::{Actor, Error};
use acta_rules::i18n::Text;
use acta_rules::permissions::Role;
use buffa::EnumValue;
use connectrpc::{RequestContext, Response, ServiceRequest, ServiceResult};

use super::{Accounts, to_role};
use crate::invites::{self, Invite, InviteStatus, JoinState};
use crate::pb;
use crate::{memberships, people};

impl pb::AccountService for Accounts {
    async fn memberships(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::MembershipsRequest>,
    ) -> ServiceResult<pb::MembershipsResponse> {
        let list = memberships::list_memberships(&self.app, actor(&ctx)?).await?;
        let memberships = list.into_iter().map(Into::into).collect();
        Response::ok(pb::MembershipsResponse { memberships, ..Default::default() })
    }

    async fn switch_org(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SwitchOrgRequest>,
    ) -> ServiceResult<pb::SwitchOrgResponse> {
        let me = actor(&ctx)?;
        memberships::switch_active_org(&self.app, &me.id, r.org_id).await?;
        self.app.events.publish(&me.id, UserEvent::Org).await;
        Response::ok(pb::SwitchOrgResponse::default())
    }

    async fn leave_org(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LeaveOrgRequest>,
    ) -> ServiceResult<pb::LeaveOrgResponse> {
        people::leave_org(&self.app, actor(&ctx)?, r.org_id).await?;
        Response::ok(pb::LeaveOrgResponse::default())
    }
}

fn to_status(status: InviteStatus) -> EnumValue<pb::InviteStatus> {
    match status {
        InviteStatus::Pending => pb::InviteStatus::INVITE_STATUS_PENDING,
        InviteStatus::Accepted => pb::InviteStatus::INVITE_STATUS_ACCEPTED,
        InviteStatus::Declined => pb::InviteStatus::INVITE_STATUS_DECLINED,
        InviteStatus::Revoked => pb::InviteStatus::INVITE_STATUS_REVOKED,
        InviteStatus::Expired => pb::InviteStatus::INVITE_STATUS_EXPIRED,
        InviteStatus::UsedUp => pb::InviteStatus::INVITE_STATUS_USED_UP,
    }
    .into()
}

fn to_join_state(state: JoinState) -> EnumValue<pb::JoinState> {
    match state {
        JoinState::NotFound => pb::JoinState::JOIN_STATE_NOT_FOUND,
        JoinState::Member => pb::JoinState::JOIN_STATE_MEMBER,
        JoinState::WrongEmail => pb::JoinState::JOIN_STATE_WRONG_EMAIL,
        JoinState::Full => pb::JoinState::JOIN_STATE_FULL,
        JoinState::Invite(InviteStatus::Pending) => pb::JoinState::JOIN_STATE_OPEN,
        JoinState::Invite(InviteStatus::Accepted) => pb::JoinState::JOIN_STATE_ACCEPTED,
        JoinState::Invite(InviteStatus::Declined) => pb::JoinState::JOIN_STATE_DECLINED,
        JoinState::Invite(InviteStatus::Revoked) => pb::JoinState::JOIN_STATE_REVOKED,
        JoinState::Invite(InviteStatus::Expired) => pb::JoinState::JOIN_STATE_EXPIRED,
        JoinState::Invite(InviteStatus::UsedUp) => pb::JoinState::JOIN_STATE_USED_UP,
    }
    .into()
}

impl From<Invite> for pb::Invite {
    fn from(i: Invite) -> Self {
        pb::Invite {
            role: to_role(Some(i.role())),
            status: to_status(i.status()),
            id: i.id,
            token: i.token,
            email: i.email,
            label: i.label,
            max_uses: i.max_uses,
            use_count: i.use_count,
            created_at: timestamp(i.created_at).into(),
            expires_at: i.expires_at.map(timestamp).into(),
            ..Default::default()
        }
    }
}

impl pb::InvitesService for Accounts {
    async fn get_invite(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::GetInviteRequest>,
    ) -> ServiceResult<pb::GetInviteResponse> {
        let Some(found) = invites::find_invite(&self.app, r.token).await? else {
            let state = pb::JoinState::JOIN_STATE_NOT_FOUND.into();
            return Response::ok(pb::GetInviteResponse { state, ..Default::default() });
        };
        // Public: whoever is signed in is in the extensions, nobody else.
        let user = ctx.extensions().get::<Actor>();
        let state = invites::join_state(&self.app, &found, user).await?;
        Response::ok(pb::GetInviteResponse {
            state: to_join_state(state),
            role: to_role(Some(found.invite.role())),
            org_name: found.org_name,
            org_color: found.org_color,
            inviter: found.inviter,
            invite_id: found.invite.email.is_some().then_some(found.invite.id),
            email: found.invite.email,
            ..Default::default()
        })
    }

    async fn accept(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::AcceptRequest>,
    ) -> ServiceResult<pb::AcceptResponse> {
        let accepted = invites::accept_invite(&self.app, r.token, actor(&ctx)?).await?;
        let accepted = accepted.map_err(|reason| Error::conflict(Text::same(reason.as_str())))?;
        Response::ok(pb::AcceptResponse { org_id: accepted.org_id, ..Default::default() })
    }

    async fn decline(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeclineRequest>,
    ) -> ServiceResult<pb::DeclineResponse> {
        invites::decline_invite(&self.app, r.id, actor(&ctx)?).await?;
        Response::ok(pb::DeclineResponse::default())
    }

    async fn list_pending(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::ListPendingRequest>,
    ) -> ServiceResult<pb::ListPendingResponse> {
        let me = actor(&ctx)?;
        // Only the whole account can accept one.
        let list = match me.only_org {
            None => invites::pending_invites_for(&self.app, &me.email).await?,
            Some(_) => Vec::new(),
        };
        let invites = list.into_iter().map(|i| pb::PendingInvite {
            role: to_role(Role::parse(&i.role)),
            id: i.id,
            token: i.token,
            org_name: i.org_name,
            inviter_first: i.inviter_first,
            inviter_last: i.inviter_last,
            created_at: timestamp(i.created_at).into(),
            ..Default::default()
        });
        Response::ok(pb::ListPendingResponse { invites: invites.collect(), ..Default::default() })
    }
}
