use std::collections::HashMap;

use acta_platform::language::spoken;
use acta_platform::notifications::{self, ListOptions, MailPrefs, NotificationItem, ResolvedPrefs};
use acta_platform::rpc::{actor, millis, timestamp};
use acta_platform::{Error, client};
use acta_rules::notifications::{MailPreset, MailWay, NotificationPref};
use buffa::EnumValue;
use connectrpc::{RequestContext, Response, ServiceRequest, ServiceResult};

use super::Accounts;
use crate::address;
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

fn to_way(way: MailWay) -> EnumValue<pb::MailWay> {
    match way {
        MailWay::AtOnce => pb::MailWay::MAIL_WAY_AT_ONCE,
        MailWay::Daily => pb::MailWay::MAIL_WAY_DAILY,
        MailWay::Never => pb::MailWay::MAIL_WAY_NEVER,
    }
    .into()
}

fn from_way(way: EnumValue<pb::MailWay>) -> Option<MailWay> {
    match way.as_known()? {
        pb::MailWay::MAIL_WAY_AT_ONCE => Some(MailWay::AtOnce),
        pb::MailWay::MAIL_WAY_DAILY => Some(MailWay::Daily),
        pb::MailWay::MAIL_WAY_NEVER => Some(MailWay::Never),
        pb::MailWay::MAIL_WAY_UNSPECIFIED => None,
    }
}

fn to_preset(preset: MailPreset) -> EnumValue<pb::MailPreset> {
    match preset {
        MailPreset::Quiet => pb::MailPreset::MAIL_PRESET_QUIET,
        MailPreset::All => pb::MailPreset::MAIL_PRESET_ALL,
        MailPreset::Own => pb::MailPreset::MAIL_PRESET_OWN,
    }
    .into()
}

/// For each kind that has a choice.
fn ways<M: FromIterator<(String, EnumValue<pb::MailWay>)>>(of: impl Fn(NotificationPref) -> MailWay) -> M {
    let free = NotificationPref::ALL.iter().filter(|pref| pref.always().is_none());
    free.map(|&pref| (pref.as_str().to_owned(), to_way(of(pref)))).collect()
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
        let me = actor(&ctx)?;
        let prefs = notifications::get_prefs(&self.app, &me.id).await?;
        let own = &prefs.mail.own;
        let preferences = pb::NotificationPrefs {
            mail_preset: to_preset(prefs.mail.preset),
            mail_ways: ways(|pref| own.get(pref.as_str()).copied().unwrap_or(pref.quiet())),
            disabled: prefs.disabled,
            timer_hours: prefs.timer_hours,
            ..Default::default()
        };
        let mail = if self.app.mail.is_set_up() {
            Some(pb::MailAddress {
                address: me.email.clone(),
                confirmed: address::is_confirmed(&self.app, &me.id).await?,
                quiet_ways: ways(NotificationPref::quiet),
                ..Default::default()
            })
        } else {
            None
        };
        Response::ok(pb::PreferencesResponse {
            preferences: preferences.into(),
            mail: mail.into(),
            ..Default::default()
        })
    }

    async fn set_preferences(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::SetPreferencesRequest>,
    ) -> ServiceResult<pb::SetPreferencesResponse> {
        let me = actor(&ctx)?;
        may_change_account(&self.app, me).await?;
        let given = &r.preferences;
        let invalid = || Error::invalid(INVALID_VALUES);
        let preset = match given.mail_preset.as_known().ok_or_else(invalid)? {
            // A client that is older than the mails.
            pb::MailPreset::MAIL_PRESET_UNSPECIFIED => None,
            pb::MailPreset::MAIL_PRESET_QUIET => Some(MailPreset::Quiet),
            pb::MailPreset::MAIL_PRESET_ALL => Some(MailPreset::All),
            pb::MailPreset::MAIL_PRESET_OWN => Some(MailPreset::Own),
        };
        let mail = match preset {
            None => notifications::get_prefs(&self.app, &me.id).await?.mail,
            Some(preset) => {
                let mut own = HashMap::new();
                for (kind, way) in &given.mail_ways {
                    let free = NotificationPref::parse(kind).is_some_and(|pref| pref.always().is_none());
                    let way = from_way(*way).filter(|_| free).ok_or_else(invalid)?;
                    own.insert((*kind).to_owned(), way);
                }
                MailPrefs { preset, own }
            }
        };
        let prefs = ResolvedPrefs {
            disabled: given.disabled.iter().map(|kind| (*kind).to_owned()).collect(),
            timer_hours: given.timer_hours,
            mail,
        };
        let can_be_off =
            |kind: &String| NotificationPref::parse(kind).is_some_and(NotificationPref::can_be_off);
        if !prefs.disabled.iter().all(can_be_off) || !(1..=24).contains(&prefs.timer_hours) {
            return Err(invalid().into());
        }
        notifications::set_prefs(&self.app, &me.id, &prefs).await?;
        Response::ok(pb::SetPreferencesResponse::default())
    }

    async fn send_address_code(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::SendAddressCodeRequest>,
    ) -> ServiceResult<pb::SendAddressCodeResponse> {
        let client = client::known(&self.app.config, &ctx);
        address::send_code(&self.app, actor(&ctx)?, client.as_deref(), spoken()).await?;
        Response::ok(pb::SendAddressCodeResponse::default())
    }

    async fn confirm_address(
        &self,
        ctx: RequestContext,
        r: ServiceRequest<'_, pb::ConfirmAddressRequest>,
    ) -> ServiceResult<pb::ConfirmAddressResponse> {
        address::confirm(&self.app, actor(&ctx)?, r.code).await?;
        Response::ok(pb::ConfirmAddressResponse::default())
    }
}
