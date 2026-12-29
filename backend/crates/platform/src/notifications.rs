//! Notifications (docu/feat/collaboration N1–N6): in the list, by mail or both, as
//! the recipient chose (specs/027). Every new row in the list publishes a
//! `notification` event to the recipient's open tabs (plan E7).

use std::collections::HashMap;

use acta_rules::i18n::{AppLocale, DEFAULT_LOCALE};
use acta_rules::notifications::{
    DEFAULT_TIMER_HOURS, MailPreset, MailWay, NotificationPref, NotificationType, Told, pref_of,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::{self, FromRow};
use crate::events::UserEvent;
use crate::ids::new_id;
use crate::session::Actor;
use crate::{App, Result, now_ms, outbox};

#[derive(Clone, Copy, Debug, Default)]
pub struct NotifyOptions<'a> {
    pub org_id: Option<&'a str>,
    pub link: Option<&'a str>,
    /// Same key for the same recipient = one notification (plan E8).
    pub dedupe_key: Option<&'a str>,
}

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// More mails than that in a day, and the next ones wait for the mail of the day: nobody
/// can fill somebody's mailbox by way of this program.
const AT_ONCE_A_DAY: i64 = 30;

/// Whom something is told, and what they chose.
#[derive(FromRow)]
struct Recipient {
    id: String,
    notification_prefs: Value,
    locale: Option<String>,
    email_confirmed_at: Option<i64>,
    disabled_at: Option<i64>,
    mails_today: i64,
}

impl Recipient {
    /// Whether it gets into the list, and when its mail comes. `None`: they want neither.
    fn wants(&self, pref: NotificationPref, mails: bool) -> Option<(bool, Option<MailWay>)> {
        let prefs = resolve_prefs(&self.notification_prefs);
        // Only to an address that is known to be theirs.
        let reachable = mails && self.email_confirmed_at.is_some() && self.disabled_at.is_none();
        let way = match prefs.mail_way(pref) {
            _ if !reachable => None,
            MailWay::Never => None,
            MailWay::AtOnce if self.mails_today >= AT_ONCE_A_DAY && pref.always().is_none() => {
                Some(MailWay::Daily)
            }
            way => Some(way),
        };
        let listed = prefs.lists(pref);
        (listed || way.is_some()).then_some((listed, way))
    }
}

/// The language of a mail: that of the account, else of its organisation.
pub(crate) fn language(stored: Option<&str>) -> AppLocale {
    stored.and_then(AppLocale::parse).unwrap_or(DEFAULT_LOCALE)
}

