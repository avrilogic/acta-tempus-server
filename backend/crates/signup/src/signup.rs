//! An account of one's own, from the sign-up page.

use acta_accounts::auth::{self, NewSession};
use acta_accounts::fields::{EMAIL_INVALID, Fields, FormResult, at, is_email, length};
use acta_accounts::invites;
use acta_accounts::new_account::{NewAccount, insert_account};
use acta_accounts::org::slugify;
use acta_entries::default_activities::seed_default_activities;
use acta_platform::db::{self, Connection};
use acta_platform::ids::new_id;
use acta_platform::platform_settings::{Registration, get_platform_settings};
use acta_platform::session::load_actor;
use acta_platform::{App, Error, Kind, Result, now_ms};
use acta_rules::address::is_reserved;

const FAILED: &str = "Registrierung fehlgeschlagen. Bitte erneut versuchen.";

pub struct SignUp<'a> {
    pub first_name: &'a str,
    pub last_name: &'a str,
    pub email: &'a str,
    pub password: &'a str,
    pub invite_token: Option<&'a str>,
}

pub async fn by_invitation_only(app: &App) -> Result<bool> {
    Ok(get_platform_settings(app).await?.registration == Registration::Invite)
}

/// Makes the account and opens its session.
pub async fn sign_up(app: &App, input: &SignUp<'_>) -> FormResult<Option<NewSession>> {
    let email = input.email.trim().to_lowercase();
    let (first_name, last_name) = (input.first_name.trim(), input.last_name.trim());
    let mut fields = Fields::default();
    fields.check(!first_name.is_empty(), "firstName", "Vorname ist erforderlich");
    fields.check(!last_name.is_empty(), "lastName", "Nachname ist erforderlich");
    fields.check(is_email(&email), "email", EMAIL_INVALID);
    fields.check(length(input.password) >= 8, "password", "Mindestens 8 Zeichen");
    fields.finish()?;

    let refuse = |kind, message: &str| at("email", Error::new(kind, message));
    // A dead invitation must not silently turn into a sign-up of one's own.
    let invite = match input.invite_token {
        None => None,
        Some(token) => match invites::find_invite(app, token).await? {
            Some(found)
                if !found.is_personal() && found.invite.status() == invites::InviteStatus::Pending =>
            {
                Some(found.invite)
            }
            _ => return Err(refuse(Kind::Conflict, "Die Einladung ist nicht mehr gültig.")),
        },
    };
    match &invite {
        None if by_invitation_only(app).await? => {
            return Err(refuse(Kind::Forbidden, "Registrierung nur mit Einladung möglich."));
        }
        Some(invite) if invite.email.as_ref().is_some_and(|to| *to != email) => {
            return Err(refuse(Kind::Invalid, "Die Einladung gilt für eine andere E-Mail-Adresse."));
        }
        _ => {}
    }

    // Whether an address has an account can only be asked five times.
    if !auth::check_rate_limit(app, &email).await? {
        return Err(refuse(Kind::TooMany, "Zu viele Versuche. Bitte 15 Minuten warten."));
    }
    let taken: bool = db::query_scalar("select exists (select 1 from users where email = $1)")
        .bind(&email)
        .fetch_one(&app.db)
        .await?;
    if taken {
        auth::record_failed_attempt(app, &email).await?;
        return Err(refuse(Kind::Invalid, "Diese E-Mail ist bereits registriert."));
    }

    let password_hash = auth::hash_password(input.password).await?;
    let account = NewAccount {
        email: &email,
        first_name,
        last_name,
        password_hash: &password_hash,
        ..Default::default()
    };
    let made = match &invite {
        None => create_solo_account(app, account).await,
        Some(_) => create_invited_account(app, account).await,
    };
    let user_id =
        made.map_err(|e| if e.is_unique_violation() { refuse(Kind::Invalid, FAILED) } else { e.into() })?;

    auth::clear_login_attempts(app, &email).await?;
    let session = auth::create_session(app, &user_id).await?;
    if let Some(invite) = &invite {
        // Fails only if the link was used up meanwhile: the account then has no
        // organisation, and its page says how to join one.
        if let Some(me) = load_actor(&app.db, &user_id).await? {
            let _ = invites::accept_invite(app, &invite.token, &me).await?;
        }
    } else {
        invites::notify_pending_invites(app, &user_id, &email).await?;
    }
    Ok(session)
}

/// An account with a personal organisation and its first activities.
async fn create_solo_account(app: &App, account: NewAccount<'_>) -> Result<String> {
    let name = format!("{} {}", account.first_name, account.last_name);
    let org_id = new_id("org-personal");
    let base = base_of(&account);
    // One transaction: a failure must not leave an organisation without its owner.
    let mut tx = app.db.begin().await?;
    let mut slug = slugify(&base);
    if is_reserved(&slug) {
        slug.push_str("-1");
    }
    let slug = free_name(&mut tx, "select 1 from organizations where slug = $1", &slug, '-').await?;
    let username = username(&mut tx, &base).await?;
    db::query(
        "insert into organizations (id, name, slug, kind, created_at) values ($1, $2, $3, 'personal', $4)",
    )
    .bind(&org_id)
    .bind(name)
    .bind(slug)
    .bind(now_ms())
    .execute(&mut *tx)
    .await?;
    let account = NewAccount { username: &username, solo: true, org_id: Some(&org_id), ..account };
    let user_id = insert_account(&mut tx, &account).await?;
    db::query("insert into memberships (user_id, org_id, role, created_at) values ($1, $2, 'solo', $3)")
        .bind(&user_id)
        .bind(&org_id)
        .bind(now_ms())
        .execute(&mut *tx)
        .await?;
    seed_default_activities(&mut tx, &org_id, Some(&user_id)).await?;
    tx.commit().await?;
    Ok(user_id)
}

