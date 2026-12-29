//! The mail of the day (specs/027): what can wait, once a day at ten. Then the reminder
//! of this morning is in it. A replica that finds it done already does nothing.

use acta_rules::notifications::{MailWay, NotificationType, Told, paper_of_the_day, pref_of};
use serde_json::Value;

use crate::db::{self, FromRow};
use crate::notifications::{language, resolve_prefs};
use crate::{App, Result, now_ms, outbox};

/// In the time zone of the server.
const HOUR: i8 = 10;

pub async fn tick(app: &App) {
    if app.mail.is_set_up()
        && let Err(e) = send(app, now_ms()).await
    {
        tracing::warn!(error = %e, "mails of the day not written");
    }
}

/// Writes them for everything that waited when it last was ten.
async fn send(app: &App, now: i64) -> Result<()> {
    let today = app.zone.date_of(now);
    let ten = |day: jiff::civil::Date| app.zone.ms_of(day.at(HOUR, 0, 0, 0));
    let until = if now >= ten(today) { ten(today) } else { ten(today.yesterday()?) };
    let people: Vec<String> = db::query_scalar(
        "select distinct user_id from notifications where mail = 'daily' and created_at < $1",
    )
    .bind(until)
    .fetch_all(&app.db)
    .await?;
    for user_id in &people {
        tell(app, user_id, until).await?;
    }
    Ok(())
}

#[derive(FromRow)]
struct Row {
    r#type: String,
    data: Value,
    link: Option<String>,
    created_at: i64,
    read_at: Option<i64>,
}

async fn tell(app: &App, user_id: &str, until: i64) -> Result<()> {
    let mut tx = app.db.begin().await?;
    let mut rows: Vec<Row> = db::query_as(
        "update notifications set mail = 'told' where user_id = $1 and mail = 'daily' and created_at < $2
         returning type, data, link, created_at, read_at",
    )
    .bind(user_id)
    .bind(until)
    .fetch_all(&mut *tx)
    .await?;
    let (prefs, locale): (Value, Option<String>) = db::query_as(
        "select u.notification_prefs, coalesce(u.locale, o.default_locale)
         from users u left join organizations o on o.id = u.org_id where u.id = $1",
    )
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    let prefs = resolve_prefs(&prefs);
    rows.sort_by_key(|row| row.created_at);
    // Not what they have seen in the meantime, or do not want any more.
    let told: Vec<Told> = rows
        .into_iter()
        .filter(|row| row.read_at.is_none())
        .filter_map(|row| {
            let kind = NotificationType::parse(&row.r#type)?;
            let wanted = prefs.mail_way(pref_of(kind)) != MailWay::Never;
            wanted.then_some(Told { kind, data: row.data, link: row.link, at: row.created_at })
        })
        .collect();
    if !told.is_empty() {
        let locale = language(locale.as_deref());
        let letter = paper_of_the_day(&told, locale, app.zone.tz()).letter(locale, &app.config.origin);
        outbox::post(&mut tx, user_id, &letter).await?;
    }
    tx.commit().await?;
    app.mail.wake();
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::mail::{Mailer, Outbox};
    use crate::notifications::{NotifyOptions, mark_read_by_key, notify};
    use crate::testdb;

    #[tokio::test]
    async fn once_a_day_what_could_wait() {
        testdb::with(async |mut app| {
            let people = testdb::seed_people(&app).await;
            let outbox = Outbox::default();
            app.mail = Mailer::keeping(&outbox);
            db::query("update users set email_confirmed_at = 1").execute(&app.db).await.unwrap();
            let (admin, today) = (people.admin.id.clone(), app.zone.today());
            let at = |days: i64, hour: i8| {
                let day = today.saturating_add(jiff::Span::new().days(days));
                app.zone.ms_of(day.at(hour, 30, 0, 0))
            };
            let joined = async |key: &str, name: &str, at: i64| {
                let options = NotifyOptions { dedupe_key: Some(key), ..Default::default() };
                let data = json!({ "name": name, "org": "Erste" });
                let kind = NotificationType::MemberJoined;
                notify(&app, std::slice::from_ref(&admin), kind, data, options).await.unwrap();
                let moved = "update notifications set created_at = $1 where dedupe_key = $2";
                db::query(moved).bind(at).bind(key).execute(&app.db).await.unwrap();
            };
            let mails = async |now: i64| {
                let (a, b) = tokio::join!(send(&app, now), send(&app, now));
                a.and(b).unwrap();
                outbox::deliver(&app).await.unwrap();
                let all: Vec<_> = outbox.lock().unwrap().drain(..).collect();
                all
            };
            joined("a", "Mia", at(0, 7)).await;
            joined("b", "Kai", at(0, 8)).await;
            joined("c", "Schon gelesen", at(0, 8)).await;
            joined("d", "Morgen", at(0, 11)).await;
            mark_read_by_key(&app, &admin, "c").await.unwrap();

            assert!(mails(at(0, 9)).await.is_empty(), "not before ten");
            let [(to, subject, text)] = &mails(at(0, 12)).await[..] else { panic!("one mail") };
            assert_eq!(
                (to.as_str(), subject.as_str()),
                ("admin@one.test", "Neues Mitglied in Erste und 1 weitere")
            );
            let (first, second) = (text.find("Mia ist").unwrap(), text.find("Kai ist").unwrap());
            assert!(first < second && !text.contains("Schon gelesen") && !text.contains("Morgen"), "{text}");
            assert!(mails(at(0, 13)).await.is_empty(), "once");
            // The server was off at ten.
            assert_eq!(mails(at(2, 6)).await.len(), 1);
        })
        .await;
    }
}
