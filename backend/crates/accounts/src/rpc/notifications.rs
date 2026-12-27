use acta_platform::Error;
use acta_platform::notifications::{self, ListOptions, NotificationItem, ResolvedPrefs};
use acta_platform::rpc::{actor, millis, timestamp};
use acta_rules::notifications::NotificationPref;
use connectrpc::{RequestContext, Response, ServiceRequest, ServiceResult};

use super::Accounts;
use crate::fields::INVALID_VALUES;
use crate::memberships::may_change_account;
use crate::pb;

impl From<NotificationItem> for pb::Notification {
    fn from(n: NotificationItem) -> Self {
        pb::Notification {
            id: n.id,
            r#type: n.r#type,
            // Always an object; anything else has no parameters for the text.
            data: serde_json::from_value::<buffa_types::google::protobuf::Struct>(n.data).ok().into(),
            link: n.link,
            org_id: n.org_id,
            org_name: n.org_name,
            read_at: n.read_at.map(timestamp).into(),
            created_at: timestamp(n.created_at).into(),
            ..Default::default()
        }
    }
}

impl pb::NotificationsService for Accounts {
    async fn list(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::NotificationsServiceListRequest>,
    ) -> ServiceResult<pb::NotificationsServiceListResponse> {
        if r.limit.is_some_and(|n| !(1..=100).contains(&n)) {
            return Err(Error::invalid(INVALID_VALUES).into());
        }
        let options = ListOptions {
            unread_only: r.unread_only,
            limit: r.limit.map(i64::from),
            before: r.before.as_option().map(|t| millis(t.seconds, t.nanos)),
        };
        let list = notifications::list_notifications(&self.app, actor(&ctx)?, options).await?;
        let notifications = list.into_iter().map(Into::into).collect();
        Response::ok(pb::NotificationsServiceListResponse { notifications, ..Default::default() })
    }

    async fn unread_count(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::UnreadCountRequest>,
    ) -> ServiceResult<pb::UnreadCountResponse> {
        let count = notifications::unread_count(&self.app, actor(&ctx)?).await?;
        Response::ok(pb::UnreadCountResponse { count, ..Default::default() })
    }

    async fn mark_read(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::MarkReadRequest>,
    ) -> ServiceResult<pb::MarkReadResponse> {
        let ids: Vec<String> = r.ids.iter().map(|id| (*id).to_owned()).collect();
        notifications::mark_read(&self.app, actor(&ctx)?, Some(&ids)).await?;
        Response::ok(pb::MarkReadResponse::default())
    }

    async fn mark_all_read(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::MarkAllReadRequest>,
    ) -> ServiceResult<pb::MarkAllReadResponse> {
        notifications::mark_read(&self.app, actor(&ctx)?, None).await?;
        Response::ok(pb::MarkAllReadResponse::default())
    }

    async fn delete(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::NotificationsServiceDeleteRequest>,
    ) -> ServiceResult<pb::NotificationsServiceDeleteResponse> {
        notifications::delete_notification(&self.app, actor(&ctx)?, r.id).await?;
        Response::ok(pb::NotificationsServiceDeleteResponse::default())
    }

    async fn preferences(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::PreferencesRequest>,
    ) -> ServiceResult<pb::PreferencesResponse> {
        let prefs = notifications::get_prefs(&self.app, &actor(&ctx)?.id).await?;
        let preferences = pb::NotificationPrefs {
            disabled: prefs.disabled,
            timer_hours: prefs.timer_hours,
            ..Default::default()
        };
        Response::ok(pb::PreferencesResponse { preferences: preferences.into(), ..Default::default() })
    }

    async fn set_preferences(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SetPreferencesRequest>,
    ) -> ServiceResult<pb::SetPreferencesResponse> {
        let prefs = ResolvedPrefs {
            disabled: r.preferences.disabled.iter().map(|kind| (*kind).to_owned()).collect(),
            timer_hours: r.preferences.timer_hours,
        };
        let known = prefs.disabled.iter().all(|kind| NotificationPref::parse(kind).is_some());
        if !known || !(1..=24).contains(&prefs.timer_hours) {
            return Err(Error::invalid(INVALID_VALUES).into());
        }
        let me = actor(&ctx)?;
        may_change_account(&self.app, me).await?;
        notifications::set_prefs(&self.app, &me.id, &prefs).await?;
        Response::ok(pb::SetPreferencesResponse::default())
    }
}
