//! The trip to a provider and back (specs/020). [`begin`] keeps what the way back
//! needs and sends the browser away, [`arrive`] says where it goes on. Somebody
//! whom nobody knows yet becomes an [`Arrival`]: they connect an account that
//! they have, or sign up. An address never finds an account by itself.

use std::time::Duration;

use acta_platform::events::UserEvent;
use acta_platform::notifications::tell_owner;
use acta_platform::platform_settings::get_platform_settings;
use acta_platform::session::{Session, load_actor};
use acta_platform::{Actor, App, Error, Result, tickets};
use acta_rules::i18n::Text;
use acta_rules::notifications::NotificationType;
use acta_rules::permissions::{Ability, Role};
use idp_kit::{Person, Trip, own_path};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::address;
use crate::auth::{self, NewSession};
use crate::fields::FormResult;
use crate::invites::{accept_invite, pending_invite_to, tell_new_member};
use crate::memberships::{add_membership, get_membership, was_member};
use crate::org::{org_name, team_by_slug};
use crate::providers::{self, Provider, account_at, kind_of, of_installation, of_org, unavailable};
use crate::seats::{claim_seat, seats};

/// The cookies that hold the tokens of the two.
pub const TRIP_COOKIE: &str = "acta_trip";
pub const ARRIVAL_COOKIE: &str = "acta_arrival";

const TRIP: &str = "trip";
const ARRIVAL: &str = "arrival";
/// To sign in there, and maybe to look for a second factor.
pub const TRIP_TIME: Duration = Duration::from_secs(15 * 60);
/// To fill in a form and wait for a mail.
pub const ARRIVAL_TIME: Duration = Duration::from_secs(60 * 60);

const GONE: Text = Text::new(
    "Diese Anmeldung ist abgelaufen. Bitte beginne noch einmal.",
    "This sign-in has expired. Please start again.",
);
const NO_PROVIDER: Text =
    Text::new("Diesen Anmeldedienst gibt es nicht mehr.", "This sign-in provider does not exist any more.");
const FULL: Text =
    Text::new("In dieser Organisation sind alle Plätze belegt.", "All seats of this organisation are taken.");
const LEFT: Text = Text::new(
    "Du warst hier schon einmal Mitglied. Zurück kommst du nur mit einer neuen Einladung.",
    "You have been a member here before. You can only come back with a new invitation.",
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wish {
    SignIn,
    SignUp,
    Connect,
    Try,
}

/// Whoever is signed in while it happens.
pub type Who<'a> = Option<(&'a Actor, &'a Session)>;

#[derive(Serialize, Deserialize)]
struct Errand {
    org_id: Option<String>,
    wish: Wish,
    /// Whose session it was: only they come back to connect or to try.
    begun_by: Option<String>,
    back_to: String,
    trip: Trip,
}

/// Somebody who came back and has no account here yet.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Arrival {
    pub org_id: Option<String>,
    issuer: String,
    subject: String,
    /// The name of the provider.
    pub label: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub back_to: String,
}

impl Arrival {
    /// Whether the address needs no code: the operator trusts the provider of the
    /// installation. That of an organisation can say anything about anybody.
    pub fn vouches_for(&self, email: &str) -> bool {
        self.org_id.is_none() && self.email.as_deref() == Some(email)
    }

    /// The last word is the last name; the person sees and changes it.
    pub fn names(&self) -> (&str, &str) {
        let name = self.name.as_deref().unwrap_or_default().trim();
        name.rsplit_once(' ').map_or((name, ""), |(first, last)| (first.trim(), last))
    }
}

/// Where the browser goes on, and what its cookies become.
#[derive(Debug, Default)]
pub struct Landing {
    pub path: String,
    pub session: Option<NewSession>,
    /// The token of an [`Arrival`].
    pub arrival: Option<String>,
}

impl Landing {
    fn at(path: impl Into<String>) -> Self {
        Self { path: path.into(), ..Self::default() }
    }
}

