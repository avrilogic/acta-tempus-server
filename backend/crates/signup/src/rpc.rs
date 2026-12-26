//! The services of this area. They translate between protobuf and the use cases
//! and decide nothing.

use std::sync::Arc;

use acta_platform::access::{Access, Need};
use acta_platform::rpc::actor;
use acta_platform::{App, cookies};
use connectrpc::{RequestContext, Response, Router, ServiceRequest, ServiceResult};

use crate::pb::{self, SetupServiceExt, SignUpServiceExt};
use crate::{setup, signup};

/// What each call needs; the server refuses what is not here.
pub const ACCESS: &Access = &[
    ("acta.signup.v1.SignUpService/Status", Need::Public),
    ("acta.signup.v1.SignUpService/SignUp", Need::Public),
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
        _: RequestContext,
        _: ServiceRequest<'_, pb::StatusRequest>,
    ) -> ServiceResult<pb::StatusResponse> {
        let by_invitation_only = signup::by_invitation_only(&self.0).await?;
        Response::ok(pb::StatusResponse { by_invitation_only, ..Default::default() })
    }

    async fn sign_up(
        &self,
        _: RequestContext,
        r: ServiceRequest<'_, pb::SignUpRequest>,
    ) -> ServiceResult<pb::SignUpResponse> {
        let input = signup::SignUp {
            first_name: r.first_name,
            last_name: r.last_name,
            email: r.email,
            password: r.password,
            invite_token: r.invite_token,
        };
        let session = signup::sign_up(&self.0, &input).await?;
        let cookie = session.and_then(|s| cookies::keep_session(&self.0.config, &s.token, s.expires_at));
        let response = Response::new(pb::SignUpResponse::default());
        Ok(match cookie {
            Some(cookie) => response.with_header(http::header::SET_COOKIE, cookie),
            None => response,
        })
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