/// An account without a personal organisation: the invitation adds the
/// membership right after (docu/feat/collaboration I4).
async fn create_invited_account(app: &App, account: NewAccount<'_>) -> Result<String> {
    let mut tx = app.db.begin().await?;
    let username = username(&mut tx, &base_of(&account)).await?;
    // Joining a team is no reason for the setup of an owner.
    let account = NewAccount { username: &username, onboarding_completed_at: Some(now_ms()), ..account };
    let user_id = insert_account(&mut tx, &account).await?;
    tx.commit().await?;
    Ok(user_id)
}

fn base_of(account: &NewAccount<'_>) -> String {
    match account.email.split('@').next() {
        Some(local) if !local.is_empty() => local.to_owned(),
        _ => format!("{}-{}", account.first_name, account.last_name),
    }
}

async fn username(tx: &mut Connection, base: &str) -> Result<String> {
    let mut wanted = slugify(base).replace('-', "_");
    wanted.truncate(32);
    free_name(tx, "select 1 from users where username = $1", &wanted, '_').await
}

/// `wanted`, or with a random ending when it is taken.
async fn free_name(tx: &mut Connection, taken: &'static str, wanted: &str, joint: char) -> Result<String> {
    let mut candidate = wanted.to_owned();
    for _ in 0..10 {
        if db::query_scalar::<i32>(taken).bind(&candidate).fetch_optional(&mut *tx).await?.is_none() {
            return Ok(candidate);
        }
        candidate = format!("{wanted}{joint}{}", hex::encode(rand::random::<[u8; 3]>()));
    }
    Ok(new_id(wanted))
}

#[cfg(test)]
mod tests {
    use acta_accounts::memberships::get_membership;
    use acta_platform::testdb;

    use super::*;

    fn person<'a>(email: &'a str, invite_token: Option<&'a str>) -> SignUp<'a> {
        SignUp { first_name: " Ada ", last_name: "Muster", email, password: "password123", invite_token }
    }

    async fn id_of(app: &App, email: &str) -> String {
        db::query_scalar("select id from users where email = $1")
            .bind(email)
            .fetch_one(&app.db)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn an_owner_gets_an_organisation_with_activities() {
        testdb::with(async |app| {
            let session = sign_up(&app, &person("Ada.M@Example.com", None)).await.unwrap();
            assert!(session.is_some());
            let id = id_of(&app, "ada.m@example.com").await;
            let me = load_actor(&app.db, &id).await.unwrap().unwrap();
            assert_eq!((me.username.as_str(), me.first_name.as_str(), me.solo), ("ada_m", "Ada", true));
            let names: Vec<String> =
                db::query_scalar("select name from activities where org_id = $1 order by id")
                    .bind(&me.org_id)
                    .fetch_all(&app.db)
                    .await
                    .unwrap();
            assert_eq!(names, ["Entwicklung", "Meeting", "Planung", "Dokumentation", "Support"]);

            // The same address again, however it is written; then another person of that name.
            let again = sign_up(&app, &person("ada.m@example.COM", None)).await.err().unwrap();
            assert_eq!(again.fields, [("email", "Diese E-Mail ist bereits registriert.".to_owned())]);
            sign_up(&app, &person("ada.m@example.org", None)).await.unwrap();
            let other = load_actor(&app.db, &id_of(&app, "ada.m@example.org").await).await.unwrap().unwrap();
            assert!(other.username.starts_with("ada_m_"), "{}", other.username);
        })
        .await;
    }

    #[tokio::test]
    async fn an_invitation_joins_its_organisation_once() {
        testdb::with(async |app| {
            let p = testdb::seed_people(&app).await;
            let link = invites::NewLink {
                role: acta_rules::permissions::Role::Member,
                label: "",
                expires_in_days: None,
                max_uses: Some(1),
            };
            let link = invites::create_join_link(&app, &p.org_id, &link, &p.admin.id).await.unwrap();
            sign_up(&app, &person("ada@example.com", Some(&link.token))).await.unwrap();
            let id = id_of(&app, "ada@example.com").await;
            assert!(get_membership(&app, &id, &p.org_id).await.unwrap().is_some());
            let me = load_actor(&app.db, &id).await.unwrap().unwrap();
            assert_eq!(me.org_id.as_deref(), Some(p.org_id.as_str()));

            let late = sign_up(&app, &person("bea@example.com", Some(&link.token))).await.err().unwrap();
            assert_eq!(late.error.kind(), Some(Kind::Conflict));
            assert_eq!(late.fields[0].1, "Die Einladung ist nicht mehr gültig.");
        })
        .await;
    }
}
