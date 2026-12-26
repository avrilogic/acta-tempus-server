use acta_platform::rpc::{actor, session};
use connectrpc::{RequestContext, Response, ServiceRequest, ServiceResult};

use super::{Accounts, from_role};
use crate::memberships::org_people;
use crate::pb;
use crate::people::{self, AccountForm};
use crate::seats::seats_url;

impl pb::PeopleService for Accounts {
    async fn list_people(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::ListPeopleRequest>,
    ) -> ServiceResult<pb::ListPeopleResponse> {
        let people = match &actor(&ctx)?.org_id {
            Some(org_id) => org_people(&self.app, org_id).await?,
            None => Vec::new(),
        };
        let people = people.into_iter().map(Into::into).collect();
        Response::ok(pb::ListPeopleResponse { people, ..Default::default() })
    }

    async fn list_members(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::ListMembersRequest>,
    ) -> ServiceResult<pb::ListMembersResponse> {
        let org_id = actor(&ctx)?.org()?;
        let page = people::members_page(&self.app, org_id).await?;
        let seats_url = seats_url(&self.app, org_id).await?;
        let members = page.members.into_iter().map(|(person, shared_account)| pb::Member {
            person: pb::Person::from(person).into(),
            shared_account,
            ..Default::default()
        });
        Response::ok(pb::ListMembersResponse {
            members: members.collect(),
            invites: page.invites.into_iter().map(Into::into).collect(),
            links: page.links.into_iter().map(Into::into).collect(),
            seats: pb::Seats::from(page.seats).into(),
            seats_url,
            ..Default::default()
        })
    }

    async fn create_member(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::CreateMemberRequest>,
    ) -> ServiceResult<pb::CreateMemberResponse> {
        let form = AccountForm {
            email: r.email,
            username: r.username,
            first_name: r.first_name,
            last_name: r.last_name,
            job_title: r.job_title,
            password: r.password,
        };
        let id = people::create_member(&self.app, actor(&ctx)?, &form, from_role(r.role)).await?;
        Response::ok(pb::CreateMemberResponse { id, ..Default::default() })
    }

    async fn invite_member(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::InviteMemberRequest>,
    ) -> ServiceResult<pb::InviteMemberResponse> {
        let invite = people::invite_member(&self.app, actor(&ctx)?, r.email, from_role(r.role)).await?;
        Response::ok(pb::InviteMemberResponse {
            invite: pb::Invite::from(invite).into(),
            ..Default::default()
        })
    }

    async fn create_link(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::CreateLinkRequest>,
    ) -> ServiceResult<pb::CreateLinkResponse> {
        let (me, role) = (actor(&ctx)?, from_role(r.role));
        let link = people::create_link(&self.app, me, role, r.label, r.expires_in_days, r.max_uses).await?;
        Response::ok(pb::CreateLinkResponse { link: pb::Invite::from(link).into(), ..Default::default() })
    }

    async fn revoke_invite(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::RevokeInviteRequest>,
    ) -> ServiceResult<pb::RevokeInviteResponse> {
        people::revoke_invite(&self.app, actor(&ctx)?, r.id).await?;
        Response::ok(pb::RevokeInviteResponse::default())
    }

    async fn reset_password(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ResetPasswordRequest>,
    ) -> ServiceResult<pb::ResetPasswordResponse> {
        let (me, session) = (actor(&ctx)?, session(&ctx)?);
        people::reset_password(&self.app, me, &session.id, r.user_id, r.password).await?;
        Response::ok(pb::ResetPasswordResponse::default())
    }

    async fn set_member_role(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SetMemberRoleRequest>,
    ) -> ServiceResult<pb::SetMemberRoleResponse> {
        people::set_role(&self.app, actor(&ctx)?, r.user_id, from_role(r.role)).await?;
        Response::ok(pb::SetMemberRoleResponse::default())
    }

    async fn remove_member(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::RemoveMemberRequest>,
    ) -> ServiceResult<pb::RemoveMemberResponse> {
        people::remove_member(&self.app, actor(&ctx)?, r.user_id).await?;
        Response::ok(pb::RemoveMemberResponse::default())
    }
}
