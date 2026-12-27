//! In-app notifications (docu/feat/collaboration N1–N6). Rows plus a live hint: every inserted row
//! publishes a `notification` event to the recipient's open tabs (plan E7).

use acta_rules::notifications::{DEFAULT_TIMER_HOURS, NotificationType, pref_of};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::{self, FromRow};
use crate::events::UserEvent;
use crate::ids::new_id;
use crate::session::Actor;
use crate::{App, Result, now_ms};

#[derive(Clone, Copy, Debug, Default)]
pub struct NotifyOptions<'a> {
    pub org_id: Option<&'a str>,
    pub link: Option<&'a str>,
    /// Same key for the same recipient = one notification (plan E8).
    pub dedupe_key: Option<&'a str>,
}

/// Notifies `user_ids` unless they switched the kind off. Returns the ids of
/// the accounts that actually got a new notification. Call it after the commit
/// of what it tells about. `data` holds the parameters of the text, which the
/// client renders in the reader's language.
pub async fn notify(
    app: &App,
    user_ids: &[String],
    r#type: NotificationType,
    data: Value,
    options: NotifyOptions<'_>,
) -> Result<Vec<String>> {
    let mut recipients = user_ids.to_vec();
    recipients.sort_unstable();
    recipients.dedup();
    if recipients.is_empty() {
        return Ok(recipients);
    }
    let ids: Vec<String> = recipients.iter().map(|_| new_id("ntf")).collect();
    // A kind with a switch goes to accounts that exist and have it on.
    let inserted: Vec<String> = db::query_scalar(
        "insert into notifications (id, user_id, org_id, type, data, link, dedupe_key, created_at)
         select r.id, r.user_id, $3, $4, $5, $6, $7, $8 from unnest($1::text[], $2::text[]) r (id, user_id)
         where $9::text is null or exists (
           select 1 from users u
           where u.id = r.user_id and not exists (
             select 1 from jsonb_array_elements_text(u.notification_prefs->'disabled') d where d.value = $9))
         on conflict do nothing
         returning user_id",
    )
    .bind(ids)
    .bind(recipients)
    .bind(options.org_id)
    .bind(r#type.as_str())
    .bind(data)
    .bind(options.link)
    .bind(options.dedupe_key)
    .bind(now_ms())
    .bind(pref_of(r#type).map(|p| p.as_str()))
    .fetch_all(&app.db)
    .await?;
    if !inserted.is_empty() {
        app.events.publish_all(&inserted, UserEvent::Notification).await;
    }
    Ok(inserted)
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
         where n.user_id = $1 and (not $2 or n.read_at is null) and ($3::bigint is null or n.created_at < $3)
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
         where user_id = $1 and read_at is null and ($2::text is null or org_id = $2)",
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

/// `users.notification_prefs`: the kinds an account switched off, and after how
/// many hours a running stopwatch is worth a reminder.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedPrefs {
    pub disabled: Vec<String>,
    pub timer_hours: i32,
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

const RETENTION_MS: i64 = 90 * 24 * 60 * 60 * 1000;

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
    use crate::testdb;

    #[tokio::test]
    async fn who_gets_a_notification() {
        testdb::with(async |app: App| {
            let people = testdb::seed_people(&app).await;
            let (admin, member) = (people.admin.id.clone(), people.member.id.clone());
            let both = [admin.clone(), member.clone(), admin.clone()];
            let prefs = ResolvedPrefs { disabled: vec!["team".into()], timer_hours: 3 };
            set_prefs(&app, &member, &prefs).await.unwrap();
            assert_eq!(get_prefs(&app, &member).await.unwrap(), prefs);
            let default = ResolvedPrefs { disabled: vec![], timer_hours: DEFAULT_TIMER_HOURS };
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
}
