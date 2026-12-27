use acta_platform::config::Config;
use acta_platform::language::spoken;
use acta_platform::rpc::{actor, session};
use acta_platform::session::{SESSION_COOKIE, reload_actor, validate_session};
use acta_platform::{Error, client, cookies, host};
use acta_rules::i18n::{LOCALE_COOKIE, Text};
use connectrpc::{ConnectError, RequestContext, Response, ServiceRequest, ServiceResult};
use http::header::SET_COOKIE;

use super::{Accounts, from_locale};
use crate::me::{Me, load_me};
use crate::pb;
use crate::{auth, delete_account, forgotten, org, profile};

const YEAR_SEC: i64 = 365 * 24 * 3600;

impl pb::Me {
    fn new(me: Me, ctx: &RequestContext, config: &Config) -> Self {
        pb::Me {
            org_hosts: host::is_app_host(ctx.headers(), &config.site_hosts),
            current_user: pb::CurrentUser::from(&me.user).into(),
            organization: me.organization.map(pb::Organization::from).into(),
            uploads: me.uploads.map(pb::UploadPolicy::from).into(),
            memberships: me.memberships.into_iter().map(Into::into).collect(),
            unread_notifications: me.unread_notifications,
            needs_onboarding: me.needs_onboarding,
            open_agent_reports: me.open_agent_reports,
            person_reports_enabled: me.person_reports_enabled,
            has_password: me.has_password,
            only_this_org: me.user.only_org.is_some(),
            closed_org: me
                .closed_org
                .map(|(name, slug)| pb::ClosedOrg { name, slug, ..Default::default() })
                .into(),
            ..Default::default()
        }
    }
}

/// The pages before the sign-in go on in the language of the account: the web app
/// remembers it by itself, the server by this cookie.
fn remember_language<T>(
    response: Response<T>,
    config: &Config,
    ctx: &RequestContext,
    own: Option<&str>,
) -> Response<T> {
    let new = own.filter(|own| cookies::get(ctx.headers(), LOCALE_COOKIE) != Some(own));
    match new.and_then(|own| cookies::set(config, LOCALE_COOKIE, own, YEAR_SEC)) {
        Some(cookie) => response.with_header(SET_COOKIE, cookie),
        None => response,
    }
}

impl pb::SessionService for Accounts {
    async fn sign_in(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SignInRequest>,
    ) -> ServiceResult<pb::SignInResponse> {
        let (_, session) = auth::sign_in(&self.app, r.email, r.password).await?;
        // Locked or deleted since the line above.
        let user = validate_session(&self.app.db, &session.token).await?;
        let (user, _) = user.ok_or_else(|| Error::unauthenticated(Text::NONE))?;
        let me = load_me(&self.app, &user).await?;
        let cookie = cookies::keep_session(&self.app.config, &session.token, session.expires_at)
            .ok_or_else(|| ConnectError::internal("internal error"))?;
        let me = pb::Me::new(me, &ctx, &self.app.config);
        let body = pb::SignInResponse { me: me.into(), ..Default::default() };
        let response = Response::new(body).with_header(SET_COOKIE, cookie);
        Ok(remember_language(response, &self.app.config, &ctx, user.locale.as_deref()))
    }

    async fn sign_out(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::SignOutRequest>,
    ) -> ServiceResult<pb::SignOutResponse> {
        if let Some(token) = cookies::get(ctx.headers(), SESSION_COOKIE) {
            auth::delete_session(&self.app, token).await?;
        }
        Ok(signed_out(Response::new(pb::SignOutResponse::default()), &self.app.config))
    }

    async fn me(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::MeRequest>,
    ) -> ServiceResult<pb::MeResponse> {
        let user = actor(&ctx)?;
        let me = load_me(&self.app, user).await?;
        let me = pb::Me::new(me, &ctx, &self.app.config);
        let response = Response::new(pb::MeResponse { me: me.into(), ..Default::default() });
        Ok(remember_language(response, &self.app.config, &ctx, user.locale.as_deref()))
    }

