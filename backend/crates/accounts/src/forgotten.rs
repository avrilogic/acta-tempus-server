//! A new password for whoever has forgotten the old one (specs/023 US6), with a
//! code sent to the address of the account.

use acta_platform::{App, Error, Result};
use acta_rules::i18n::{AppLocale, Text};

use crate::address;
use crate::auth::{clear_login_attempts, set_password};
use crate::fields::{EMAIL_INVALID, Fields, FormResult, at, is_email, length};
use crate::mail_codes::{self, Purpose};
use crate::people::{PASSWORD_MIN, account_of};

const NO_MAIL: Text = Text::new(
    "Diese Installation verschickt keine Mails. Bitte wende dich an deine Organisation.",
    "This installation sends no mails. Please ask your organisation.",
);

pub(crate) fn needs_mail(app: &App) -> Result<()> {
    if app.mail.is_set_up() { Ok(()) } else { Err(Error::conflict(NO_MAIL)) }
}

/// Sends a code. For an address without an account it does the same but the
/// mail, and nobody waits for that: neither the answer nor its time tells.
pub async fn request(app: &App, email: &str, client: Option<&str>, locale: AppLocale) -> FormResult<()> {
    needs_mail(app)?;
    let email = email.trim().to_lowercase();
    if !is_email(&email) {
        return Err(at("email", Error::invalid(EMAIL_INVALID)));
    }
    let code = mail_codes::new_code(app, Purpose::Password, &email, client).await;
    let code = code.map_err(|e| at("email", e))?;
    if account_of(app, &email).await?.is_some() {
        let app = app.clone();
        // What goes wrong is in the log.
        tokio::spawn(async move { mail_codes::send(&app, Purpose::Password, &email, &code, locale).await });
    }
    Ok(())
}

/// Sets the password and ends all sessions of the account.
pub async fn reset(app: &App, email: &str, code: &str, password: &str) -> FormResult<()> {
    needs_mail(app)?;
    let email = email.trim().to_lowercase();
    let mut fields = Fields::default();
    fields.check(length(password) >= 8, "password", PASSWORD_MIN);
    fields.finish()?;
    mail_codes::check(app, Purpose::Password, &email, code).await?;
    if let Some(user_id) = account_of(app, &email).await? {
        address::confirmed(app, &user_id).await?;
        set_password(app, &user_id, password, None).await?;
    }
    mail_codes::forget(app, Purpose::Password, &email).await?;
    // Whoever had to ask for a new one has often tried the old one first.
    clear_login_attempts(app, &email).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use acta_platform::Kind;
    use acta_platform::mail::{Mailer, Outbox};
    use acta_platform::testdb;

    use super::*;
    use crate::auth::{create_session, sign_in};

    #[tokio::test]
    async fn a_code_from_the_mail_sets_a_new_password() {
        testdb::with(async |mut app| {
            let p = testdb::seed_people(&app).await;
            let email = p.member.email.to_uppercase();
            let ask = async |app: &App, email: &str| request(app, email, None, AppLocale::En).await;
            // Without a mail server there is nothing to offer.
            assert_eq!(ask(&app, &email).await.unwrap_err().error.kind(), Some(Kind::Conflict));

            let outbox = Outbox::default();
            app.mail = Mailer::keeping(&outbox);
            create_session(&app, &p.member.id).await.unwrap().unwrap();
            ask(&app, "nobody@one.test").await.unwrap();
            ask(&app, &email).await.unwrap();
            // Sent beside the answer, and only to who has an account.
            while outbox.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let (to, subject, text) = outbox.lock().unwrap().pop().unwrap();
            assert!(outbox.lock().unwrap().is_empty());
            assert_eq!(to, "member@one.test");
            let code = subject.strip_suffix(" is your code for a new password").unwrap();
            assert!(text.contains(code) && text.contains("30 minutes"), "{text}");

            let refused = reset(&app, &email, "123", "new-password").await.unwrap_err();
            assert_eq!(refused.fields[0].0, "code");
            assert_eq!(reset(&app, &email, code, "short").await.unwrap_err().fields[0].0, "password");
            reset(&app, &email, code, "new-password").await.unwrap();
            let sessions: i64 = acta_platform::db::query_scalar("select count(*) from sessions")
                .fetch_one(&app.db)
                .await
                .unwrap();
            assert_eq!(sessions, 0);
            // Whoever read the code has the address; the owner is told by mail, too.
            assert!(address::is_confirmed(&app, &p.member.id).await.unwrap());
            acta_platform::outbox::deliver(&app).await.unwrap();
            assert_eq!(outbox.lock().unwrap().pop().unwrap().1, "Dein Passwort ist neu");
            sign_in(&app, &email, "new-password").await.unwrap();
            assert!(reset(&app, &email, code, "other-password").await.is_err(), "a code works once");

            // One address does not get mail without end.
            for _ in 0..9 {
                ask(&app, &email).await.unwrap();
            }
            assert_eq!(ask(&app, &email).await.unwrap_err().error.kind(), Some(Kind::TooMany));
        })
        .await;
    }
}