/// Where the browser has to go, and the token for its way back.
pub async fn begin(
    app: &App,
    who: Who<'_>,
    org_slug: &str,
    wish: Wish,
    back_to: &str,
) -> Result<(String, String)> {
    let provider = match wish {
        Wish::Try => {
            let (me, _) = who.ok_or_else(|| Error::unauthenticated(Text::NONE))?;
            me.whole()?;
            me.require(Ability::SettingsManage)?;
            of_org(app, me.org()?).await?.map(|(provider, _)| provider)
        }
        _ if org_slug.is_empty() => of_installation(app)?,
        _ => {
            let org = team_by_slug(app, org_slug).await?.ok_or_else(|| Error::not_found(NO_PROVIDER))?;
            of_org(app, &org).await?.filter(|(_, row)| row.enabled).map(|(provider, _)| provider)
        }
    };
    let provider = provider.ok_or_else(|| Error::not_found(NO_PROVIDER))?;
    if wish == Wish::Connect {
        who.ok_or_else(|| Error::unauthenticated(Text::NONE))?.0.whole()?;
    }
    let asks = match wish {
        Wish::SignUp if provider.org_id.is_none() => idp_kit::Wish::SignUp,
        Wish::SignIn | Wish::SignUp => idp_kit::Wish::SignIn,
        // Whoever sits here now, not whoever signed in there last week.
        Wish::Connect | Wish::Try => idp_kit::Wish::Again,
    };
    let (address, trip) = provider.kit.begin(asks).await.map_err(|refusal| {
        tracing::warn!(org_id = provider.org_id, reason = refusal.reason, "no way to a provider");
        unavailable()
    })?;
    let errand = Errand {
        org_id: provider.org_id,
        wish,
        begun_by: who.map(|(me, _)| me.id.clone()),
        back_to: own_path(back_to).to_owned(),
        trip,
    };
    Ok((address, tickets::issue(&app.db, TRIP, &errand, TRIP_TIME).await?))
}

/// The page that says what went wrong, by a word it knows.
async fn problem(app: &App, errand: Option<&Errand>, what: &str) -> Result<Landing> {
    let page = match errand {
        Some(Errand { wish: Wish::Try, .. }) => "/settings/sign-in".to_owned(),
        Some(Errand { wish: Wish::Connect, .. }) => "/profile".to_owned(),
        Some(Errand { org_id: Some(org_id), .. }) => door(app, org_id).await?,
        _ => "/login".to_owned(),
    };
    Ok(Landing::at(format!("{page}?problem={what}")))
}

async fn door(app: &App, org_id: &str) -> Result<String> {
    let slug: Option<String> =
        acta_platform::db::query_scalar("select slug from organizations where id = $1")
            .bind(org_id)
            .fetch_optional(&app.db)
            .await?;
    Ok(slug.map_or_else(|| "/login".to_owned(), |slug| format!("/enter/{slug}")))
}

/// The door makes the organisation the active one, and goes on from there.
async fn through_the_door(app: &App, org_id: &str, back_to: &str) -> Result<String> {
    let to: String = url::form_urlencoded::byte_serialize(back_to.as_bytes()).collect();
    Ok(format!("{}?to={to}", door(app, org_id).await?))
}

