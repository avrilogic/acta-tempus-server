//! The OpenID Connect providers people can sign in with: that of the
//! installation, whom the operator trusts with everybody's account, and those of
//! organisations, each of which opens its own organisation and nothing else
//! (specs/020 D2). The protocol is in idp-kit.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use acta_platform::config::{Config, Secret};
use acta_platform::db::{self, FromRow};
use acta_platform::notifications::tell_owner;
use acta_platform::{Actor, App, Error, Kind, Result, now_ms, seal, session::Session};
use acta_rules::i18n::Text;
use acta_rules::notifications::NotificationType;
use idp_kit::{Provider as Kit, Settings};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::auth::{confirm_again, end_provider_sessions};
use crate::fields::{Fields, FormResult, length};
use crate::org::is_personal_org;

/// Where that of the installation sends people back to; that of an organisation
/// has its id behind it. An address for all would let one of them pass on people
/// to another and get the code for their account there.
pub const CALLBACK: &str = "/api/auth/callback";
/// Providers whose description is kept; one more, and all are read anew.
const KEPT: usize = 200;

const NOT_AVAILABLE: Text = Text::new(
    "Diese Installation ist nicht für eigene Anmeldedienste eingerichtet.",
    "This installation is not set up for sign-in providers of organisations.",
);
const NONE: Text = Text::new("Es ist kein Anmeldedienst eingerichtet.", "No sign-in provider is set up.");
const NOT_TESTED: Text =
    Text::new("Probiere den Anmeldedienst zuerst aus.", "Try the sign-in provider first.");
const NOT_PROVEN: Text = Text::new(
    "Probiere den Anmeldedienst zuerst selbst noch einmal aus.",
    "Try the sign-in provider once more yourself first.",
);

pub struct Provider {
    /// `None`: that of the installation.
    pub org_id: Option<String>,
    pub label: String,
    pub kit: Arc<Kit>,
}

/// The address to register at the provider of an organisation, or of the
/// installation; `None` without `ORIGIN`.
pub fn callback(config: &Config, org_id: Option<&str>) -> Option<String> {
    let of = org_id.map(|id| format!("/{id}")).unwrap_or_default();
    (!config.origin.is_empty()).then(|| format!("{}{CALLBACK}{of}", config.origin))
}

/// Remembers for an hour what a provider says about itself, so there is one
/// for all sign-ins. Nothing in it has to outlive the process.
fn kit(settings: Settings, strangers: bool) -> Result<Arc<Kit>> {
    static KNOWN: LazyLock<Mutex<HashMap<[u8; 32], Arc<Kit>>>> = LazyLock::new(Mutex::default);
    let mut hash = Sha256::new();
    let secret = settings.client_secret.reveal();
    for part in [&settings.issuer, &settings.client_id, secret, &settings.redirect] {
        hash.update(part.len().to_le_bytes());
        hash.update(part);
    }
    hash.update([u8::from(strangers)]);
    let key = hash.finalize().into();
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(kit) = known.get(&key) {
        return Ok(kit.clone());
    }
    // An org admin names the address: it must not lead into the operator's network.
    let made = if strangers { Kit::public(settings) } else { Kit::new(settings) };
    let made = Arc::new(made.map_err(|e| Error::invalid(Text::fixed(e.to_string())))?);
    if known.len() >= KEPT {
        known.clear();
    }
    known.insert(key, made.clone());
    Ok(made)
}

pub fn of_installation(app: &App) -> Result<Option<Provider>> {
    let (Some(oidc), Some(redirect)) = (&app.config.oidc, callback(&app.config, None)) else {
        return Ok(None);
    };
    let settings = Settings {
        issuer: oidc.issuer.clone(),
        client_id: oidc.client_id.clone(),
        client_secret: oidc.client_secret.reveal().into(),
        redirect,
    };
    Ok(Some(Provider { org_id: None, label: oidc.label.clone(), kit: kit(settings, false)? }))
}

// ── The provider of an organisation ─────────────────────────────────────────

#[derive(Clone, Debug, FromRow)]
pub struct OrgProvider {
    pub org_id: String,
    pub label: String,
    pub issuer: String,
    pub client_id: String,
    /// Sealed.
    client_secret: String,
    /// Somebody has come back from it with these settings.
    pub tested_at: Option<i64>,
    pub enabled: bool,
    /// The organisation opens only this way.
    pub required: bool,
    pub updated_at: i64,
    pub updated_by: String,
}

