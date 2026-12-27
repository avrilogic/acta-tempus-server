//! The services of this area. They translate between protobuf and the use cases
//! and decide nothing.

use std::sync::Arc;

use acta_accounts::arrivals::{self, ARRIVAL_COOKIE};
use acta_accounts::providers::of_installation;
use acta_platform::access::{Access, Need};
use acta_platform::language::{say, spoken};
use acta_platform::platform_settings::{Registration, get_platform_settings};
use acta_platform::rpc::actor;
use acta_platform::{App, client, cookies, host};
use connectrpc::{RequestContext, Response, Router, ServiceRequest, ServiceResult};

use crate::pb::{self, SetupServiceExt, SignUpServiceExt};
use crate::signup::SignedUp;
use crate::{setup, signup};

/// What each call needs; the server refuses what is not here.
pub const ACCESS: &Access = &[
    ("acta.signup.v1.SignUpService/Status", Need::Public),
    ("acta.signup.v1.SignUpService/SignUp", Need::Public),
    // Tells what the address of an organisation tells anyway.
    ("acta.signup.v1.SignUpService/CheckAddress", Need::Public),
    ("acta.signup.v1.SignUpService/CreateOrganization", Need::Account),
    ("acta.signup.v1.SetupService/SaveWorktime", Need::SignedIn),
    ("acta.signup.v1.SetupService/Finish", Need::SignedIn),
];

/// Adds the services of this area.
pub fn register(app: &App, router: Router) -> Router {
    let service = Arc::new(SignUps(app.clone()));
    let router = SignUpServiceExt::register(service.clone(), router);
    SetupServiceExt::register(service, router)
}

#[derive(Clone)]
struct SignUps(App);

impl pb::SignUpService for SignUps {
    async fn status(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::StatusRequest>,
    ) -> ServiceResult<pb::StatusResponse> {
        let settings = get_platform_settings(&self.0).await?;
        Response::ok(pb::StatusResponse {
            by_invitation_only: settings.registration == Registration::Invite,
            sends_mail: self.0.mail.is_set_up(),
            org_hosts: host::is_app_host(ctx.headers(), &self.0.config.site_hosts),
            org_seats: settings.org_seats,
            provider: of_installation(&self.0)?.map(|p| p.label).unwrap_or_default(),
            imprint_url: self.0.config.imprint_url.clone().unwrap_or_default(),
            privacy_url: self.0.config.privacy_url.clone().unwrap_or_default(),
            ..Default::default()
        })
    }

    async fn sign_up(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SignUpRequest>,
    ) -> ServiceResult<pb::SignUpResponse> {
        let input = signup::SignUp {
            first_name: r.first_name,
            last_name: r.last_name,
            email: r.email,
            password: r.password,
            invite_token: r.invite_token,
            org_name: r.org_name,
            org_slug: r.org_slug,
            code: r.code,
            arrival: match cookies::get(ctx.headers(), ARRIVAL_COOKIE) {
                Some(token) if r.arrived => Some(token),
                None if r.arrived => return Err(arrivals::gone().into()),
                _ => None,
            },
        };
        let client = client::known(&self.0.config, &ctx);
        let from = signup::From { client: client.as_deref(), locale: Some(spoken()) };
        let session = match signup::sign_up(&self.0, &input, from).await? {
            SignedUp::Done(session) => session,
            SignedUp::CodeSent => {
                return Response::ok(pb::SignUpResponse { code_sent: true, ..Default::default() });
            }
        };
        let cookie = session.and_then(|s| cookies::keep_session(&self.0.config, &s.token, s.expires_at));
        let mut response = Response::new(pb::SignUpResponse::default());
        if r.arrived
            && let Some(over) = cookies::set(&self.0.config, ARRIVAL_COOKIE, "", 0)
        {
            response = response.with_header(http::header::SET_COOKIE, over);
        }
        Ok(match cookie {
            Some(cookie) => response.with_header(http::header::SET_COOKIE, cookie),
            None => response,
        })
    }

    async fn check_address(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::CheckAddressRequest>,
    ) -> ServiceResult<pb::CheckAddressResponse> {
        let (slug, problem) = signup::check_address(&self.0, r.name, r.slug).await?;
        let problem = problem.as_ref().map(say).unwrap_or_default();
        Response::ok(pb::CheckAddressResponse { slug, problem, ..Default::default() })
    }

    async fn create_organization(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::CreateOrganizationRequest>,
    ) -> ServiceResult<pb::CreateOrganizationResponse> {
        let org_id = signup::create_organization(&self.0, actor(&ctx)?, r.name, r.slug).await?;
        Response::ok(pb::CreateOrganizationResponse { org_id, ..Default::default() })
    }
}

impl pb::SetupService for SignUps {
    async fn save_worktime(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SaveWorktimeRequest>,
    ) -> ServiceResult<pb::SaveWorktimeResponse> {
        let days: Vec<i32> = r.work_days.iter().copied().collect();
        setup::save_worktime(&self.0, actor(&ctx)?, r.weekly_hours_target, &days).await?;
        Response::ok(pb::SaveWorktimeResponse::default())
    }

    async fn finish(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::FinishRequest>,
    ) -> ServiceResult<pb::FinishResponse> {
        setup::finish(&self.0, actor(&ctx)?).await?;
        Response::ok(pb::FinishResponse::default())
    }
}
