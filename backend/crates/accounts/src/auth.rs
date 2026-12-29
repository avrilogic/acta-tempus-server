//! Passwords, sessions and the sign-in. Looking a session up is `platform::session`.

use acta_platform::db;
use acta_platform::events::UserEvent;
use acta_platform::notifications::tell_owner;
use acta_platform::session::{PROVIDER_MS, SESSION_DURATION_MS, Session, session_id_of};
use acta_platform::{Actor, App, Error, Kind, Result, counters, now_ms};
use acta_rules::i18n::Text;
use acta_rules::notifications::NotificationType;
use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};
use argon2::{Algorithm, Argon2, Params, Version};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::account_lock::ACCOUNT_LOCKED;
use crate::fields::{EMAIL_INVALID, Fields, FormResult, at, is_email};

// ── Rate limiting (per address, shared by all replicas) ─────────────────────

const MAX_FAILED_ATTEMPTS: i32 = 5;
const BLOCK_SEC: i64 = 15 * 60;
const TOO_MANY: Text = Text::new(
    "Zu viele Fehlversuche. Bitte 15 Minuten warten.",
    "Too many failed attempts. Please wait 15 minutes.",
);

/// So long a sign-in stands for a password that the account does not have.
const JUST_NOW_MS: i64 = 15 * 60 * 1000;
pub const SIGN_IN_AGAIN: Text = Text::new(
    "Dein Konto hat kein Passwort. Melde dich ab und neu an, dann geht es.",
    "Your account has no password. Sign out and in again, then it works.",
);

fn normalize(email: &str) -> String {
    email.trim().to_lowercase()
}

/// Hashed so no e-mail address ends up in the table.
fn rate_limit_key(email: &str) -> String {
    format!("acta:rl:login:{}", hex::encode(Sha256::digest(normalize(email).as_bytes())))
}

/// Whether the address may try again.
pub async fn check_rate_limit(app: &App, email: &str) -> Result<bool> {
    Ok(counters::read(&app.db, &rate_limit_key(email)).await? < MAX_FAILED_ATTEMPTS)
}

/// The window opens with the first failure and starts again at the limit, so
/// the fifth failure blocks for the full 15 minutes.
pub async fn record_failed_attempt(app: &App, email: &str) -> Result<()> {
    counters::bump(&app.db, &rate_limit_key(email), BLOCK_SEC, Some(MAX_FAILED_ATTEMPTS)).await?;
    Ok(())
}

pub async fn clear_login_attempts(app: &App, email: &str) -> Result<()> {
    counters::clear(&app.db, &rate_limit_key(email)).await
}

// ── Passwords ───────────────────────────────────────────────────────────────

/// One hash takes 64 MB and a good part of a second of one core: at most this
/// many at once, so a burst of sign-ins uses up neither.
static HASHING: Semaphore = Semaphore::const_new(4);

/// Attempts with an unknown address wait here and not before [`HASHING`]:
/// anybody can make them without end, and people who have an account must still
/// get in.
static UNKNOWN: Semaphore = Semaphore::const_new(1);

/// How long an attempt waits for its turn. The queue stays short, and nobody
/// looks at a form that never answers.
const TURN: Duration = Duration::from_secs(10);
const BUSY: Text = Text::new(
    "Gerade melden sich sehr viele an. Bitte in einer Minute noch einmal versuchen.",
    "Very many people are signing in right now. Please try again in a minute.",
);

/// Runs `work` on a thread that serves no requests.
async fn hashing<T: Send + 'static>(
    turns: &'static Semaphore,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T> {
    let turn = timeout(TURN, turns.acquire()).await;
    let _turn = turn.map_err(|_| Error::new(Kind::TooMany, BUSY))??;
    Ok(tokio::task::spawn_blocking(work).await?)
}

/// Argon2id with 64 MB, 3 passes and 4 lanes, as the old backend hashes.
pub async fn hash_password(password: &str) -> Result<String> {
    let password = password.to_owned();
    let hash = hashing(&HASHING, move || {
        let params = Params::new(64 * 1024, 3, 4, Some(32))?;
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        argon.hash_password(password.as_bytes()).map(|h| h.to_string())
    });
    hash.await?.map_err(|e: argon2::password_hash::Error| Error::fault(format!("password hash: {e}")))
}

/// The parameters come from the stored hash, so hashes of other settings (the
/// demo seed) pass too. What is no hash fits no password.
pub async fn verify_password(stored: &str, plain: &str) -> Result<bool> {
    verify(&HASHING, stored, plain).await
}

async fn verify(turns: &'static Semaphore, stored: &str, plain: &str) -> Result<bool> {
    let (stored, plain) = (stored.to_owned(), plain.to_owned());
    hashing(turns, move || {
        PasswordHash::new(&stored)
            .is_ok_and(|hash| Argon2::default().verify_password(plain.as_bytes(), &hash).is_ok())
    })
    .await
}

