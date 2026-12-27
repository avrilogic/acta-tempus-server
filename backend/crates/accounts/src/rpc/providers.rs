use acta_platform::rpc::{actor, session, timestamp};
use acta_platform::session::Session;
use acta_platform::{Actor, Error, cookies};
use acta_rules::i18n::Text;
use buffa::EnumValue;
use connectrpc::{ConnectError, RequestContext, Response, ServiceRequest, ServiceResult};
use http::HeaderValue;
use http::header::SET_COOKIE;

use super::Accounts;
use crate::arrivals::{self, ARRIVAL_COOKIE, TRIP_COOKIE, TRIP_TIME, Who, Wish};
use crate::pb;
use crate::providers::{self, NewSettings};

fn to_wish(wish: EnumValue<pb::Wish>) -> Wish {
    match wish.as_known() {
        Some(pb::Wish::WISH_SIGN_UP) => Wish::SignUp,
        Some(pb::Wish::WISH_CONNECT) => Wish::Connect,
        Some(pb::Wish::WISH_TRY) => Wish::Try,
        _ => Wish::SignIn,
    }
}

/// Public: whoever is signed in is in the extensions, nobody else.
fn who(ctx: &RequestContext) -> Who<'_> {
    Some((ctx.extensions().get::<Actor>()?, ctx.extensions().get::<Session>()?))
}

fn cookie(value: Option<HeaderValue>) -> Result<HeaderValue, ConnectError> {
    value.ok_or_else(|| ConnectError::internal("internal error"))
}

impl pb::ProvidersService for Accounts {
    async fn begin(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::BeginRequest>,
    ) -> ServiceResult<pb::BeginResponse> {
        let (address, trip) =
            arrivals::begin(&self.app, who(&ctx), r.org_slug, to_wish(r.wish), r.back_to).await?;
        let seconds = TRIP_TIME.as_secs().cast_signed();
        let trip = cookie(cookies::set(&self.app.config, TRIP_COOKIE, &trip, seconds))?;
        let body = pb::BeginResponse { address, ..Default::default() };
        Ok(Response::new(body).with_header(SET_COOKIE, trip))
    }

    async fn get_arrival(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::GetArrivalRequest>,
    ) -> ServiceResult<pb::GetArrivalResponse> {
        let arrival = match cookies::get(ctx.headers(), ARRIVAL_COOKIE) {
            Some(token) => arrivals::waiting(&self.app, token).await?,
            None => None,
        };
        let Some(a) = arrival else { return Response::ok(pb::GetArrivalResponse::default()) };
        let org_name = match &a.org_id {
            Some(org_id) => crate::org::org_name(&self.app, org_id).await?,
            None => String::new(),
        };
        let (first_name, last_name) = a.names();
        let arrival = pb::Arrival {
            org_name,
            first_name: first_name.to_owned(),
            last_name: last_name.to_owned(),
            email_confirmed: a.email.as_deref().is_some_and(|email| a.vouches_for(email)),
            email: a.email.clone().unwrap_or_default(),
            provider: a.label.clone(),
            back_to: a.back_to.clone(),
            ..Default::default()
        };
        Response::ok(pb::GetArrivalResponse { arrival: arrival.into(), ..Default::default() })
    }

    async fn connect(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ConnectRequest>,
    ) -> ServiceResult<pb::ConnectResponse> {
        let token = cookies::get(ctx.headers(), ARRIVAL_COOKIE).ok_or_else(arrivals::gone)?;
        let landing = arrivals::connect(&self.app, who(&ctx), token, r.email, r.password).await?;
        let body = pb::ConnectResponse { to: landing.path, ..Default::default() };
        let over = cookie(cookies::set(&self.app.config, ARRIVAL_COOKIE, "", 0))?;
        let mut response = Response::new(body).with_header(SET_COOKIE, over);
        if let Some(s) = landing.session {
            let kept = cookie(cookies::keep_session(&self.app.config, &s.token, s.expires_at))?;
            response = response.with_header(SET_COOKIE, kept);
        }
        Ok(response)
    }

    async fn list_ways(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::ListWaysRequest>,
    ) -> ServiceResult<pb::ListWaysResponse> {
        let ways = providers::ways(&self.app, &actor(&ctx)?.id).await?;
        let ways = ways.into_iter().map(|w| pb::Way {
            id: w.id,
            provider: w.label.unwrap_or(w.issuer),
            org_name: w.org_name,
            connected_at: timestamp(w.created_at).into(),
            ..Default::default()
        });
        Response::ok(pb::ListWaysResponse {
            ways: ways.collect(),
            provider: providers::of_installation(&self.app)?.map(|p| p.label).unwrap_or_default(),
            ..Default::default()
        })
    }

    async fn disconnect(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DisconnectRequest>,
    ) -> ServiceResult<pb::DisconnectResponse> {
        providers::disconnect(&self.app, actor(&ctx)?, session(&ctx)?, r.id, r.password).await?;
        Response::ok(pb::DisconnectResponse::default())
    }

    async fn get_provider(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::GetProviderRequest>,
    ) -> ServiceResult<pb::GetProviderResponse> {
        let org_id = actor(&ctx)?.org()?;
        let row = providers::org_provider(&self.app, org_id).await?;
        let provider = row.map(|p| pb::OrgProvider {
            label: p.label,
            issuer: p.issuer,
            client_id: p.client_id,
            tested: p.tested_at.is_some(),
            enabled: p.enabled,
            required: p.required,
            updated_at: timestamp(p.updated_at).into(),
            updated_by: p.updated_by,
            ..Default::default()
        });
        Response::ok(pb::GetProviderResponse {
            available: providers::available(&self.app.config),
            redirect: providers::callback(&self.app.config, Some(org_id)).unwrap_or_default(),
            provider: provider.into(),
            ..Default::default()
        })
    }

    async fn save_provider(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SaveProviderRequest>,
    ) -> ServiceResult<pb::SaveProviderResponse> {
        let new = NewSettings {
            label: r.label,
            issuer: r.issuer,
            client_id: r.client_id,
            client_secret: r.client_secret,
        };
        providers::save(&self.app, actor(&ctx)?, session(&ctx)?, new, r.password).await?;
        Response::ok(pb::SaveProviderResponse::default())
    }

    async fn set_provider_use(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SetProviderUseRequest>,
    ) -> ServiceResult<pb::SetProviderUseResponse> {
        let (me, session) = (actor(&ctx)?, session(&ctx)?);
        providers::set_use(&self.app, me, session, r.enabled, r.required, r.password).await?;
        Response::ok(pb::SetProviderUseResponse::default())
    }

    async fn remove_provider(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::RemoveProviderRequest>,
    ) -> ServiceResult<pb::RemoveProviderResponse> {
        providers::remove(&self.app, actor(&ctx)?, session(&ctx)?, r.password).await?;
        Response::ok(pb::RemoveProviderResponse::default())
    }

    async fn lift_requirement(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::LiftRequirementRequest>,
    ) -> ServiceResult<pb::LiftRequirementResponse> {
        if r.org_id.is_empty() {
            return Err(Error::invalid(Text::same("org_id")).into());
        }
        providers::lift_requirement(&self.app, actor(&ctx)?, r.org_id).await?;
        Response::ok(pb::LiftRequirementResponse::default())
    }
}