    async fn request_password_code(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::RequestPasswordCodeRequest>,
    ) -> ServiceResult<pb::RequestPasswordCodeResponse> {
        let client = client::known(&self.app.config, &ctx);
        forgotten::request(&self.app, r.email, client.as_deref(), spoken()).await?;
        Response::ok(pb::RequestPasswordCodeResponse::default())
    }

    async fn set_password_by_code(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::SetPasswordByCodeRequest>,
    ) -> ServiceResult<pb::SetPasswordByCodeResponse> {
        forgotten::reset(&self.app, r.email, r.code, r.password).await?;
        Response::ok(pb::SetPasswordByCodeResponse::default())
    }

    async fn get_door(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::GetDoorRequest>,
    ) -> ServiceResult<pb::GetDoorResponse> {
        let door = org::door(&self.app, r.slug).await?.map(|d| pb::Door {
            name: d.name,
            color: d.primary_color,
            has_logo: d.has_logo,
            provider: d.provider.unwrap_or_default(),
            provider_required: d.provider_required,
            ..Default::default()
        });
        Response::ok(pb::GetDoorResponse { door: door.into(), ..Default::default() })
    }
}

impl pb::ProfileService for Accounts {
    async fn update_profile(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::UpdateProfileRequest>,
    ) -> ServiceResult<pb::UpdateProfileResponse> {
        let user = actor(&ctx)?;
        let input = profile::Profile {
            first_name: r.first_name,
            last_name: r.last_name,
            job_title: r.job_title,
            initials: r.initials,
            color: r.color,
            locale: from_locale(r.locale),
        };
        profile::update_profile(&self.app, user, &input).await?;
        let user = reload_actor(&self.app.db, user).await?;
        let user = user.ok_or_else(|| Error::unauthenticated(Text::NONE))?;
        let body = pb::UpdateProfileResponse {
            current_user: pb::CurrentUser::from(&user).into(),
            ..Default::default()
        };
        Ok(remember_language(Response::new(body), &self.app.config, &ctx, user.locale.as_deref()))
    }

    async fn change_password(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ChangePasswordRequest>,
    ) -> ServiceResult<pb::ChangePasswordResponse> {
        let (user, session) = (actor(&ctx)?, session(&ctx)?);
        profile::change_password(
            &self.app,
            user,
            session,
            r.current_password,
            r.new_password,
            r.confirm_password,
        )
        .await?;
        Response::ok(pb::ChangePasswordResponse::default())
    }

    async fn preview_deletion(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::PreviewDeletionRequest>,
    ) -> ServiceResult<pb::PreviewDeletionResponse> {
        let farewell = delete_account::preview(&self.app, actor(&ctx)?).await?;
        let places = |list: Vec<delete_account::Place>| {
            let place = |p: delete_account::Place| pb::DeletionOrg {
                id: p.id,
                name: p.name,
                personal: p.personal,
                ..Default::default()
            };
            list.into_iter().map(place).collect()
        };
        Response::ok(pb::PreviewDeletionResponse {
            deleted: places(farewell.deleted),
            kept: places(farewell.kept),
            blocked: places(farewell.blocked),
            last_superadmin: farewell.last_superadmin,
            running: farewell.running,
            ..Default::default()
        })
    }

    async fn delete_account(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeleteAccountRequest>,
    ) -> ServiceResult<pb::DeleteAccountResponse> {
        let (user, session) = (actor(&ctx)?, session(&ctx)?);
        let seen: Vec<&str> = r.deleted_org_ids.iter().copied().collect();
        delete_account::delete_account(&self.app, user, session, r.password, &seen).await?;
        Ok(signed_out(Response::new(pb::DeleteAccountResponse::default()), &self.app.config))
    }
}

/// Takes the cookie of the session away.
fn signed_out<T>(response: Response<T>, config: &Config) -> Response<T> {
    match cookies::end_session(config) {
        Some(cookie) => response.with_header(SET_COOKIE, cookie),
        None => response,
    }
}