fn sealed_with<'a>(config: &'a Config, org_id: &str) -> Option<(&'a Secret, String)> {
    Some((config.secret_key.as_ref()?, callback(config, Some(org_id))?))
}

pub fn available(config: &Config) -> bool {
    config.secret_key.is_some() && !config.origin.is_empty()
}

pub async fn org_provider(app: &App, org_id: &str) -> Result<Option<OrgProvider>> {
    Ok(db::query_as(
        "select p.org_id, p.label, p.issuer, p.client_id, p.client_secret, p.tested_at, p.enabled, p.required,
                p.updated_at, coalesce(trim(u.first_name || ' ' || u.last_name), '') as updated_by
         from org_providers p left join users u on u.id = p.updated_by where p.org_id = $1",
    )
    .bind(org_id)
    .fetch_optional(&app.db)
    .await?)
}

/// `None`: it has none, or the installation has lost the key to its secret.
pub async fn of_org(app: &App, org_id: &str) -> Result<Option<(Provider, OrgProvider)>> {
    let Some((key, redirect)) = sealed_with(&app.config, org_id) else { return Ok(None) };
    let Some(row) = org_provider(app, org_id).await? else { return Ok(None) };
    let Some(secret) = seal::open(key, org_id, &row.client_secret) else {
        tracing::error!(org_id, "the secret of a provider does not open: was SECRET_KEY changed?");
        return Ok(None);
    };
    let settings = Settings {
        issuer: row.issuer.clone(),
        client_id: row.client_id.clone(),
        client_secret: secret.into(),
        redirect,
    };
    let provider =
        Provider { org_id: Some(org_id.to_owned()), label: row.label.clone(), kit: kit(settings, true)? };
    Ok(Some((provider, row)))
}

#[derive(Clone, Copy, Debug)]
pub struct NewSettings<'a> {
    pub label: &'a str,
    pub issuer: &'a str,
    pub client_id: &'a str,
    /// Empty = the one that is kept.
    pub client_secret: &'a str,
}

/// Who may change it: an org admin of a team, not over the provider itself,
/// whose administrators would then decide about the way in.
async fn may_change(app: &App, me: &Actor, session: &Session, password: &str) -> FormResult<String> {
    me.whole()?;
    let org_id = me.org()?;
    if is_personal_org(app, org_id).await? {
        return Err(Error::forbidden(Text::NONE).into());
    }
    confirm_again(app, me, session, password).await?;
    Ok(org_id.to_owned())
}

/// Other than the label, a change switches it off until somebody has tried it.
pub async fn save(
    app: &App,
    me: &Actor,
    session: &Session,
    new: NewSettings<'_>,
    password: &str,
) -> FormResult<()> {
    let org_id = me.org()?;
    let (key, redirect) = sealed_with(&app.config, org_id).ok_or_else(|| Error::conflict(NOT_AVAILABLE))?;
    let (label, client_id, secret) = (new.label.trim(), new.client_id.trim(), new.client_secret.trim());
    let issuer = new.issuer.trim().trim_end_matches('/');
    let before = org_provider(app, org_id).await?;
    let same_client = before.as_ref().filter(|b| b.issuer == issuer && b.client_id == client_id);

    let mut fields = Fields::default();
    fields.check(
        (1..=40).contains(&length(label)),
        "label",
        Text::new("1 bis 40 Zeichen", "1 to 40 characters"),
    );
    fields.check(
        (1..=200).contains(&length(client_id)),
        "clientId",
        Text::new("1 bis 200 Zeichen", "1 to 200 characters"),
    );
    // It would go to whoever is named next.
    fields.check(
        !secret.is_empty() || same_client.is_some(),
        "clientSecret",
        Text::new(
            "Zu einer neuen Adresse oder Client-ID gehört ein neues Secret",
            "A new address or client ID needs a new secret",
        ),
    );
    let settings =
        Settings { issuer: issuer.to_owned(), client_id: "x".into(), client_secret: "x".into(), redirect };
    fields.check(
        length(issuer) <= 300 && Kit::public(settings).is_ok(),
        "issuer",
        Text::new(
            "Eine öffentliche Adresse mit https, zum Beispiel https://login.example.com",
            "A public address with https, for example https://login.example.com",
        ),
    );
    fields.finish()?;
    let org_id = &may_change(app, me, session, password).await?;

    if secret.is_empty() {
        db::query("update org_providers set label = $2, updated_by = $3, updated_at = $4 where org_id = $1")
            .bind(org_id)
            .bind(label)
            .bind(&me.id)
            .bind(now_ms())
            .execute(&app.db)
            .await?;
        return Ok(());
    }
    let mut tx = app.db.begin().await?;
    end_provider_sessions(&mut tx, org_id).await?;
    db::query(
        "insert into org_providers (org_id, label, issuer, client_id, client_secret, updated_by, updated_at)
         values ($1, $2, $3, $4, $5, $6, $7)
         on conflict (org_id) do update set
           label = excluded.label, issuer = excluded.issuer, client_id = excluded.client_id,
           client_secret = excluded.client_secret, updated_by = excluded.updated_by,
           updated_at = excluded.updated_at, tested_at = null, enabled = false, required = false",
    )
    .bind(org_id)
    .bind(label)
    .bind(issuer)
    .bind(client_id)
    .bind(seal::seal(key, org_id, secret)?)
    .bind(&me.id)
    .bind(now_ms())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!(org_id, by = me.id, issuer, "provider of an organisation changed");
    Ok(())
}

