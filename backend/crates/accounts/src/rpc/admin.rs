use acta_platform::Error;
use acta_platform::platform_settings::{PlatformSettings, Registration, get_platform_settings};
use acta_platform::rpc::{actor, timestamp};
use acta_rules::permissions::Role;
use connectrpc::{RequestContext, Response, ServiceRequest, ServiceResult};

use super::{Accounts, from_role, to_org_kind, to_role};
use crate::admin::{self, AdminOrg, AdminUser};
use crate::fields::{INVALID_VALUES, at};
use crate::pb;
use crate::people::AccountForm;
use crate::providers::org_provider;

impl From<AdminOrg> for pb::AdminOrg {
    fn from(o: AdminOrg) -> Self {
        pb::AdminOrg {
            id: o.id,
            name: o.name,
            slug: o.slug,
            kind: to_org_kind(&o.kind),
            member_count: o.member_count,
            uploads_enabled: o.uploads_enabled,
            seats: o.seats,
            created_at: timestamp(o.created_at).into(),
            ..Default::default()
        }
    }
}

impl From<AdminUser> for pb::AdminUser {
    fn from(u: AdminUser) -> Self {
        let memberships = u.memberships.0.into_iter().map(|m| pb::admin_user::Place {
            org_id: m.org_id,
            role: to_role(Role::parse(&m.role)),
            ..Default::default()
        });
        pb::AdminUser {
            memberships: memberships.collect(),
            id: u.id,
            email: u.email,
            username: u.username,
            first_name: u.first_name,
            last_name: u.last_name,
            is_superadmin: u.is_superadmin,
            org_id: u.org_id,
            initials: u.initials,
            color: u.color,
            job_title: u.job_title,
            recording: u.recording,
            disabled_at: u.disabled_at.map(timestamp).into(),
            created_at: timestamp(u.created_at).into(),
            ..Default::default()
        }
    }
}

impl From<PlatformSettings> for pb::PlatformSettings {
    fn from(s: PlatformSettings) -> Self {
        let registration = match s.registration {
            Registration::Open => pb::Registration::REGISTRATION_OPEN,
            Registration::Invite => pb::Registration::REGISTRATION_INVITE,
        };
        pb::PlatformSettings {
            registration: registration.into(),
            uploads_enabled: s.uploads_enabled,
            upload_max_mb: s.upload_max_mb,
            org_quota_mb: s.org_quota_mb,
            org_seats: s.org_seats,
            mcp_enabled: s.mcp_enabled,
            agent_reports_enabled: s.agent_reports_enabled,
            person_reports_enabled: s.person_reports_enabled,
            ..Default::default()
        }
    }
}

impl pb::AdminService for Accounts {
    async fn get_overview(
        &self,
        _: RequestContext,
        _: ServiceRequest<'_, pb::GetOverviewRequest>,
    ) -> ServiceResult<pb::GetOverviewResponse> {
        let (orgs, totals) = tokio::try_join!(admin::list_orgs(&self.app), admin::totals(&self.app))?;
        Response::ok(pb::GetOverviewResponse {
            orgs: orgs.into_iter().map(Into::into).collect(),
            total_users: totals.users,
            total_entries: totals.entries,
            open_reports: totals.open_reports,
            ..Default::default()
        })
    }

    async fn list_users(
        &self,
        _: RequestContext,
        _: ServiceRequest<'_, pb::ListUsersRequest>,
    ) -> ServiceResult<pb::ListUsersResponse> {
        let users = admin::list_users(&self.app).await?.into_iter().map(Into::into).collect();
        Response::ok(pb::ListUsersResponse { users, ..Default::default() })
    }

    async fn create_user(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::CreateUserRequest>,
    ) -> ServiceResult<pb::CreateUserResponse> {
        let form = AccountForm {
            email: r.email,
            username: r.username,
            first_name: r.first_name,
            last_name: r.last_name,
            job_title: r.job_title,
            password: r.password,
        };
        let id = admin::create_user(&self.app, &form, from_role(r.role), r.is_superadmin, r.org_id).await?;
        Response::ok(pb::CreateUserResponse { id, ..Default::default() })
    }

    async fn set_superadmin(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::SetSuperadminRequest>,
    ) -> ServiceResult<pb::SetSuperadminResponse> {
        admin::set_superadmin(&self.app, r.id, r.value).await?;
        Response::ok(pb::SetSuperadminResponse::default())
    }

    async fn lock_user(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LockUserRequest>,
    ) -> ServiceResult<pb::LockUserResponse> {
        admin::lock_user(&self.app, actor(&ctx)?, r.id).await?;
        Response::ok(pb::LockUserResponse::default())
    }

    async fn unlock_user(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::UnlockUserRequest>,
    ) -> ServiceResult<pb::UnlockUserResponse> {
        admin::unlock_user(&self.app, r.id).await?;
        Response::ok(pb::UnlockUserResponse::default())
    }

    async fn delete_user(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeleteUserRequest>,
    ) -> ServiceResult<pb::DeleteUserResponse> {
        admin::remove_user(&self.app, actor(&ctx)?, r.id).await?;
        Response::ok(pb::DeleteUserResponse::default())
    }

