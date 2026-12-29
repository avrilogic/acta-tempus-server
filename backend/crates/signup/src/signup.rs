//! An account of one's own, from the sign-up page.

use acta_accounts::arrivals;
use acta_accounts::auth::{self, NewSession};
use acta_accounts::fields::{EMAIL_INVALID, Fields, FormResult, at, is_email, length};
use acta_accounts::invites::{self, InviteStatus, JoinState};
use acta_accounts::mail_codes::{self, Purpose};
use acta_accounts::memberships::{add_membership, may_switch_to};
use acta_accounts::new_account::{NewAccount, insert_account};
use acta_accounts::org::{self, NewTeam, slug_taken, slugify};
use acta_entries::default_activities::seed_default_activities;
use acta_platform::db::{self, Connection};
use acta_platform::events::UserEvent;
use acta_platform::ids::new_id;
use acta_platform::platform_settings::{Registration, get_platform_settings};
use acta_platform::session::load_actor;
use acta_platform::{Actor, App, Error, Kind, Result, counters, now_ms};
use acta_rules::address::{is_reserved, to_slug};
use acta_rules::i18n::{AppLocale, Text};
use acta_rules::permissions::Role;

const FAILED: Text = Text::new(
    "Registrierung fehlgeschlagen. Bitte erneut versuchen.",
    "Signing up failed. Please try again.",
);
const ORGS_PER_DAY: i32 = 3;

#[derive(Clone, Copy)]
pub struct SignUp<'a> {
    pub first_name: &'a str,
    pub last_name: &'a str,
    pub email: &'a str,
    pub password: &'a str,
    pub invite_token: Option<&'a str>,
    /// Sign up a team; empty = for one person. Does not go with an invitation.
    pub org_name: &'a str,
    /// Empty = made from the name.
    pub org_slug: &'a str,
    /// From the mail; empty = send one.
    pub code: &'a str,
    /// The token of somebody who came back from a provider: no password.
    pub arrival: Option<&'a str>,
}

/// Where the sign-up comes from.
#[derive(Clone, Copy, Debug, Default)]
pub struct From<'a> {
    pub client: Option<&'a str>,
    /// Of the mail.
    pub locale: Option<AppLocale>,
}

#[derive(Debug)]
pub enum SignedUp {
    /// Nothing is made yet: the address has to be confirmed first.
    CodeSent,
    /// `None`: locked in the same moment.
    Done(Option<NewSession>),
}

pub async fn by_invitation_only(app: &App) -> Result<bool> {
    Ok(get_platform_settings(app).await?.registration == Registration::Invite)
}

