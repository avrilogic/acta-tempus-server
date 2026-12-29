//! Whose the address of an account is (specs/027). An org admin can enter any address
//! for a new account, and so can anybody where the sign-up sends no codes. Only what
//! was shown to belong to the person gets news by mail.

use acta_platform::{Actor, App, Error, Result, db, now_ms};
use acta_rules::i18n::AppLocale;

use crate::fields::{FormResult, at};
use crate::forgotten::needs_mail;
use crate::mail_codes::{self, Purpose};
use crate::memberships::may_change_account;

pub async fn is_confirmed(app: &App, user_id: &str) -> Result<bool> {
    let at: Option<Option<i64>> = db::query_scalar("select email_confirmed_at from users where id = $1")
        .bind(user_id)
        .fetch_optional(&app.db)
        .await?;
    Ok(at.flatten().is_some())
}

/// The person has read a mail that went there.
pub async fn confirmed(app: &App, user_id: &str) -> Result<()> {
    db::query("update users set email_confirmed_at = $2 where id = $1 and email_confirmed_at is null")
        .bind(user_id)
        .bind(now_ms())
        .execute(&app.db)
        .await?;
    Ok(())
}

/// The provider of the installation says that `email` belongs to them: of use when the
/// account has the same one.
pub(crate) async fn vouched(app: &App, user_id: &str, email: &str) -> Result<()> {
    db::query(
        "update users set email_confirmed_at = $3
         where id = $1 and email = $2 and email_confirmed_at is null",
    )
    .bind(user_id)
    .bind(email.trim().to_lowercase())
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    Ok(())
}

/// Sends a code to the address of the account.
pub async fn send_code(app: &App, me: &Actor, client: Option<&str>, locale: AppLocale) -> Result<()> {
    needs_mail(app)?;
    may_change_account(app, me).await?;
    let code = mail_codes::new_code(app, Purpose::Address, &me.email, client).await?;
    mail_codes::send(app, Purpose::Address, &me.email, &code, locale).await
}

pub async fn confirm(app: &App, me: &Actor, code: &str) -> FormResult<()> {
    may_change_account(app, me).await?;
    if code.trim().is_empty() {
        return Err(at("code", Error::invalid(mail_codes::WRONG)));
    }
    mail_codes::check(app, Purpose::Address, &me.email, code).await?;
    confirmed(app, &me.id).await?;
    mail_codes::forget(app, Purpose::Address, &me.email).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use acta_platform::mail::{Mailer, Outbox};
    use acta_platform::testdb;

    use super::*;

    #[tokio::test]
    async fn a_code_shows_whose_address_it_is() {
        testdb::with(async |mut app| {
            let me = testdb::seed_people(&app).await.member;
            assert!(send_code(&app, &me, None, AppLocale::De).await.is_err(), "no mail server");
            let outbox = Outbox::default();
            app.mail = Mailer::keeping(&outbox);
            send_code(&app, &me, None, AppLocale::De).await.unwrap();
            let (to, subject, _) = outbox.lock().unwrap().pop().unwrap();
            assert_eq!(to, "member@one.test");
            let code = subject.strip_suffix(" ist dein Code für Mails von ActaTempus").unwrap();
            for wrong in ["", "123"] {
                assert_eq!(confirm(&app, &me, wrong).await.unwrap_err().fields[0].0, "code");
            }
            assert!(!is_confirmed(&app, &me.id).await.unwrap());
            confirm(&app, &me, code).await.unwrap();
            assert!(is_confirmed(&app, &me.id).await.unwrap());
            assert!(confirm(&app, &me, code).await.is_err(), "a code works once");
        })
        .await;
    }
}