/// Somebody came back from it.
pub(crate) async fn tested(app: &App, provider: &OrgProvider) -> Result<()> {
    // Only if nobody has changed it meanwhile.
    db::query("update org_providers set tested_at = $2 where org_id = $1 and updated_at = $3")
        .bind(&provider.org_id)
        .bind(now_ms())
        .bind(provider.updated_at)
        .execute(&app.db)
        .await?;
    Ok(())
}

pub async fn set_use(
    app: &App,
    me: &Actor,
    session: &Session,
    enabled: bool,
    required: bool,
    password: &str,
) -> FormResult<()> {
    let org_id = may_change(app, me, session, password).await?;
    // Whoever requires it must not be the first to stand outside.
    let proven: bool = db::query_scalar(
        "select exists(select 1 from session_proofs where session_id = $1 and org_id = $2 and until > $3)",
    )
    .bind(&session.id)
    .bind(&org_id)
    .bind(now_ms())
    .fetch_one(&app.db)
    .await?;
    if enabled && required && !proven {
        return Err(Error::conflict(NOT_PROVEN).into());
    }
    let mut tx = app.db.begin().await?;
    if !enabled {
        end_provider_sessions(&mut tx, &org_id).await?;
    }
    let done = db::query(
        "update org_providers set enabled = $2, required = $3, updated_by = $4, updated_at = $5
         where org_id = $1 and (tested_at is not null or not $2)",
    )
    .bind(&org_id)
    .bind(enabled)
    .bind(enabled && required)
    .bind(&me.id)
    .bind(now_ms())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if done == 0 {
        let missing = org_provider(app, &org_id).await?.is_none();
        return Err(Error::conflict(if missing { NONE } else { NOT_TESTED }).into());
    }
    tracing::info!(org_id, by = me.id, enabled, required, "use of a provider changed");
    Ok(())
}

/// Also forgets who is who there: with another provider, the same words could
/// mean somebody else.
pub async fn remove(app: &App, me: &Actor, session: &Session, password: &str) -> FormResult<()> {
    let org_id = may_change(app, me, session, password).await?;
    let mut tx = app.db.begin().await?;
    for table in ["delete from org_providers where org_id = $1", "delete from identities where org_id = $1"] {
        db::query(table).bind(&org_id).execute(&mut *tx).await?;
    }
    end_provider_sessions(&mut tx, &org_id).await?;
    tx.commit().await?;
    tracing::info!(org_id, by = me.id, "provider of an organisation removed");
    Ok(())
}

/// The way in for emergencies, for a platform admin (specs/020 US4).
pub async fn lift_requirement(app: &App, me: &Actor, org_id: &str) -> Result<()> {
    db::query(
        "update org_providers set required = false, updated_by = $2, updated_at = $3 where org_id = $1",
    )
    .bind(org_id)
    .bind(&me.id)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    tracing::info!(org_id, by = me.id, "requirement of a provider lifted");
    Ok(())
}

// ── What an account is connected with ───────────────────────────────────────

#[derive(Clone, Debug, FromRow)]
pub struct Way {
    pub id: String,
    pub org_id: Option<String>,
    /// Empty = the installation.
    pub org_name: String,
    pub issuer: String,
    /// The name of the provider; that of the installation is in its settings.
    pub label: Option<String>,
    pub created_at: i64,
}