/// Makes the account and opens its session. Where mail can be sent, the first
/// call without a code sends one and keeps nothing (specs/023 FR-012).
pub async fn sign_up(app: &App, input: &SignUp<'_>, from: From<'_>) -> FormResult<SignedUp> {
    let email = input.email.trim().to_lowercase();
    let (first_name, last_name) = (input.first_name.trim(), input.last_name.trim());
    let mut fields = Fields::default();
    fields.check(
        !first_name.is_empty(),
        "firstName",
        Text::new("Vorname ist erforderlich", "First name is required"),
    );
    fields.check(
        !last_name.is_empty(),
        "lastName",
        Text::new("Nachname ist erforderlich", "Last name is required"),
    );
    fields.check(is_email(&email), "email", EMAIL_INVALID);
    fields.check(
        input.arrival.is_some() || length(input.password) >= 8,
        "password",
        Text::new("Mindestens 8 Zeichen", "At least 8 characters"),
    );
    fields.finish()?;
    let arrival = match input.arrival {
        Some(token) => Some((token, arrivals::waiting(app, token).await?.ok_or_else(arrivals::gone)?)),
        None => None,
    };
    // Their organisation lets them in, whatever else the platform and an invitation say.
    let into_org = arrival.as_ref().filter(|(_, a)| a.org_id.is_some()).map(|(_, a)| a);
    let invite_token = input.invite_token.filter(|_| into_org.is_none());
    let team = match input.org_name.trim() {
        "" => None,
        _ if invite_token.is_some() || into_org.is_some() => None,
        name => Some(NewTeam::check(name, input.org_slug, ["orgName", "orgSlug"])?),
    };

    let refuse = |kind, message: Text| at("email", Error::new(kind, message));
    // A dead invitation must not silently turn into a sign-up of one's own.
    let invite = match invite_token {
        None => None,
        Some(token) => match invites::find_invite(app, token).await? {
            Some(found) => match invites::join_state(app, &found, None).await? {
                JoinState::Invite(InviteStatus::Pending) => Some(found.invite),
                JoinState::Full => {
                    return Err(refuse(
                        Kind::Conflict,
                        Text::new(
                            "In dieser Organisation sind alle Plätze belegt.",
                            "All seats of this organisation are taken.",
                        ),
                    ));
                }
                _ => {
                    return Err(refuse(
                        Kind::Conflict,
                        Text::new(
                            "Die Einladung ist nicht mehr gültig.",
                            "The invitation is no longer valid.",
                        ),
                    ));
                }
            },
            None => {
                return Err(refuse(
                    Kind::Conflict,
                    Text::new("Die Einladung ist nicht mehr gültig.", "The invitation is no longer valid."),
                ));
            }
        },
    };
    if let Some(arrival) = into_org {
        arrivals::assert_room(app, arrival, &email, app.mail.is_set_up())
            .await
            .map_err(|e| at("email", e))?;
    }
    match &invite {
        _ if into_org.is_some() => {}
        None if by_invitation_only(app).await? => {
            return Err(refuse(
                Kind::Forbidden,
                Text::new("Registrierung nur mit Einladung möglich.", "Signing up needs an invitation."),
            ));
        }
        Some(invite) if invite.email.as_ref().is_some_and(|to| *to != email) => {
            return Err(refuse(
                Kind::Invalid,
                Text::new(
                    "Die Einladung gilt für eine andere E-Mail-Adresse.",
                    "The invitation is for another e-mail address.",
                ),
            ));
        }
        _ => {}
    }

    // Whether an address has an account can only be asked five times.
    if !auth::check_rate_limit(app, &email).await? {
        return Err(refuse(
            Kind::TooMany,
            Text::new(
                "Zu viele Versuche. Bitte 15 Minuten warten.",
                "Too many attempts. Please wait 15 minutes.",
            ),
        ));
    }
    let taken: bool = db::query_scalar("select exists (select 1 from users where email = $1)")
        .bind(&email)
        .fetch_one(&app.db)
        .await?;
    if taken {
        auth::record_failed_attempt(app, &email).await?;
        return Err(refuse(
            Kind::Invalid,
            Text::new("Diese E-Mail ist bereits registriert.", "This e-mail is registered already."),
        ));
    }
    if let Some(team) = &team
        && org::is_taken(app, team.slug()).await?
    {
        return Err(at("orgSlug", Error::invalid(org::SLUG_TAKEN)));
    }

    let confirmed = arrival.as_ref().is_some_and(|(_, a)| a.vouches_for(&email));
    if app.mail.is_set_up() && !confirmed {
        if input.code.trim().is_empty() {
            let code = mail_codes::new_code(app, Purpose::SignUp, &email, from.client).await;
            let code = code.map_err(|e| at("email", e))?;
            let locale = from.locale.unwrap_or(AppLocale::De);
            let sent = mail_codes::send(app, Purpose::SignUp, &email, &code, locale).await;
            sent.map_err(|e| at("email", e))?;
            return Ok(SignedUp::CodeSent);
        }
        mail_codes::check(app, Purpose::SignUp, &email, input.code).await?;
    }

    // Used up before the account is made: two at once must not make two.
    let arrival = match arrival {
        Some((token, _)) => Some(arrivals::take(app, token).await?),
        None => None,
    };
    let password_hash = match &arrival {
        // Opened by the provider; the profile can set one.
        Some(_) => String::new(),
        None => auth::hash_password(input.password).await?,
    };
    let account = NewAccount {
        email: &email,
        first_name,
        last_name,
        password_hash: &password_hash,
        // With the code of a mail, or by the word of the provider.
        email_confirmed: app.mail.is_set_up() || confirmed,
        ..Default::default()
    };
    let into_org = arrival.as_ref().is_some_and(|a| a.org_id.is_some());
    let user_id = if let Some(team) = &team {
        create_team_account(app, account, team).await?
    } else {
        let made = match &invite {
            None if !into_org => create_solo_account(app, account).await,
            _ => create_invited_account(app, account).await,
        };
        made.map_err(|e| if e.is_unique_violation() { refuse(Kind::Invalid, FAILED) } else { e.into() })?
    };

    auth::clear_login_attempts(app, &email).await?;
    mail_codes::forget(app, Purpose::SignUp, &email).await?;
    let session = match &arrival {
        // Without mail, nobody has shown that the address is theirs.
        Some(arrival) => arrivals::settle(app, arrival, &user_id, app.mail.is_set_up()).await?,
        None => auth::create_session(app, &user_id).await?,
    };
    if let Some(invite) = &invite {
        // Fails only if the link was used up or the last seat taken meanwhile: the
        // account then has no organisation, and its page says how to join one.
        if let Some(me) = load_actor(&app.db, &user_id).await? {
            let _ = invites::accept_invite(app, &invite.token, &me).await?;
        }
    } else {
        invites::notify_pending_invites(app, &user_id, &email).await?;
    }
    Ok(SignedUp::Done(session))
}

