//! The services of this area. They translate between protobuf and the use cases
//! and decide nothing.

use std::sync::Arc;

use acta_platform::access::{Access, Need};
use acta_platform::rpc::{actor, millis, timestamp};
use acta_platform::{App, Error};
use acta_rules::i18n::Text;
use acta_rules::permissions::Ability;
use connectrpc::{RequestContext, Response, Router, ServiceRequest, ServiceResult};

use crate::pb::{self, DocumentsServiceExt, OrgServiceExt, ScreenshotsServiceExt};
use crate::{documents, files, logo, screenshots, to_the_end};

/// What each call needs; the server refuses what is not here. An organisation
/// and the rights on the single file are checked by the use cases.
pub const ACCESS: &Access = &[
    ("acta.files.v1.DocumentsService/List", Need::SignedIn),
    ("acta.files.v1.DocumentsService/Page", Need::SignedIn),
    ("acta.files.v1.DocumentsService/UpdateContent", Need::SignedIn),
    ("acta.files.v1.DocumentsService/Rename", Need::SignedIn),
    ("acta.files.v1.DocumentsService/Delete", Need::SignedIn),
    ("acta.files.v1.ScreenshotsService/List", Need::SignedIn),
    ("acta.files.v1.ScreenshotsService/Delete", Need::SignedIn),
    ("acta.files.v1.ScreenshotsService/DeleteRange", Need::SignedIn),
    ("acta.files.v1.OrgService/DeleteLogo", Need::Can(Ability::SettingsManage)),
];

/// Adds the services of this area.
pub fn register(app: &App, router: Router) -> Router {
    let router = DocumentsServiceExt::register(Arc::new(Documents(app.clone())), router);
    let router = ScreenshotsServiceExt::register(Arc::new(Screenshots(app.clone())), router);
    OrgServiceExt::register(Arc::new(Org(app.clone())), router)
}

#[derive(Clone)]
pub struct Documents(pub App);
#[derive(Clone)]
pub struct Screenshots(pub App);
#[derive(Clone)]
pub struct Org(pub App);

impl From<files::Document> for pb::Document {
    fn from(d: files::Document) -> Self {
        pb::Document {
            id: d.id,
            project_id: d.project_id,
            entry_id: d.entry_id,
            org_id: d.org_id,
            user_id: d.user_id,
            filename: d.filename,
            mime_type: d.mime_type,
            size: d.size,
            created_at: timestamp(d.created_at).into(),
            ..Default::default()
        }
    }
}

impl From<documents::PageDocument> for pb::PageDocument {
    fn from(d: documents::PageDocument) -> Self {
        let doc = d.doc;
        pb::PageDocument {
            id: doc.id,
            project_id: doc.project_id,
            entry_id: doc.entry_id,
            org_id: doc.org_id,
            user_id: doc.user_id,
            filename: doc.filename,
            mime_type: doc.mime_type,
            size: doc.size,
            created_at: timestamp(doc.created_at).into(),
            project_title: d.project_title,
            customer_id: d.customer_id,
            entry_description: d.entry_description,
            entry_started_at: d.entry_started_at.map(timestamp).into(),
            uploader: d.uploader,
            mine: d.mine,
            ..Default::default()
        }
    }
}

impl From<documents::UploadEntry> for pb::UploadEntry {
    fn from(e: documents::UploadEntry) -> Self {
        pb::UploadEntry {
            id: e.id,
            project_id: e.project_id,
            started_at: timestamp(e.started_at).into(),
            description: e.description,
            ..Default::default()
        }
    }
}

impl From<files::Screenshot> for pb::Screenshot {
    fn from(s: files::Screenshot) -> Self {
        pb::Screenshot {
            id: s.id,
            user_id: s.user_id,
            org_id: s.org_id,
            project_id: s.project_id,
            captured_at: timestamp(s.captured_at).into(),
            width: s.width,
            height: s.height,
            size: s.size,
            ..Default::default()
        }
    }
}