/// The browser is back: `token` is the one of [`begin`], `at` the organisation
/// whose address it came to, `query` that of the address, as it is.
pub async fn arrive(app: &App, who: Who<'_>, token: &str, at: Option<&str>, query: &str) -> Result<Landing> {
    let Some(errand) = tickets::redeem::<Errand>(&app.db, TRIP, token).await? else {
        return problem(app, None, "expired").await;
    };
    // A provider that sent the browser on to another one is not told the code
    // which that one gave (RFC 9700, 4.4).
    if errand.org_id.as_deref() != at {
        tracing::warn!(org_id = errand.org_id, at, "somebody came back from another provider");
        return problem(app, Some(&errand), "invalid").await;
    }
    let provider = match &errand.org_id {
        None => of_installation(app)?,
        Some(org_id) => match of_org(app, org_id).await? {
            Some((provider, row)) if errand.wish == Wish::Try => {
                return tried(app, who, &errand, provider, row, query).await;
            }
            Some((provider, row)) if row.enabled => Some(provider),
            _ => None,
        },
    };
    let Some(provider) = provider else { return problem(app, Some(&errand), "off").await };
    let person = match finish(&provider, &errand, query).await {
        Ok(person) => person,
        Err(refusal) => return refused(app, &errand, &refusal).await,
    };
    let org_id = provider.org_id.as_deref();
    let known = account_at(app, org_id, &person.issuer, &person.subject).await?;
    if errand.wish == Wish::Connect {
        // Nobody changes the account by it.
        let me = who.filter(|(me, _)| errand.begun_by.as_ref() == Some(&me.id)).map(|(me, _)| &me.id);
        match (me, &known) {
            (None, _) => return problem(app, Some(&errand), "expired").await,
            (Some(me), Some(user_id)) if me == user_id => return Ok(Landing::at("/profile")),
            (_, Some(_)) => return problem(app, Some(&errand), "other-account").await,
            (_, None) => {}
        }
    }
    if let Some(user_id) = known {
        return match org_id {
            None => {
                let email = person.email.as_deref().unwrap_or_default();
                address::vouched(app, &user_id, email).await?;
                whole_account(app, who, &errand, &user_id).await
            }
            Some(org_id) => one_org(app, who, &errand, org_id, &user_id).await,
        };
    }
    let arrival = Arrival {
        org_id: provider.org_id,
        issuer: person.issuer,
        subject: person.subject,
        label: provider.label,
        email: person.email.map(|email| email.trim().to_lowercase()),
        name: person.name,
        back_to: errand.back_to,
    };
    let token = tickets::issue(&app.db, ARRIVAL, &arrival, ARRIVAL_TIME).await?;
    Ok(Landing { arrival: Some(token), ..Landing::at("/connect") })
}

async fn finish(provider: &Provider, errand: &Errand, query: &str) -> Result<Person, idp_kit::Refusal> {
    let mut person = provider.kit.finish(&errand.trip, query).await?;
    // As the settings keep it.
    person.issuer.truncate(person.issuer.trim_end_matches('/').len());
    Ok(person)
}

async fn refused(app: &App, errand: &Errand, refusal: &idp_kit::Refusal) -> Result<Landing> {
    // Parts of the reason come from outside: for the log and not for the page.
    tracing::warn!(org_id = errand.org_id, reason = refusal.reason, "sign-in with a provider failed");
    problem(app, Some(errand), kind_of(refusal)).await
}

/// An org admin tries the settings: they are connected with it from now on, and
/// it can be switched on.
async fn tried(
    app: &App,
    who: Who<'_>,
    errand: &Errand,
    provider: Provider,
    row: providers::OrgProvider,
    query: &str,
) -> Result<Landing> {
    let person = match finish(&provider, errand, query).await {
        Ok(person) => person,
        Err(refusal) => return refused(app, errand, &refusal).await,
    };
    let same = |me: &Actor| {
        me.whole().is_ok()
            && me.org_id.as_ref() == Some(&row.org_id)
            && errand.begun_by.as_ref() == Some(&me.id)
    };
    let Some((me, session)) = who.filter(|(me, _)| same(me)) else {
        return problem(app, Some(errand), "expired").await;
    };
    let org_id = Some(row.org_id.as_str());
    match account_at(app, org_id, &person.issuer, &person.subject).await? {
        Some(user_id) if user_id != me.id => return problem(app, Some(errand), "other-account").await,
        Some(_) => {}
        None => {
            let mut tx = app.db.begin().await?;
            providers::connect(&mut tx, org_id, (&person.issuer, &person.subject), &me.id).await?;
            tx.commit().await?;
        }
    }
    providers::tested(app, &row).await?;
    auth::prove(app, &session.id, &row.org_id).await?;
    Ok(Landing::at("/settings/sign-in?tried=1"))
}