/// An account with its team organisation, whose org admin it is.
async fn create_team_account(app: &App, account: NewAccount<'_>, team: &NewTeam) -> FormResult<String> {
    let mut tx = app.db.begin().await?;
    let org_id = team.insert(&mut tx).await.map_err(|e| slug_taken("orgSlug", e))?;
    let username = username(&mut tx, &base_of(&account)).await?;
    let account = NewAccount { username: &username, org_id: Some(&org_id), ..account };
    let user_id = insert_account(&mut tx, &account).await;
    let user_id = user_id
        .map_err(|e| if e.is_unique_violation() { at("email", Error::invalid(FAILED)) } else { e.into() })?;
    add_membership(&mut tx, &user_id, &org_id, Role::Orgadmin, true).await?;
    seed_default_activities(&mut tx, &org_id, Some(&user_id)).await?;
    tx.commit().await?;
    Ok(user_id)
}

/// An address for an organisation and why it cannot be had, if so. Without
/// `slug` a free one is proposed from the name.
pub async fn check_address(app: &App, name: &str, slug: &str) -> Result<(String, Option<Text>)> {
    let slug = slug.trim().to_lowercase();
    if !slug.is_empty() {
        let problem = match org::slug_problem(&slug) {
            Some(problem) => Some(problem),
            None => org::is_taken(app, &slug).await?.then_some(org::SLUG_TAKEN),
        };
        return Ok((slug, problem));
    }
    let wanted = to_slug(name);
    if wanted.is_empty() {
        return Ok((wanted, None));
    }
    let stem = wanted.get(..45).unwrap_or(&wanted).trim_end_matches('-');
    for n in 1..=20 {
        let slug = if n == 1 { wanted.clone() } else { format!("{stem}-{n}") };
        // A single letter becomes an address only with something behind it.
        if org::slug_problem(&slug).is_none() && !org::is_taken(app, &slug).await? {
            return Ok((slug, None));
        }
    }
    Ok((wanted, Some(org::SLUG_TAKEN)))
}