/// Sets the password of an existing account and ends its sessions in the same
/// transaction, so whoever holds a stolen cookie is out. `keep_session` is the
/// session (its stored id) that goes on: the current one when people change
/// their own password.
pub async fn set_password(
    app: &App,
    user_id: &str,
    password: &str,
    keep_session: Option<&str>,
) -> Result<()> {
    let hash = hash_password(password).await?;
    let mut tx = app.db.begin().await?;
    db::query("update users set password_hash = $2, updated_at = $3 where id = $1")
        .bind(user_id)
        .bind(hash)
        .bind(now_ms())
        .execute(&mut *tx)
        .await?;
    db::query("delete from sessions where user_id = $1 and id is distinct from $2")
        .bind(user_id)
        .bind(keep_session)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    app.events.publish(user_id, UserEvent::Session).await;
    tell_owner(app, user_id, NotificationType::AccountPassword, json!({})).await;
    Ok(())
}

// ── Sessions ────────────────────────────────────────────────────────────────

/// An open session; `token` goes into the cookie and nowhere else.
#[derive(Debug)]
pub struct NewSession {
    pub token: String,
    pub expires_at: i64,
}

/// Opens a session of the whole account; `None` when it is locked.
pub async fn create_session(app: &App, user_id: &str) -> Result<Option<NewSession>> {
    open(app, user_id, None, SESSION_DURATION_MS).await
}

/// Opens one that the provider of an organisation stands for: it opens this
/// organisation and nothing else, and is not renewed (specs/020 D2, FR-006).
pub async fn create_org_session(app: &App, user_id: &str, org_id: &str) -> Result<Option<NewSession>> {
    open(app, user_id, Some(org_id), PROVIDER_MS).await
}

/// The row lock makes a lock set at the same moment wait or win, so no session
/// slips past it and comes back to life after unlocking.
async fn open(app: &App, user_id: &str, only_org: Option<&str>, lasts_ms: i64) -> Result<Option<NewSession>> {
    let token = hex::encode(rand::random::<[u8; 32]>());
    let now = now_ms();
    let expires_at = now + lasts_ms;
    let done = db::query(
        "insert into sessions (id, user_id, expires_at, created_at, scope_org_id)
         select $2, id, $3, $4, $5 from users where id = $1 and disabled_at is null for share",
    )
    .bind(user_id)
    .bind(session_id_of(&token))
    .bind(expires_at)
    .bind(now)
    .bind(only_org)
    .execute(&app.db)
    .await?;
    Ok((done > 0).then_some(NewSession { token, expires_at }))
}

/// A session of the whole account has been to the provider of an organisation:
/// one that opens only that way is open in it now.
pub async fn prove(app: &App, session_id: &str, org_id: &str) -> Result<()> {
    db::query(
        "insert into session_proofs (session_id, org_id, until) values ($1, $2, $3)
         on conflict (session_id, org_id) do update set until = excluded.until",
    )
    .bind(session_id)
    .bind(org_id)
    .bind(now_ms() + PROVIDER_MS)
    .execute(&app.db)
    .await?;
    Ok(())
}

/// What the provider of an organisation has opened ends with it: a session of
/// its own, and the organisation in those of whole accounts.
pub(crate) async fn end_provider_sessions(tx: &mut db::Connection, org_id: &str) -> Result<()> {
    for sql in
        ["delete from sessions where scope_org_id = $1", "delete from session_proofs where org_id = $1"]
    {
        db::query(sql).bind(org_id).execute(&mut *tx).await?;
    }
    Ok(())
}

/// Whether it is still them, before something that opens or closes a door. An
/// account without a password must have signed in just now.
pub async fn confirm_again(app: &App, me: &Actor, session: &Session, password: &str) -> FormResult<()> {
    let hash: String = db::query_scalar("select password_hash from users where id = $1")
        .bind(&me.id)
        .fetch_one(&app.db)
        .await?;
    if hash.is_empty() {
        if now_ms() - session.created_at <= JUST_NOW_MS {
            return Ok(());
        }
        return Err(Error::conflict(SIGN_IN_AGAIN).into());
    }
    if !check_rate_limit(app, &me.email).await? {
        return Err(at("password", Error::new(Kind::TooMany, TOO_MANY)));
    }
    if password.is_empty() || !verify_password(&hash, password).await? {
        record_failed_attempt(app, &me.email).await?;
        return Err(at(
            "password",
            Error::invalid(Text::new("Das Passwort stimmt nicht.", "The password is wrong.")),
        ));
    }
    clear_login_attempts(app, &me.email).await?;
    Ok(())
}