/// The provider of the installation opens what the own password opens.
async fn whole_account(app: &App, who: Who<'_>, errand: &Errand, user_id: &str) -> Result<Landing> {
    let Some(session) = auth::create_session(app, user_id).await? else {
        return problem(app, Some(errand), "locked").await;
    };
    replace(app, who).await?;
    Ok(Landing { session: Some(session), ..Landing::at(&errand.back_to) })
}

/// The provider of an organisation opens this one: in the session of the whole
/// account, if that is the same person, else in one of its own.
async fn one_org(app: &App, who: Who<'_>, errand: &Errand, org_id: &str, user_id: &str) -> Result<Landing> {
    if get_membership(app, user_id, org_id).await?.is_none() {
        // Whoever was removed here comes back with an invitation only, though the
        // provider still knows them. They accept it themselves: whoever runs the
        // provider could come in their name.
        let Some(user) = load_actor(&app.db, user_id).await? else {
            return problem(app, Some(errand), "not-member").await;
        };
        return match pending_invite_to(app, org_id, &user.email).await? {
            Some(token) => Ok(Landing::at(format!("/join/{token}"))),
            None => problem(app, Some(errand), "not-member").await,
        };
    }
    if let Some((_, session)) = who.filter(|(me, _)| me.id == user_id && me.whole().is_ok()) {
        auth::prove(app, &session.id, org_id).await?;
        return Ok(Landing::at(through_the_door(app, org_id, &errand.back_to).await?));
    }
    let Some(session) = auth::create_org_session(app, user_id, org_id).await? else {
        return problem(app, Some(errand), "locked").await;
    };
    replace(app, who).await?;
    Ok(Landing { session: Some(session), ..Landing::at(&errand.back_to) })
}

/// The session that the browser had before ends.
async fn replace(app: &App, who: Who<'_>) -> Result<()> {
    if let Some((_, session)) = who {
        auth::end_session(app, &session.id).await?;
    }
    Ok(())
}

// ── Somebody new ────────────────────────────────────────────────────────────

/// Who waits behind the token.
pub async fn waiting(app: &App, token: &str) -> Result<Option<Arrival>> {
    tickets::read(&app.db, ARRIVAL, token).await
}

pub fn gone() -> Error {
    Error::conflict(GONE)
}

/// Whether the organisation of the arrival has a seat for this address, which
/// may be `proven` to be theirs. The last word is [`settle`]'s.
pub async fn assert_room(app: &App, arrival: &Arrival, email: &str, proven: bool) -> Result<()> {
    let Some(org_id) = &arrival.org_id else { return Ok(()) };
    if seats(app, org_id).await?.free() || (proven && pending_invite_to(app, org_id, email).await?.is_some())
    {
        return Ok(());
    }
    Err(Error::conflict(FULL))
}

/// Uses the token up. The provider has to be in use still, as it was when they
/// came: an organisation may have switched it off because of them.
pub async fn take(app: &App, token: &str) -> Result<Arrival> {
    let arrival: Arrival = tickets::redeem(&app.db, ARRIVAL, token).await?.ok_or_else(gone)?;
    let there = match &arrival.org_id {
        None => app.config.oidc.as_ref().is_some_and(|oidc| oidc.issuer == arrival.issuer),
        Some(org_id) => providers::org_provider(app, org_id)
            .await?
            .is_some_and(|row| row.enabled && row.issuer == arrival.issuer),
    };
    if there { Ok(arrival) } else { Err(Error::conflict(NO_PROVIDER)) }
}