impl pb::DocumentsService for Documents {
    async fn list(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DocumentsServiceListRequest>,
    ) -> ServiceResult<pb::DocumentsServiceListResponse> {
        let filled = |id: Option<&'_ str>| id.filter(|id| !id.is_empty()).map(str::to_owned);
        let (entry_id, project_id) = (filled(r.entry_id), filled(r.project_id));
        let list = documents::list(&self.0, actor(&ctx)?, entry_id.as_deref(), project_id.as_deref()).await?;
        Response::ok(pb::DocumentsServiceListResponse {
            documents: list.into_iter().map(Into::into).collect(),
            ..Default::default()
        })
    }

    async fn page(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::PageRequest>,
    ) -> ServiceResult<pb::PageResponse> {
        let (list, entries) = documents::page(&self.0, actor(&ctx)?).await?;
        Response::ok(pb::PageResponse {
            documents: list.into_iter().map(Into::into).collect(),
            upload_entries: entries.into_iter().map(Into::into).collect(),
            ..Default::default()
        })
    }

    async fn update_content(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::UpdateContentRequest>,
    ) -> ServiceResult<pb::UpdateContentResponse> {
        let (app, me) = (self.0.clone(), actor(&ctx)?.clone());
        let (id, content) = (r.id.to_owned(), r.content.to_owned());
        to_the_end(async move { documents::update_content(&app, &me, &id, content).await }).await?;
        Response::ok(pb::UpdateContentResponse::default())
    }

    async fn rename(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::RenameRequest>,
    ) -> ServiceResult<pb::RenameResponse> {
        documents::rename(&self.0, actor(&ctx)?, r.id, r.filename).await?;
        Response::ok(pb::RenameResponse::default())
    }

    async fn delete(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DocumentsServiceDeleteRequest>,
    ) -> ServiceResult<pb::DocumentsServiceDeleteResponse> {
        let (app, me, id) = (self.0.clone(), actor(&ctx)?.clone(), r.id.to_owned());
        to_the_end(async move { documents::delete(&app, &me, &id).await }).await?;
        Response::ok(pb::DocumentsServiceDeleteResponse::default())
    }
}

impl pb::ScreenshotsService for Screenshots {
    async fn list(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ScreenshotsServiceListRequest>,
    ) -> ServiceResult<pb::ScreenshotsServiceListResponse> {
        let from = r.from.as_option().map(|t| millis(t.seconds, t.nanos));
        let to = r.to.as_option().map(|t| millis(t.seconds, t.nanos));
        if from.is_some() != to.is_some() {
            return Err(Error::invalid(Text::NONE).into());
        }
        let list = screenshots::list(&self.0, actor(&ctx)?, from.zip(to)).await?;
        Response::ok(pb::ScreenshotsServiceListResponse {
            screenshots: list.into_iter().map(Into::into).collect(),
            ..Default::default()
        })
    }

    async fn delete(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ScreenshotsServiceDeleteRequest>,
    ) -> ServiceResult<pb::ScreenshotsServiceDeleteResponse> {
        let (app, me, id) = (self.0.clone(), actor(&ctx)?.clone(), r.id.to_owned());
        to_the_end(async move { screenshots::delete(&app, &me, &id).await }).await?;
        Response::ok(pb::ScreenshotsServiceDeleteResponse::default())
    }

    async fn delete_range(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::DeleteRangeRequest>,
    ) -> ServiceResult<pb::DeleteRangeResponse> {
        let (app, me) = (self.0.clone(), actor(&ctx)?.clone());
        let from = r.from.as_option().map(|t| millis(t.seconds, t.nanos));
        let before = r.before.as_option().map(|t| millis(t.seconds, t.nanos));
        let deleted =
            to_the_end(async move { screenshots::delete_range(&app, &me, from, before).await }).await?;
        Response::ok(pb::DeleteRangeResponse {
            deleted: i32::try_from(deleted).unwrap_or(i32::MAX),
            ..Default::default()
        })
    }
}

impl pb::OrgService for Org {
    async fn delete_logo(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::DeleteLogoRequest>,
    ) -> ServiceResult<pb::DeleteLogoResponse> {
        let (app, me) = (self.0.clone(), actor(&ctx)?.clone());
        to_the_end(async move { logo::delete(&app, &me).await }).await?;
        Response::ok(pb::DeleteLogoResponse::default())
    }
}