/// Ends every session of an account.
pub(crate) async fn end_all_sessions(tx: &mut db::Connection, user_id: &str) -> Result<()> {
    db::query("delete from sessions where user_id = $1").bind(user_id).execute(tx).await?;
    Ok(())
}

/// Ends the session of a cookie.
pub async fn delete_session(app: &App, token: &str) -> Result<()> {
    end_session(app, &session_id_of(token)).await
}

pub async fn end_other_sessions(app: &App, user_id: &str, keep: &str) -> Result<()> {
    db::query("delete from sessions where user_id = $1 and id <> $2")
        .bind(user_id)
        .bind(keep)
        .execute(&app.db)
        .await?;
    app.events.publish(user_id, UserEvent::Session).await;
    Ok(())
}

/// The same by its stored id.
pub async fn end_session(app: &App, id: &str) -> Result<()> {
    let user: Option<String> = db::query_scalar("delete from sessions where id = $1 returning user_id")
        .bind(id)
        .fetch_optional(&app.db)
        .await?;
    if let Some(user_id) = user {
        app.events.publish(&user_id, UserEvent::Session).await;
    }
    Ok(())
}

/// A hash with the parameters of [`hash_password`] that fits no password.
const NOBODY: &str =
    "$argon2id$v=19$m=65536,t=3,p=4$AAAAAAAAAAAAAAAAAAAAAA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

/// The sign-in form (`routes/login`); returns the account's id and the session.
pub async fn sign_in(app: &App, email: &str, password: &str) -> FormResult<(String, NewSession)> {
    // Stored in lower case; the old backend compared as typed.
    let email = &email.trim().to_lowercase();
    let mut fields = Fields::default();
    fields.check(is_email(email), "email", EMAIL_INVALID);
    fields.check(
        !password.is_empty(),
        "password",
        Text::new("Passwort ist erforderlich", "Password is required"),
    );
    fields.finish()?;

    if !check_rate_limit(app, email).await? {
        let error = Error::new(Kind::TooMany, TOO_MANY);
        return Err(at("password", error));
    }
    let account: Option<(String, String)> =
        db::query_as("select id, password_hash from users where email = $1")
            .bind(email)
            .fetch_optional(&app.db)
            .await?;
    // An unknown address costs the same time as a wrong password, so the time
    // of the answer does not tell who has an account.
    let checked = match account {
        Some((user_id, hash)) => verify_password(&hash, password).await?.then_some(user_id),
        None => {
            verify(&UNKNOWN, NOBODY, password).await?;
            None
        }
    };
    let Some(user_id) = checked else {
        record_failed_attempt(app, email).await?;
        return Err(at(
            "password",
            Error::invalid(Text::new("Ungültige Anmeldedaten.", "Invalid credentials.")),
        ));
    };
    clear_login_attempts(app, email).await?;
    // Said only after the right password: nobody else learns that it is locked.
    let session = create_session(app, &user_id).await?;
    let session = session.ok_or_else(|| at("password", Error::forbidden(ACCOUNT_LOCKED)))?;
    Ok((user_id, session))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by `@node-rs/argon2`, as the old backend hashes and as the demo seed does.
    const OLD: [&str; 2] = [
        "$argon2id$v=19$m=65536,t=3,p=4$91sgn899lw6KfNHv90YUaw$QW/8joOlQDZIRemk8usw+wo8k8ZifbskO0kcrtwHCYY",
        "$argon2id$v=19$m=19456,t=2,p=1$rx1D4xQlAjiM1dh2r1Vkhg$qxQQ+PPSZFD5Uo13UB7kDVE1oFAFQm4gAsFCUjaQSxk",
    ];

    /// Whoever floods the form with addresses nobody has holds up themselves only.
    #[tokio::test(start_paused = true)]
    async fn unknown_addresses_do_not_block_the_others() {
        let _flood = UNKNOWN.acquire().await.unwrap();
        assert_eq!(verify(&UNKNOWN, NOBODY, "x").await.unwrap_err().kind(), Some(Kind::TooMany));
        assert!(verify_password(OLD[1], "password123").await.is_ok());
    }

    #[tokio::test]
    async fn hashes_of_both_backends_pass() {
        let hash = hash_password("password123").await.unwrap();
        assert!(hash.starts_with("$argon2id$v=19$m=65536,t=3,p=4$"), "{hash}");
        for (stored, plain, fits) in [
            (hash.as_str(), "password123", true),
            (hash.as_str(), "password124", false),
            (OLD[0], "password123", true),
            (OLD[1], "password123", true),
            (OLD[1], "password124", false),
            ("-", "-", false),
            ("", "", false),
        ] {
            assert_eq!(verify_password(stored, plain).await.unwrap(), fits, "{stored}");
        }
    }
}
