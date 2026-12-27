use acta_platform::config::Config;
use acta_platform::rpc::{actor, session, spoken};
use acta_platform::session::{SESSION_COOKIE, reload_actor, validate_session};
use acta_platform::{Error, client, cookies, host};
use acta_rules::i18n::{LOCALE_COOKIE, LocaleSources, resolve_locale};
use connectrpc::{ConnectError, RequestContext, Response, ServiceRequest, ServiceResult};
use http::header::{ACCEPT_LANGUAGE, SET_COOKIE};

use super::{Accounts, from_locale};
use crate::me::{Me, load_me};
use crate::pb;
use crate::{auth, forgotten, org, profile};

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

impl pb::SessionService for Accounts {
    async fn sign_in(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SignInRequest>,
    ) -> ServiceResult<pb::SignInResponse> {
        let (_, session) = auth::sign_in(&self.app, r.email, r.password).await?;
        // Locked or deleted since the line above.
        let user = validate_session(&self.app.db, &session.token).await?;
        let (user, _) = user.ok_or_else(|| Error::unauthenticated(""))?;
        let me = load_me(&self.app, &user).await?;
        let cookie = cookies::keep_session(&self.app.config, &session.token, session.expires_at)
            .ok_or_else(|| ConnectError::internal("internal error"))?;
        let me = pb::Me::new(me, &ctx, &self.app.config);
        let body = pb::SignInResponse { me: me.into(), ..Default::default() };
        Ok(Response::new(body).with_header(SET_COOKIE, cookie))
    }

    async fn sign_out(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::SignOutRequest>,
    ) -> ServiceResult<pb::SignOutResponse> {
        if let Some(token) = cookies::get(ctx.headers(), SESSION_COOKIE) {
            auth::delete_session(&self.app, token).await?;
        }
        let response = Response::new(pb::SignOutResponse::default());
        Ok(match cookies::end_session(&self.app.config) {
            Some(cookie) => response.with_header(SET_COOKIE, cookie),
            None => response,
        })
    }

    async fn me(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::MeRequest>,
    ) -> ServiceResult<pb::MeResponse> {
        let me = load_me(&self.app, actor(&ctx)?).await?;
        let me = pb::Me::new(me, &ctx, &self.app.config);
        Response::ok(pb::MeResponse { me: me.into(), ..Default::default() })
    }

    async fn request_password_code(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::RequestPasswordCodeRequest>,
    ) -> ServiceResult<pb::RequestPasswordCodeResponse> {
        let (client, locale) = (client::known(&self.app.config, &ctx), spoken(&ctx));
        forgotten::request(&self.app, r.email, client.as_deref(), locale).await?;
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
        let speak = resolve_locale(LocaleSources {
            user: user.locale.as_deref(),
            cookie: cookies::get(ctx.headers(), LOCALE_COOKIE),
            accept_language: ctx.header(ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()),
            org_default: None,
        });
        let input = profile::Profile {
            first_name: r.first_name,
            last_name: r.last_name,
            job_title: r.job_title,
            initials: r.initials,
            color: r.color,
            locale: from_locale(r.locale),
        };
        profile::update_profile(&self.app, user, &input, speak).await?;
        let user = reload_actor(&self.app.db, user).await?;
        let user = user.ok_or_else(|| Error::unauthenticated(""))?;
        let body = pb::UpdateProfileResponse {
            current_user: pb::CurrentUser::from(&user).into(),
            ..Default::default()
        };
        // The pages before the sign-in speak this language too.
        let Some(locale) = input.locale else { return Response::ok(body) };
        let secure = if self.app.config.cookie_secure { "; Secure" } else { "" };
        let cookie = format!(
            "{LOCALE_COOKIE}={}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Lax{secure}",
            locale.as_str()
        );
        Ok(Response::new(body).with_header(SET_COOKIE, cookie))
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
}