    async fn list_orgs(
        &self,
        _: RequestContext,
        _: ServiceRequest<'_, pb::ListOrgsRequest>,
    ) -> ServiceResult<pb::ListOrgsResponse> {
        let orgs = admin::list_orgs(&self.app).await?.into_iter().map(Into::into).collect();
        Response::ok(pb::ListOrgsResponse { orgs, ..Default::default() })
    }

    async fn get_org(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::GetOrgRequest>,
    ) -> ServiceResult<pb::GetOrgResponse> {
        let page = admin::org_page(&self.app, r.id).await?;
        Response::ok(pb::GetOrgResponse {
            org: pb::AdminOrg::from(page.org).into(),
            members: page.members.into_iter().map(Into::into).collect(),
            uploads: pb::UploadPolicy::from(page.uploads).into(),
            seats: pb::Seats::from(page.seats).into(),
            provider_required: org_provider(&self.app, r.id).await?.is_some_and(|p| p.required),
            ..Default::default()
        })
    }

    async fn create_org(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::CreateOrgRequest>,
    ) -> ServiceResult<pb::CreateOrgResponse> {
        let id = admin::create_org(&self.app, actor(&ctx)?, r.name, r.slug, self.seed).await?;
        Response::ok(pb::CreateOrgResponse { id, ..Default::default() })
    }

    async fn update_org(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::UpdateOrgRequest>,
    ) -> ServiceResult<pb::UpdateOrgResponse> {
        admin::update_org(&self.app, r.id, r.name, r.slug).await?;
        Response::ok(pb::UpdateOrgResponse::default())
    }

    async fn delete_org(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::DeleteOrgRequest>,
    ) -> ServiceResult<pb::DeleteOrgResponse> {
        admin::remove_org(&self.app, r.id).await?;
        Response::ok(pb::DeleteOrgResponse::default())
    }

    async fn add_org_member(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::AddOrgMemberRequest>,
    ) -> ServiceResult<pb::AddOrgMemberResponse> {
        let form = AccountForm {
            email: r.email,
            username: r.username,
            first_name: r.first_name,
            last_name: r.last_name,
            job_title: r.job_title,
            password: r.password,
        };
        let existing = admin::add_org_member(&self.app, r.org_id, &form, from_role(r.role)).await?;
        Response::ok(pb::AddOrgMemberResponse { existing, ..Default::default() })
    }

    async fn set_org_member_role(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::SetOrgMemberRoleRequest>,
    ) -> ServiceResult<pb::SetOrgMemberRoleResponse> {
        admin::set_org_member_role(&self.app, r.org_id, r.user_id, from_role(r.role)).await?;
        Response::ok(pb::SetOrgMemberRoleResponse::default())
    }

    async fn remove_org_member(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::RemoveOrgMemberRequest>,
    ) -> ServiceResult<pb::RemoveOrgMemberResponse> {
        admin::remove_org_member(&self.app, r.org_id, r.user_id).await?;
        Response::ok(pb::RemoveOrgMemberResponse::default())
    }

    async fn set_org_uploads(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::SetOrgUploadsRequest>,
    ) -> ServiceResult<pb::SetOrgUploadsResponse> {
        admin::set_org_uploads(&self.app, r.org_id, r.uploads_enabled).await?;
        Response::ok(pb::SetOrgUploadsResponse::default())
    }

    async fn set_org_seats(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::SetOrgSeatsRequest>,
    ) -> ServiceResult<pb::SetOrgSeatsResponse> {
        admin::set_org_seats(&self.app, r.org_id, r.seats).await?;
        Response::ok(pb::SetOrgSeatsResponse::default())
    }

    async fn get_settings(
        &self,
        _: RequestContext,
        _: ServiceRequest<'_, pb::GetSettingsRequest>,
    ) -> ServiceResult<pb::GetSettingsResponse> {
        let page = admin::settings_page(&self.app).await?;
        let overrides = page.overrides.into_iter().map(|o| pb::get_settings_response::Override {
            id: o.id,
            name: o.name,
            uploads: o.uploads,
            ..Default::default()
        });
        Response::ok(pb::GetSettingsResponse {
            settings: pb::PlatformSettings::from(page.settings).into(),
            storage_bytes: page.storage_bytes as f64,
            overrides: overrides.collect(),
            ..Default::default()
        })
    }

    async fn update_settings(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::UpdateSettingsRequest>,
    ) -> ServiceResult<pb::UpdateSettingsResponse> {
        let s = &r.settings;
        let registration = match s.registration.as_known() {
            Some(pb::Registration::REGISTRATION_OPEN) => Registration::Open,
            Some(pb::Registration::REGISTRATION_INVITE) => Registration::Invite,
            _ => return Err(at("registration", Error::invalid(INVALID_VALUES)).into()),
        };
        let settings = PlatformSettings {
            registration,
            uploads_enabled: s.uploads_enabled,
            upload_max_mb: s.upload_max_mb,
            org_quota_mb: s.org_quota_mb,
            org_seats: s.org_seats,
            mcp_enabled: s.mcp_enabled,
            agent_reports_enabled: s.agent_reports_enabled,
            person_reports_enabled: s.person_reports_enabled,
        };
        admin::update_settings(&self.app, &settings).await?;
        let stored = get_platform_settings(&self.app).await?;
        Response::ok(pb::UpdateSettingsResponse {
            settings: pb::PlatformSettings::from(stored).into(),
            ..Default::default()
        })
    }
}