/// Notifies `user_ids` the way each of them chose. Returns the ids of the accounts
/// that actually got something new. Call it after the commit of what it tells about.
/// `data` holds the parameters of the text, which the client and the mail render in the
/// reader's language.
pub async fn notify(
    app: &App,
    user_ids: &[String],
    r#type: NotificationType,
    data: Value,
    options: NotifyOptions<'_>,
) -> Result<Vec<String>> {
    if user_ids.is_empty() {
        return Ok(vec![]);
    }
    let now = now_ms();
    let recipients: Vec<Recipient> = db::query_as(
        "select u.id, u.notification_prefs, coalesce(u.locale, o.default_locale) as locale,
           u.email_confirmed_at, u.disabled_at,
           (select count(*) from notifications n
            where n.user_id = u.id and n.mail = 'atOnce' and n.created_at > $2) as mails_today
         from users u left join organizations o on o.id = u.org_id
         where u.id = any($1) order by u.id",
    )
    .bind(user_ids)
    .bind(now - DAY_MS)
    .fetch_all(&app.db)
    .await?;
    let (pref, mails) = (pref_of(r#type), app.mail.is_set_up());
    let wanted = recipients.iter().filter_map(|r| Some((r, r.wants(pref, mails)?)));
    let (mut people, mut listed, mut ways) = (vec![], vec![], vec![]);
    for (recipient, (in_list, way)) in wanted {
        people.push(recipient);
        listed.push(in_list);
        ways.push(way);
    }
    if people.is_empty() {
        return Ok(vec![]);
    }

    let mut tx = app.db.begin().await?;
    let inserted: Vec<String> = db::query_scalar(
        "insert into notifications (id, user_id, org_id, type, data, link, dedupe_key, created_at, listed, mail)
         select r.id, r.user_id, $5, $6, $7, $8, $9, $10, r.listed, r.mail
         from unnest($1::text[], $2::text[], $3::bool[], $4::text[]) r (id, user_id, listed, mail)
         where true
         on conflict do nothing
         returning user_id",
    )
    .bind(people.iter().map(|_| new_id("ntf")).collect::<Vec<_>>())
    .bind(people.iter().map(|r| r.id.clone()).collect::<Vec<_>>())
    .bind(listed.clone())
    .bind(ways.iter().map(|way| way.map(MailWay::as_str)).collect::<Vec<_>>())
    .bind(options.org_id)
    .bind(r#type.as_str())
    .bind(data.clone())
    .bind(options.link)
    .bind(options.dedupe_key)
    .bind(now)
    .fetch_all(&mut *tx)
    .await?;
    let told = Told { kind: r#type, data, link: options.link.map(str::to_owned), at: now };
    let (mut in_list, mut posted) = (vec![], false);
    for ((recipient, listed), way) in people.into_iter().zip(listed).zip(ways) {
        if !inserted.contains(&recipient.id) {
            continue;
        }
        if way == Some(MailWay::AtOnce) {
            let locale = language(recipient.locale.as_deref());
            let letter = told.paper(locale, app.zone.tz()).letter(locale, &app.config.origin);
            outbox::post(&mut tx, &recipient.id, &letter).await?;
            posted = true;
        }
        if listed {
            in_list.push(recipient.id.clone());
        }
    }
    tx.commit().await?;
    if posted {
        app.mail.wake();
    }
    if !in_list.is_empty() {
        app.events.publish_all(&in_list, UserEvent::Notification).await;
    }
    Ok(inserted)
}

/// Tells somebody what happened to their account, in case it was not them. It has
/// happened: what goes wrong with telling is in the log.
pub async fn tell_owner(app: &App, user_id: &str, r#type: NotificationType, data: Value) {
    let options = NotifyOptions { link: Some("/profile"), ..Default::default() };
    if let Err(e) = notify(app, &[user_id.to_owned()], r#type, data, options).await {
        tracing::warn!(error = %e, r#type = r#type.as_str(), "the owner of an account was not told");
    }
}

/// Org admins of an organisation, e.g. to tell them someone joined.
pub async fn org_admin_ids(app: &App, org_id: &str, except: Option<&str>) -> Result<Vec<String>> {
    Ok(db::query_scalar(
        "select user_id from memberships
         where org_id = $1 and role = 'orgadmin' and user_id is distinct from $2
         order by created_at, user_id",
    )
    .bind(org_id)
    .bind(except)
    .fetch_all(&app.db)
    .await?)
}

#[derive(Clone, Debug, FromRow)]
pub struct NotificationItem {
    pub id: String,
    /// As stored; the client knows the texts by it.
    pub r#type: String,
    pub data: Value,
    pub link: Option<String>,
    pub org_id: Option<String>,
    pub org_name: Option<String>,
    pub read_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ListOptions {
    pub unread_only: bool,
    /// 30 when absent.
    pub limit: Option<i64>,
    /// Only older ones; epoch milliseconds.
    pub before: Option<i64>,
}

/// Newest first. In a session of one organisation these are the ones about it.
pub async fn list_notifications(
    app: &App,
    me: &Actor,
    options: ListOptions,
) -> Result<Vec<NotificationItem>> {
    Ok(db::query_as(
        "select n.id, n.type, n.data, n.link, n.org_id, o.name as org_name, n.read_at, n.created_at
         from notifications n left join organizations o on o.id = n.org_id
         where n.user_id = $1 and n.listed and (not $2 or n.read_at is null) and ($3::bigint is null or n.created_at < $3)
           and ($5::text is null or n.org_id = $5)
         order by n.created_at desc
         limit $4",
    )
    .bind(&me.id)
    .bind(options.unread_only)
    .bind(options.before)
    .bind(options.limit.unwrap_or(30))
    .bind(&me.only_org)
    .fetch_all(&app.db)
    .await?)
}

pub async fn unread_count(app: &App, me: &Actor) -> Result<i32> {
    Ok(db::query_scalar(
        "select count(*)::int from notifications
         where user_id = $1 and listed and read_at is null and ($2::text is null or org_id = $2)",
    )
    .bind(&me.id)
    .bind(&me.only_org)
    .fetch_one(&app.db)
    .await?)
}

/// `None` = all of them.
pub async fn mark_read(app: &App, me: &Actor, ids: Option<&[String]>) -> Result<()> {
    db::query(
        "update notifications set read_at = $2
         where user_id = $1 and read_at is null and ($3::text[] is null or id = any($3))
           and ($4::text is null or org_id = $4)",
    )
    .bind(&me.id)
    .bind(now_ms())
    .bind(ids)
    .bind(&me.only_org)
    .execute(&app.db)
    .await?;
    app.events.publish(&me.id, UserEvent::Notification).await;
    Ok(())
}

pub async fn delete_notification(app: &App, me: &Actor, id: &str) -> Result<()> {
    db::query(
        "delete from notifications where user_id = $1 and id = $2 and ($3::text is null or org_id = $3)",
    )
    .bind(&me.id)
    .bind(id)
    .bind(&me.only_org)
    .execute(&app.db)
    .await?;
    app.events.publish(&me.id, UserEvent::Notification).await;
    Ok(())
}

/// Marks the notifications about one thing as read, e.g. an answered invitation.
pub async fn mark_read_by_key(app: &App, user_id: &str, dedupe_key: &str) -> Result<()> {
    db::query(
        "update notifications set read_at = $3 where user_id = $1 and dedupe_key = $2 and read_at is null",
    )
    .bind(user_id)
    .bind(dedupe_key)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    Ok(())
}

/// `users.notification_prefs`: the kinds an account wants not in its list, after how
/// many hours a running stopwatch is worth a reminder, and when mails come.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedPrefs {
    pub disabled: Vec<String>,
    pub timer_hours: i32,
    pub mail: MailPrefs,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MailPrefs {
    pub preset: MailPreset,
    /// For `MailPreset::Own`, by the names of the kinds; one that is missing comes as
    /// without a choice.
    #[serde(default)]
    pub own: HashMap<String, MailWay>,
}

impl ResolvedPrefs {
    pub fn lists(&self, pref: NotificationPref) -> bool {
        !pref.can_be_off() || self.disabled.iter().all(|off| off != pref.as_str())
    }

    pub fn mail_way(&self, pref: NotificationPref) -> MailWay {
        pref.mail(self.mail.preset, self.mail.own.get(pref.as_str()).copied())
    }
}

pub async fn get_prefs(app: &App, user_id: &str) -> Result<ResolvedPrefs> {
    let prefs: Option<Value> = db::query_scalar("select notification_prefs from users where id = $1")
        .bind(user_id)
        .fetch_optional(&app.db)
        .await?;
    Ok(resolve_prefs(&prefs.unwrap_or_default()))
}

/// What is not set is the default.
pub fn resolve_prefs(prefs: &Value) -> ResolvedPrefs {
    ResolvedPrefs {
        disabled: Vec::deserialize(&prefs["disabled"]).unwrap_or_default(),
        timer_hours: i32::deserialize(&prefs["timerHours"]).unwrap_or(DEFAULT_TIMER_HOURS),
        mail: MailPrefs::deserialize(&prefs["mail"]).unwrap_or_default(),
    }
}

pub async fn set_prefs(app: &App, user_id: &str, prefs: &ResolvedPrefs) -> Result<()> {
    db::query("update users set notification_prefs = $2, updated_at = $3 where id = $1")
        .bind(user_id)
        .bind(serde_json::to_value(prefs)?)
        .bind(now_ms())
        .execute(&app.db)
        .await?;
    Ok(())
}

const RETENTION_MS: i64 = 90 * DAY_MS;

/// Removes notifications older than 90 days (N6).
pub async fn prune_notifications(app: &App) -> Result<u64> {
    let done = db::query("delete from notifications where created_at < $1")
        .bind(now_ms() - RETENTION_MS)
        .execute(&app.db)
        .await?;
    Ok(done)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::mail::{Mailer, Outbox};
    use crate::testdb;

    #[tokio::test]
    async fn who_gets_a_notification() {
        testdb::with(async |app: App| {
            let people = testdb::seed_people(&app).await;
            let (admin, member) = (people.admin.id.clone(), people.member.id.clone());
            let both = [admin.clone(), member.clone(), admin.clone()];
            let mail = MailPrefs::default();
            let prefs = ResolvedPrefs { disabled: vec!["team".into()], timer_hours: 3, mail: mail.clone() };
            set_prefs(&app, &member, &prefs).await.unwrap();
            assert_eq!(get_prefs(&app, &member).await.unwrap(), prefs);
            let default = ResolvedPrefs { disabled: vec![], timer_hours: DEFAULT_TIMER_HOURS, mail };
            assert_eq!(get_prefs(&app, &admin).await.unwrap(), default);

            // Switched off by the member; somebody unknown is left out.
            let mut events = app.events.subscribe(&admin);
            let asked = [both.as_slice(), &["u-gone".to_owned()]].concat();
            let options =
                NotifyOptions { org_id: Some(&people.org_id), dedupe_key: Some("k"), ..Default::default() };
            let joined = NotificationType::MemberJoined;
            let data = json!({ "name": "Mia", "n": 2 });
            // The listener of a fresh process may not be up yet: ask until it is.
            let mut got = Vec::new();
            for key in 0..50 {
                let key = format!("k{key}");
                let options = NotifyOptions { dedupe_key: Some(&key), ..options };
                got = notify(&app, &asked, joined, data.clone(), options).await.unwrap();
                let wait = std::time::Duration::from_millis(100);
                if tokio::time::timeout(wait, events.next()).await == Ok(Some(UserEvent::Notification)) {
                    break;
                }
                assert_ne!(key, "k49", "no event");
                // The same key again is no second notification.
                assert!(notify(&app, &asked, joined, data.clone(), options).await.unwrap().is_empty());
            }
            assert_eq!(got, [admin.as_str()]);

            // An invitation always arrives; later, so the order of the list is certain.
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            let invited = NotificationType::InviteReceived;
            let mut got = notify(&app, &both, invited, json!({}), options).await.unwrap();
            got.sort();
            assert_eq!(got, [admin.clone(), member.clone()]);
            assert!(notify(&app, &both, invited, json!({}), options).await.unwrap().is_empty());

            let list = list_notifications(&app, &people.admin, ListOptions::default()).await.unwrap();
            assert_eq!(
                (list[0].r#type.as_str(), list[0].org_name.as_deref()),
                ("invite.received", Some("Erste GmbH"))
            );
            assert_eq!(list[1].data, data);
            assert_eq!(unread_count(&app, &people.member).await.unwrap(), 1);

            mark_read_by_key(&app, &member, "k").await.unwrap();
            assert_eq!(unread_count(&app, &people.member).await.unwrap(), 0);
            mark_read(&app, &people.admin, Some(&[list[0].id.clone()])).await.unwrap();
            let unread = ListOptions { unread_only: true, ..Default::default() };
            let left = list_notifications(&app, &people.admin, unread).await.unwrap();
            assert_eq!(left.len(), list.len() - 1);
            mark_read(&app, &people.admin, None).await.unwrap();
            assert_eq!(unread_count(&app, &people.admin).await.unwrap(), 0);

            // Somebody else's id does nothing.
            delete_notification(&app, &people.member, &list[0].id).await.unwrap();
            let older =
                ListOptions { before: Some(list[0].created_at + 1), limit: Some(1), ..Default::default() };
            assert_eq!(list_notifications(&app, &people.admin, older).await.unwrap()[0].id, list[0].id);
            delete_notification(&app, &people.admin, &list[0].id).await.unwrap();
            assert_ne!(list_notifications(&app, &people.admin, older).await.unwrap()[0].id, list[0].id);

            assert_eq!(org_admin_ids(&app, &people.org_id, None).await.unwrap(), [admin.as_str()]);
            assert!(org_admin_ids(&app, &people.org_id, Some(&admin)).await.unwrap().is_empty());

            db::query("update notifications set created_at = 1 where user_id = $1")
                .bind(&member)
                .execute(&app.db)
                .await
                .unwrap();
            assert_eq!(prune_notifications(&app).await.unwrap(), 1);
        })
        .await;
    }

    /// Each the way they chose, and only to an address that is known to be theirs.
    #[tokio::test]
    async fn who_gets_a_mail() {
        testdb::with(async |mut app: App| {
            let people = testdb::seed_people(&app).await;
            let (admin, member) = (people.admin.id.clone(), people.member.id.clone());
            let both = [admin.clone(), member.clone()];
            let outbox = Outbox::default();
            app.mail = Mailer::keeping(&outbox);
            let tell = async |app: &App, r#type, key: &str| {
                let options = NotifyOptions { dedupe_key: Some(key), ..Default::default() };
                notify(app, &both, r#type, json!({ "org": "Erste" }), options).await.unwrap().len()
            };
            let sent = async |app: &App| {
                outbox::deliver(app).await.unwrap();
                let mut all: Vec<_> =
                    outbox.lock().unwrap().drain(..).map(|(to, subject, _)| (to, subject)).collect();
                all.sort();
                all
            };
            let to = |who: &str, subject: &str| (format!("{who}@one.test"), subject.to_owned());

            let invited = NotificationType::InviteReceived;
            assert_eq!(tell(&app, invited, "a").await, 2);
            assert_eq!(sent(&app).await, [], "nobody has confirmed an address");

            let confirm =
                "update users set email_confirmed_at = 1, locale = case when id = 'u-member' then 'en' end";
            db::query(confirm).execute(&app.db).await.unwrap();
            let own = [("team".into(), MailWay::AtOnce), ("invites".into(), MailWay::Never)].into();
            let mail = MailPrefs { preset: MailPreset::Own, own };
            let prefs = ResolvedPrefs { disabled: vec!["team".into()], timer_hours: 3, mail };
            set_prefs(&app, &member, &prefs).await.unwrap();
            assert_eq!(get_prefs(&app, &member).await.unwrap(), prefs);
            assert_eq!(tell(&app, invited, "b").await, 2);
            assert_eq!(sent(&app).await, [to("admin", "Einladung zu Erste")]);
            // By mail only for the member; the admin hears of it in the mail of the day.
            let unread = unread_count(&app, &people.member).await.unwrap();
            for _ in 0..2 {
                tell(&app, NotificationType::MemberJoined, "c").await;
            }
            assert_eq!(sent(&app).await, [to("member", "New member in Erste")]);
            assert_eq!(unread_count(&app, &people.member).await.unwrap(), unread);
            // What guards the account comes whatever is chosen.
            for user_id in &both {
                tell_owner(&app, user_id, NotificationType::AccountPassword, json!({})).await;
            }
            let (admins, members) =
                (to("admin", "Dein Passwort ist neu"), to("member", "Your password is new"));
            assert_eq!(sent(&app).await, [admins, members.clone()]);

            // Nobody's mailbox is filled.
            for n in 0..40 {
                tell(&app, NotificationType::MemberJoined, &format!("many-{n}")).await;
            }
            let got = sent(&app).await.len();
            assert_eq!(
                i64::try_from(got).unwrap(),
                AT_ONCE_A_DAY - 2,
                "one was sent before, and the password"
            );
            tell_owner(&app, &member, NotificationType::AccountPassword, json!({})).await;
            assert_eq!(sent(&app).await, [members]);
        })
        .await;
    }
}
