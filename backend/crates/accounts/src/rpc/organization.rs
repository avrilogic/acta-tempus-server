use acta_platform::rpc::actor;
use acta_platform::{Actor, Error, Result};
use acta_rules::i18n::Text;
use connectrpc::{RequestContext, Response, ServiceRequest, ServiceResult};

use super::{Accounts, from_locale};
use crate::org::{self, General};
use crate::pb;

impl Accounts {
    /// The active organisation as it is now.
    async fn organization(&self, me: &Actor) -> Result<pb::Organization> {
        let org = org::get_organization(&self.app, me.org()?).await?;
        let org = org.ok_or_else(|| {
            Error::not_found(Text::new("Organisation nicht gefunden", "Organisation not found"))
        })?;
        Ok(org.into())
    }
}

impl pb::OrganizationService for Accounts {
    async fn get_organization(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::GetOrganizationRequest>,
    ) -> ServiceResult<pb::GetOrganizationResponse> {
        let organization = self.organization(actor(&ctx)?).await?;
        Response::ok(pb::GetOrganizationResponse { organization: organization.into(), ..Default::default() })
    }

    async fn update_general(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::UpdateGeneralRequest>,
    ) -> ServiceResult<pb::UpdateGeneralResponse> {
        let me = actor(&ctx)?;
        let input = General {
            name: r.name,
            slug: r.slug,
            default_locale: from_locale(r.default_locale),
            screenshots_enabled: r.screenshots_enabled,
        };
        org::update_general(&self.app, me.org()?, &input).await?;
        let organization = self.organization(me).await?;
        Response::ok(pb::UpdateGeneralResponse { organization: organization.into(), ..Default::default() })
    }

    async fn update_branding(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::UpdateBrandingRequest>,
    ) -> ServiceResult<pb::UpdateBrandingResponse> {
        let me = actor(&ctx)?;
        org::update_branding(&self.app, me.org()?, r.primary_color, r.secondary_color).await?;
        let organization = self.organization(me).await?;
        Response::ok(pb::UpdateBrandingResponse { organization: organization.into(), ..Default::default() })
    }

    async fn update_agent_access(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::UpdateAgentAccessRequest>,
    ) -> ServiceResult<pb::UpdateAgentAccessResponse> {
        let me = actor(&ctx)?;
        org::update_agent_access(&self.app, me.org()?, r.agent_access, r.agent_write_window_max).await?;
        let organization = self.organization(me).await?;
        Response::ok(pb::UpdateAgentAccessResponse {
            organization: organization.into(),
            ..Default::default()
        })
    }
}