pub async fn ways(app: &App, user_id: &str) -> Result<Vec<Way>> {
    let mut ways: Vec<Way> = db::query_as(
        "select i.id, i.org_id, coalesce(o.name, '') as org_name, i.issuer, p.label, i.created_at
         from identities i left join organizations o on o.id = i.org_id
         left join org_providers p on p.org_id = i.org_id and p.issuer = i.issuer
         where i.user_id = $1 order by i.created_at, i.id",
    )
    .bind(user_id)
    .fetch_all(&app.db)
    .await?;
    if let Some(oidc) = &app.config.oidc {
        for way in ways.iter_mut().filter(|w| w.org_id.is_none() && w.issuer == oidc.issuer) {
            way.label = Some(oidc.label.clone());
        }
    }
    Ok(ways)
}

pub async fn disconnect(
    app: &App,
    me: &Actor,
    session: &Session,
    id: &str,
    password: &str,
) -> FormResult<()> {
    me.whole()?;
    confirm_again(app, me, session, password).await?;
    let way = ways(app, &me.id).await?.into_iter().find(|way| way.id == id);
    let mut tx = app.db.begin().await?;
    // Locks the account: two at once must not take away the last two ways.
    let has_password: bool =
        db::query_scalar("select password_hash <> '' from users where id = $1 for update")
            .bind(&me.id)
            .fetch_one(&mut *tx)
            .await?;
    db::query("delete from identities where id = $1 and user_id = $2")
        .bind(id)
        .bind(&me.id)
        .execute(&mut *tx)
        .await?;
    // One of an organisation does not open the account.
    let another: bool =
        db::query_scalar("select exists(select 1 from identities where user_id = $1 and org_id is null)")
            .bind(&me.id)
            .fetch_one(&mut *tx)
            .await?;
    if !has_password && !another {
        let message = Text::new(
            "Lege zuerst ein Passwort fest, sonst kommst du nicht mehr in dein Konto.",
            "Set a password first, otherwise you cannot get back into your account.",
        );
        return Err(Error::conflict(message).into());
    }
    tx.commit().await?;
    crate::auth::end_other_sessions(app, &me.id, &session.id).await?;
    if let Some(way) = way {
        // One that is not in the settings any more has only its address.
        let told = json!({ "provider": way.label.unwrap_or(way.issuer) });
        tell_owner(app, &me.id, NotificationType::AccountDisconnected, told).await;
    }
    Ok(())
}

/// Gives a person at a provider to an account.
pub(crate) async fn connect(
    tx: &mut db::Connection,
    org_id: Option<&str>,
    (issuer, subject): (&str, &str),
    user_id: &str,
) -> Result<()> {
    let taken = |e: Error| {
        if e.is_unique_violation() {
            Error::conflict(Text::new(
                "Dieses Konto des Anmeldedienstes ist schon mit einem anderen Konto verbunden.",
                "This account of the sign-in provider is connected to another account already.",
            ))
        } else {
            e
        }
    };
    db::query(
        "insert into identities (id, org_id, issuer, subject, user_id, created_at) values ($1, $2, $3, $4, $5, $6)",
    )
    .bind(acta_platform::ids::new_id("idn"))
    .bind(org_id)
    .bind(issuer)
    .bind(subject)
    .bind(user_id)
    .bind(now_ms())
    .execute(tx)
    .await
    .map_err(|e| taken(e.into()))?;
    Ok(())
}

/// Whose account it is.
pub(crate) async fn account_at(
    app: &App,
    org_id: Option<&str>,
    issuer: &str,
    subject: &str,
) -> Result<Option<String>> {
    Ok(db::query_scalar(
        "select user_id from identities
         where coalesce(org_id, '') = coalesce($1::text, '') and issuer = $2 and subject = $3",
    )
    .bind(org_id)
    .bind(issuer)
    .bind(subject)
    .fetch_optional(&app.db)
    .await?)
}

/// What a page can say about an unsuccessful trip.
pub(crate) fn kind_of(refusal: &idp_kit::Refusal) -> &'static str {
    match refusal.kind {
        idp_kit::Kind::Cancelled => "cancelled",
        idp_kit::Kind::Unavailable => "unavailable",
        _ => "invalid",
    }
}

pub(crate) fn unavailable() -> Error {
    Error::new(
        Kind::Unavailable,
        Text::new(
            "Der Anmeldedienst antwortet gerade nicht. Bitte versuche es später noch einmal.",
            "The sign-in provider does not answer right now. Please try again later.",
        ),
    )
}
