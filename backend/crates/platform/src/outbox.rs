//! Mails that wait for the mail server (specs/027). Every replica sends: whoever
//! takes a mail has it for a minute, and if that replica is gone, another one goes on.
//! What is said at once, such as a code, does not wait here.

use std::time::Duration;

use acta_rules::paper::Letter;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use crate::db::{self, Connection, FromRow, Json};
use crate::ids::new_id;
use crate::{App, Error, Result, now_ms};

const MINUTE: i64 = 60_000;
/// How long a replica has a mail for itself.
const TURN: i64 = MINUTE;
/// All of sending, well within the turn.
const PATIENCE: Duration = Duration::from_secs(40);
const LONGEST_PAUSE: i64 = 60 * MINUTE;
/// After that, news is in the list only.
const WORTH: i64 = 3 * 24 * 60 * MINUTE;

/// Lets a mail to an account wait. After the commit, call `app.mail.wake()`.
pub async fn post(tx: &mut Connection, user_id: &str, letter: &Letter) -> Result<()> {
    let now = now_ms();
    db::query("insert into mails (id, user_id, letter, next_at, expires_at) values ($1, $2, $3, $4, $5)")
        .bind(new_id("mail"))
        .bind(user_id)
        .bind(Json(letter))
        .bind(now)
        .bind(now + WORTH)
        .execute(tx)
        .await?;
    Ok(())
}

#[derive(FromRow)]
struct Waiting {
    id: String,
    user_id: String,
    letter: Json<Letter>,
    tries: i32,
    expires_at: i64,
}

/// Takes the mail that waits longest; it is due again after the turn.
async fn next(app: &App) -> Result<Option<Waiting>> {
    let now = now_ms();
    Ok(db::query_as(
        "update mails set next_at = $2, tries = tries + 1
         where id = (select id from mails where next_at <= $1 order by expires_at, id limit 1 for update)
         returning id, user_id, letter, tries, expires_at",
    )
    .bind(now)
    .bind(now + TURN)
    .fetch_optional(&app.db)
    .await?)
}

/// Sends what is due.
pub async fn deliver(app: &App) -> Result<()> {
    while !app.is_shutting_down() {
        let Some(mail) = next(app).await? else { break };
        // Whoever is locked out by now, or has deleted the account, gets nothing more.
        let address: Option<String> = db::query_scalar(
            "select email from users where id = $1 and email_confirmed_at is not null and disabled_at is null",
        )
        .bind(&mail.user_id)
        .fetch_optional(&app.db)
        .await?;
        if let Some(address) = address.filter(|_| now_ms() < mail.expires_at) {
            let sent = timeout(PATIENCE, app.mail.send(&mail.id, &address, &mail.letter.0)).await;
            if let Err(e) = sent.unwrap_or_else(|_| Err(Error::fault("the mail server took too long"))) {
                tracing::warn!(error = %e, id = mail.id, tries = mail.tries, "mail not sent");
                put_off(app, &mail).await?;
                continue;
            }
        }
        db::query("delete from mails where id = $1").bind(&mail.id).execute(&app.db).await?;
    }
    Ok(())
}

async fn put_off(app: &App, mail: &Waiting) -> Result<()> {
    db::query("update mails set next_at = $2 where id = $1")
        .bind(&mail.id)
        .bind(now_ms() + pause(mail.tries))
        .execute(&app.db)
        .await?;
    Ok(())
}

/// How long to wait after so many tries: 1, 2, 4 … minutes.
fn pause(tries: i32) -> i64 {
    (MINUTE << (tries - 1).clamp(0, 10)).min(LONGEST_PAUSE)
}

/// Sends until the program stops. It ends between two mails: wait for it before the
/// database is closed, or a mail that is sent already goes out once more.
pub fn start(app: &App) -> JoinHandle<()> {
    let app = app.clone();
    tokio::spawn(async move {
        let mut stop = app.shutdown.clone();
        while app.mail.is_set_up() && !app.is_shutting_down() {
            if let Err(e) = deliver(&app).await {
                tracing::warn!(error = %e, "waiting mails not sent");
            }
            tokio::select! {
                () = app.mail.woken() => {}
                () = sleep(Duration::from_secs(60)) => {}
                _ = stop.wait_for(|stop| *stop) => {}
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::{Mailer, Outbox};
    use crate::testdb;

    #[test]
    fn pauses() {
        for (tries, minutes) in [(1, 1), (2, 2), (4, 8), (6, 32), (7, 60), (1000, 60)] {
            assert_eq!(pause(tries), minutes * MINUTE, "{tries}");
        }
    }

    #[tokio::test]
    async fn a_mail_waits_until_the_server_has_it() {
        testdb::with(async |mut app| {
            testdb::seed_people(&app).await;
            let confirm = "update users set email_confirmed_at = 1 where id in ('u-admin', 'u-member')";
            db::query(confirm).execute(&app.db).await.unwrap();
            let outbox = Outbox::default();
            let post = async |app: &App, to: &str| {
                let mut tx = app.db.begin().await.unwrap();
                let letter = Letter { subject: format!("To {to}"), ..Letter::default() };
                super::post(&mut tx, to, &letter).await.unwrap();
                tx.commit().await.unwrap();
            };
            let waiting = async |app: &App| -> Vec<(String, i32)> {
                let all = db::query_as("select user_id, tries from mails order by user_id");
                all.fetch_all(&app.db).await.unwrap()
            };
            let due = async |app: &App| {
                db::query("update mails set next_at = 0").execute(&app.db).await.unwrap();
            };

            // Nobody takes it: it is tried again, and later each time.
            post(&app, "u-admin").await;
            deliver(&app).await.unwrap();
            deliver(&app).await.unwrap();
            assert_eq!(waiting(&app).await, [("u-admin".to_owned(), 1)]);

            // One that never showed whose address it is, and one that is locked.
            app.mail = Mailer::keeping(&outbox);
            post(&app, "u-other").await;
            post(&app, "u-member").await;
            let lock = "update users set disabled_at = 1 where id = 'u-member'";
            db::query(lock).execute(&app.db).await.unwrap();
            due(&app).await;
            let two = app.clone();
            let (a, b) = tokio::join!(deliver(&app), deliver(&two));
            a.and(b).unwrap();
            let sent: Vec<_> = outbox.lock().unwrap().drain(..).map(|(to, ..)| to).collect();
            assert_eq!(sent, ["admin@one.test"], "once, and only that one");
            assert_eq!(waiting(&app).await, []);

            // Too old.
            post(&app, "u-admin").await;
            db::query("update mails set expires_at = 1").execute(&app.db).await.unwrap();
            deliver(&app).await.unwrap();
            assert!(outbox.lock().unwrap().is_empty() && waiting(&app).await.is_empty());
        })
        .await;
    }
}