/// A further team organisation for somebody who has an account; it is open
/// afterwards. Returns its id.
pub async fn create_organization(app: &App, actor: &Actor, name: &str, slug: &str) -> FormResult<String> {
    if by_invitation_only(app).await? && !actor.is_superadmin {
        return Err(Error::forbidden(Text::new(
            "Organisationen legt hier nur ein Superadmin an.",
            "Only a superadmin creates organisations here.",
        ))
        .into());
    }
    let team = NewTeam::check(name, slug, ["orgName", "orgSlug"])?;
    // Before anything is counted or made.
    may_switch_to(app, &actor.id, "").await?;
    let count = counters::bump(&app.db, &format!("acta:rl:orgs:{}", actor.id), 24 * 60 * 60, None).await?;
    if count > ORGS_PER_DAY && !actor.is_superadmin {
        let message = Text::new(
            "Du hast heute schon mehrere Organisationen angelegt. Bitte versuche es morgen wieder.",
            "You have created several organisations today already. Please try again tomorrow.",
        );
        return Err(Error::new(Kind::TooMany, message).into());
    }
    let mut tx = app.db.begin().await?;
    let org_id = team.insert(&mut tx).await.map_err(|e| slug_taken("orgSlug", e))?;
    add_membership(&mut tx, &actor.id, &org_id, Role::Orgadmin, true).await?;
    seed_default_activities(&mut tx, &org_id, Some(&actor.id)).await?;
    tx.commit().await?;
    app.events.publish(&actor.id, UserEvent::Org).await;
    Ok(org_id)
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
    use std::sync::Arc;

    use acta_accounts::arrivals::Wish;
    use acta_platform::config::Oidc;
    use acta_platform::mail::{Mailer, Outbox};
    use acta_platform::session::validate_session;
    use acta_platform::{seal, testdb};
    use idp_kit::testing::{Switches, TestProvider};

    use super::*;

    fn person<'a>(email: &'a str, invite_token: Option<&'a str>) -> SignUp<'a> {
        SignUp {
            first_name: " Ada ",
            last_name: "Muster",
            email,
            password: "password123",
            invite_token,
            org_name: "",
            org_slug: "",
            code: "",
            arrival: None,
        }
    }

    async fn sign_up(app: &App, input: &SignUp<'_>) -> FormResult<SignedUp> {
        super::sign_up(app, input, From::default()).await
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
            assert!(matches!(session, SignedUp::Done(Some(_))));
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
            assert_eq!(
                (again.fields[0].0, &*again.fields[0].1.de),
                ("email", "Diese E-Mail ist bereits registriert.")
            );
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
            assert_eq!(late.fields[0].1.de, "Die Einladung ist nicht mehr gültig.");
        })
        .await;
    }

    #[tokio::test]
    async fn a_team_signs_itself_up() {
        testdb::with(async |app| {
            testdb::seed_people(&app).await;
            let team = |email, org_name, org_slug| SignUp { org_name, org_slug, ..person(email, None) };
            sign_up(&app, &team("ada@example.com", "Müller & Söhne", "")).await.unwrap();
            let me = load_actor(&app.db, &id_of(&app, "ada@example.com").await).await.unwrap().unwrap();
            assert_eq!((me.role, me.solo), (Role::Orgadmin, false));
            let org = org::get_organization(&app, me.org().unwrap()).await.unwrap().unwrap();
            assert_eq!((org.name.as_str(), org.slug.as_str()), ("Müller & Söhne", "mueller-soehne"));
            let activities: i64 = db::query_scalar("select count(*) from activities where org_id = $1")
                .bind(&org.id)
                .fetch_one(&app.db)
                .await
                .unwrap();
            assert_eq!(activities, 5);

            // A taken address stops it before there is an account.
            let taken =
                sign_up(&app, &team("bea@example.com", "Andere", "mueller-soehne")).await.unwrap_err();
            assert_eq!(taken.fields, [("orgSlug", org::SLUG_TAKEN.to_owned())]);
            assert_eq!(check_address(&app, "Müller & Söhne", "").await.unwrap().0, "mueller-soehne-2");
            let asked = check_address(&app, "", "Mueller-Soehne").await.unwrap();
            assert_eq!(asked, ("mueller-soehne".to_owned(), Some(org::SLUG_TAKEN)));
            assert_eq!(check_address(&app, "東京", "").await.unwrap(), (String::new(), None));

            // A further one opens; the timer of another one holds it back.
            let second = create_organization(&app, &me, "Müller Bau", "").await.unwrap();
            let me = load_actor(&app.db, &me.id).await.unwrap().unwrap();
            assert_eq!((me.org().unwrap(), me.role), (second.as_str(), Role::Orgadmin));
            create_organization(&app, &me, "Müller Bau 2", "").await.unwrap();
            create_organization(&app, &me, "Müller Bau 3", "").await.unwrap();
            let fourth = create_organization(&app, &me, "Müller Bau 4", "").await.unwrap_err();
            assert_eq!(fourth.error.kind(), Some(Kind::TooMany));
        })
        .await;
    }

    #[tokio::test]
    async fn with_mail_the_address_is_confirmed_first() {
        testdb::with(async |mut app| {
            let outbox = Outbox::default();
            app.mail = Mailer::keeping(&outbox);
            let ada = person("ada@example.com", None);
            let first = sign_up(&app, &ada).await.unwrap();
            assert!(matches!(first, SignedUp::CodeSent));
            let accounts = async || -> i64 {
                db::query_scalar("select count(*) from users").fetch_one(&app.db).await.unwrap()
            };
            assert_eq!(accounts().await, 0);

            let (to, subject, _) = outbox.lock().unwrap().pop().unwrap();
            assert_eq!(to, "ada@example.com");
            // "1234 5678 ist dein Code …"
            let code = subject.split(" ist").next().unwrap().to_owned();
            let wrong = if code.starts_with('0') { "1111 1111" } else { "0000 0000" };
            let refused = sign_up(&app, &SignUp { code: wrong, ..ada }).await.unwrap_err();
            assert_eq!(refused.fields[0].0, "code");
            let done = sign_up(&app, &SignUp { code: &code, ..ada }).await.unwrap();
            assert!(matches!(done, SignedUp::Done(Some(_))) && accounts().await == 1);
            let id = id_of(&app, "ada@example.com").await;
            assert!(acta_accounts::address::is_confirmed(&app, &id).await.unwrap());

            // Five tries, then even the right one is of no use.
            let bea = person("bea@example.com", None);
            sign_up(&app, &bea).await.unwrap();
            let (_, subject, _) = outbox.lock().unwrap().pop().unwrap();
            let code = subject.split(" ist").next().unwrap().to_owned();
            for _ in 0..5 {
                assert!(sign_up(&app, &SignUp { code: "1", ..bea }).await.is_err());
            }
            assert!(sign_up(&app, &SignUp { code: &code, ..bea }).await.is_err());
        })
        .await;
    }

    #[tokio::test]
    async fn who_comes_from_a_provider_needs_no_password() {
        testdb::with(async |mut app| {
            let there = TestProvider::start().await;
            let settings = there.settings("");
            let mut config = (*app.config).clone();
            config.origin = "https://zeit.test".into();
            config.secret_key = Some("k".repeat(32).into());
            config.oidc = Some(Oidc {
                issuer: settings.issuer.clone(),
                client_id: settings.client_id.clone(),
                client_secret: settings.client_secret.reveal().into(),
                label: "Konto".into(),
            });
            let secret = settings.client_secret.reveal();
            let sealed = seal::seal(config.secret_key.as_ref().unwrap(), "org-one", secret).unwrap();
            app.config = Arc::new(config);
            let outbox = Outbox::default();
            app.mail = Mailer::keeping(&outbox);
            let p = testdb::seed_people(&app).await;

            let arrive = async |app: &App, slug: &str| {
                let begun = arrivals::begin(app, None, slug, Wish::SignIn, "/").await.unwrap();
                let query = there.visit(&begun.0).await;
                let at = (!slug.is_empty()).then_some("org-one");
                let landing = arrivals::arrive(app, None, &begun.1, at, &query).await.unwrap();
                landing.arrival.unwrap()
            };
            // The installation trusts its own: no code for their address.
            let token = arrive(&app, "").await;
            let ada = SignUp { password: "", arrival: Some(&token), ..person("ada@example.org", None) };
            let done = sign_up(&app, &ada).await.unwrap();
            assert!(matches!(done, SignedUp::Done(Some(_))) && outbox.lock().unwrap().is_empty());
            assert!(sign_up(&app, &ada).await.is_err(), "once");
            let me = load_actor(&app.db, &id_of(&app, "ada@example.org").await).await.unwrap().unwrap();
            assert!(me.solo);

            // An organisation vouches for nobody: a code, then a seat in it, though
            // the platform takes nobody without an invitation.
            db::query(
                "insert into org_providers (org_id, label, issuer, client_id, client_secret, tested_at, enabled, updated_at)
                 values ('org-one', 'Entra', $1, $2, $3, 1, true, 1)",
            )
            .bind(&settings.issuer)
            .bind(&settings.client_id)
            .bind(&sealed)
            .execute(&app.db)
            .await
            .unwrap();
            db::query("insert into platform_settings (key, value, updated_at) values ('registration', '\"invite\"', 1)")
                .execute(&app.db)
                .await
                .unwrap();
            let token = arrive(&app, "erste").await;
            let bea = SignUp { arrival: Some(&token), ..person("bea@example.org", None) };
            db::query("update organizations set seats = 2").execute(&app.db).await.unwrap();
            let full = sign_up(&app, &bea).await.unwrap_err();
            assert_eq!(full.error.kind(), Some(Kind::Conflict));
            db::query("update organizations set seats = 3").execute(&app.db).await.unwrap();
            assert!(matches!(sign_up(&app, &bea).await.unwrap(), SignedUp::CodeSent));
            let (_, subject, _) = outbox.lock().unwrap().pop().unwrap();
            let code = subject.split(" ist").next().unwrap().to_owned();
            let SignedUp::Done(Some(session)) = sign_up(&app, &SignUp { code: &code, ..bea }).await.unwrap()
            else {
                panic!("no session")
            };
            let (me, _) = validate_session(&app.db, &session.token).await.unwrap().unwrap();
            assert_eq!((me.only_org.as_ref(), me.role), (Some(&p.org_id), Role::Member));

            // Without mail, whoever types the address of an invited org admin is a member.
            app.mail = Mailer::default();
            db::query("update organizations set seats = 9").execute(&app.db).await.unwrap();
            let role = Some(Role::Orgadmin);
            acta_accounts::people::invite_member(&app, &p.admin, "cleo@example.org", role).await.unwrap();
            let claims = serde_json::json!({ "sub": "s-cleo" }).as_object().unwrap().clone();
            there.set(Switches { claims, ..Switches::default() });
            let token = arrive(&app, "erste").await;
            let cleo = SignUp { arrival: Some(&token), ..person("cleo@example.org", None) };
            assert!(matches!(sign_up(&app, &cleo).await.unwrap(), SignedUp::Done(Some(_))));
            let me = load_actor(&app.db, &id_of(&app, "cleo@example.org").await).await.unwrap().unwrap();
            assert_eq!((me.org_id.as_ref(), me.role), (Some(&p.org_id), Role::Member));
        })
        .await;
    }
}