/// Connects the arrival with an account and lets it into the organisation, with
/// the role of an invitation if the address is `proven` to be theirs.
async fn connect_with(app: &App, arrival: &Arrival, user: &Actor, proven: bool) -> Result<()> {
    let person = (arrival.issuer.as_str(), arrival.subject.as_str());
    let Some(org_id) = &arrival.org_id else {
        let mut tx = app.db.begin().await?;
        providers::connect(&mut tx, None, person, &user.id).await?;
        return Ok(tx.commit().await?);
    };
    let mut member = get_membership(app, &user.id, org_id).await?.is_some();
    if !member
        && proven
        && let Some(invite) = pending_invite_to(app, org_id, &user.email).await?
    {
        member = accept_invite(app, &invite, user).await?.is_ok();
    }
    if !member && was_member(app, &user.id, org_id).await? {
        return Err(Error::conflict(LEFT));
    }
    let platform = get_platform_settings(app).await?.org_seats;
    let mut tx = app.db.begin().await?;
    if !member {
        claim_seat(&mut tx, org_id, platform).await.map_err(|_| Error::conflict(FULL))?;
        add_membership(&mut tx, &user.id, org_id, Role::Member, false).await?;
    }
    providers::connect(&mut tx, Some(org_id), person, &user.id).await?;
    tx.commit().await?;
    if !member {
        tell_new_member(app, org_id, &org_name(app, org_id).await?, user, "provider").await?;
        app.events.publish(&user.id, UserEvent::Org).await;
    }
    Ok(())
}

/// For an account that exists: with its address and password, or the one of the
/// session (specs/020 FR-004).
pub async fn connect(
    app: &App,
    who: Who<'_>,
    token: &str,
    email: &str,
    password: &str,
) -> FormResult<Landing> {
    waiting(app, token).await?.ok_or_else(gone)?;
    let (user_id, session_id, opened) = match who.filter(|(me, _)| email.is_empty() && me.whole().is_ok()) {
        Some((me, session)) => {
            auth::confirm_again(app, me, session, password).await?;
            (me.id.clone(), session.id.clone(), None)
        }
        None => {
            let (user_id, session) = auth::sign_in(app, email, password).await?;
            (user_id, acta_platform::session::session_id_of(&session.token), Some(session))
        }
    };
    let user = load_actor(&app.db, &user_id).await?.ok_or_else(|| Error::unauthenticated(Text::NONE))?;
    let connected = async {
        let arrival = take(app, token).await?;
        connect_with(app, &arrival, &user, true).await?;
        if arrival.vouches_for(&user.email) {
            address::vouched(app, &user.id, &user.email).await?;
        }
        let mut told = json!({ "provider": arrival.label });
        if let Some(org_id) = &arrival.org_id {
            told["org"] = org_name(app, org_id).await?.into();
        }
        tell_owner(app, &user.id, NotificationType::AccountConnected, told).await;
        Ok::<_, Error>(arrival)
    };
    let arrival = match connected.await {
        Ok(arrival) => arrival,
        Err(e) => {
            // Nobody gets to know the token of this one.
            if opened.is_some() {
                auth::end_session(app, &session_id).await?;
            }
            return Err(e.into());
        }
    };
    let path = match &arrival.org_id {
        None => arrival.back_to,
        Some(org_id) => {
            auth::prove(app, &session_id, org_id).await?;
            through_the_door(app, org_id, &arrival.back_to).await?
        }
    };
    if opened.is_some() {
        replace(app, who).await?;
    }
    Ok(Landing { path, session: opened, arrival: None })
}

/// The same for an account that was just made for the arrival; opens its session.
pub async fn settle(app: &App, arrival: &Arrival, user_id: &str, proven: bool) -> Result<Option<NewSession>> {
    let user = load_actor(&app.db, user_id).await?.ok_or_else(|| Error::unauthenticated(Text::NONE))?;
    connect_with(app, arrival, &user, proven).await?;
    match &arrival.org_id {
        None => auth::create_session(app, user_id).await,
        Some(org_id) => auth::create_org_session(app, user_id, org_id).await,
    }
}
