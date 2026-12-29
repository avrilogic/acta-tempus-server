//! Personal API keys for the MCP service (specs/013 US1, research R3). A key
//! is `atk_<lookup>_<secret>`: the lookup finds the row, only SHA-256 of the
//! secret is stored. 256 random bits make guessing pointless, so a fast hash is
//! enough and no request can be turned into CPU work.

use std::fmt;

use acta_platform::db::{self, AssertSqlSafe, Connection, FromRow, Json};
use acta_platform::ids::new_id;
use acta_platform::notifications::tell_owner;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::agent::text::{trim, utf16_len};
use acta_rules::i18n::Text;
use acta_rules::notifications::NotificationType;
use acta_rules::permissions::{Ability, Role, Standing, can};
use acta_rules::text;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

pub const KEY_PREFIX: &str = "atk_";
pub const MAX_ACTIVE_KEYS: i64 = 20;
pub const EXPIRY_DAYS: [i32; 4] = [30, 90, 180, 365];
/// `expires_at` of a key without an end: the last second of the year 9999. The column
/// stays as it is and every comparison with it holds, also in the previous release.
const NEVER: i64 = 253_402_300_799_000;
/// A personal organisation has no setting; its ceiling is the maximum (FR-031).
pub const PERSONAL_CEILING: i32 = 90;
/// The abilities the right "Stammdaten" needs in the key's organisation (specs/015 R2).
pub const MASTERDATA_ABILITIES: [Ability; 3] =
    [Ability::ProjectsManage, Ability::CustomersManage, Ability::ActivitiesManage];
/// A key that a program got by signing in ends when it has not been used for so long.
pub const UNUSED_DAYS: i64 = 90;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const TOUCH_MS: i64 = 60 * 1000;
const LOOKUP_LEN: usize = 16;
const SECRET_LEN: usize = 43;

/// What a key may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ApiKeyScope {
    Read,
    Describe,
    Book,
    /// Stamps in and out of the Stempeluhr.
    Clock,
    Masterdata,
    /// Asks ActaTempus Desktop what the person did on their computer (specs/025).
    Computer,
}

impl ApiKeyScope {
    /// In the order they are stored and shown.
    pub const ALL: [Self; 6] =
        [Self::Read, Self::Describe, Self::Book, Self::Clock, Self::Computer, Self::Masterdata];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Describe => "describe",
            Self::Book => "book",
            Self::Clock => "clock",
            Self::Masterdata => "masterdata",
            Self::Computer => "computer",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scope| scope.as_str() == s)
    }
}

/// A stored key without the hash of its secret, which stays in [`verify_key`].
#[derive(Clone, Debug, FromRow)]
pub struct KeyRow {
    pub id: String,
    pub user_id: String,
    pub org_id: String,
    pub name: String,
    /// The public half; `atk_<lookup>` is shown.
    pub lookup: String,
    /// As stored; [`normalize_scopes`] reads them.
    pub scopes: Json<Vec<String>>,
    pub write_window_days: i32,
    pub write_window_unlimited: bool,
    /// As stored; [`KeyRow::ends_at`] reads it.
    pub expires_at: i64,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
    pub revoked_at: Option<i64>,
    /// Where the program is that got it by signing in: its host, empty for one on
    /// the person's own computer. `None`: made by hand (specs/024).
    pub program: Option<String>,
}

impl KeyRow {
    pub fn prefix(&self) -> String {
        format!("{KEY_PREFIX}{}", self.lookup)
    }

    /// `None`: it works until it is revoked.
    pub fn ends_at(&self) -> Option<i64> {
        (self.expires_at < NEVER).then_some(self.expires_at)
    }
}

const COLUMNS: &str = "k.id, k.user_id, k.org_id, k.name, k.lookup, k.scopes, k.write_window_days,
    k.write_window_unlimited, k.expires_at, k.created_at, k.last_used_at, k.revoked_at,
    k.program";

fn hash_secret(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

/// The two halves of a key.
#[derive(Clone)]
pub struct KeyParts {
    pub lookup: String,
    secret: String,
}

impl fmt::Debug for KeyParts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "KeyParts {{ lookup: {:?}, .. }}", self.lookup)
    }
}

impl KeyParts {
    /// The whole key, to be shown once.
    fn key(&self) -> String {
        format!("{KEY_PREFIX}{}_{}", self.lookup, self.secret)
    }
}

fn generate_key() -> KeyParts {
    KeyParts {
        lookup: hex::encode(rand::random::<[u8; 8]>()),
        secret: URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>()),
    }
}

/// The parts of a bearer key, or `None` when the `Authorization` header is not
/// a key at all.
pub fn parse_key(authorization: Option<&str>) -> Option<KeyParts> {
    let (scheme, token) = trim(authorization?).split_once(char::is_whitespace)?;
    let (lookup, secret) = token.trim_start().strip_prefix(KEY_PREFIX)?.split_once('_')?;
    let hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    let base64 = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    let known = scheme.eq_ignore_ascii_case("bearer")
        && lookup.len() == LOOKUP_LEN
        && lookup.bytes().all(hex)
        && secret.len() == SECRET_LEN
        && secret.bytes().all(base64);
    known.then(|| KeyParts { lookup: lookup.to_owned(), secret: secret.to_owned() })
}

/// The key's row when the secret matches, the key is neither revoked nor
/// expired and the account is not locked.
pub async fn verify_key(app: &App, parts: &KeyParts) -> Result<Option<KeyRow>> {
    #[derive(FromRow)]
    struct Stored {
        #[sqlx(flatten)]
        key: KeyRow,
        secret_hash: String,
        locked: bool,
    }
    let sql = format!(
        "select {COLUMNS}, k.secret_hash, u.disabled_at is not null as locked
         from api_keys k join users u on u.id = k.user_id where k.lookup = $1"
    );
    let row: Option<Stored> =
        db::query_as(AssertSqlSafe(sql)).bind(&parts.lookup).fetch_optional(&app.db).await?;
    let presented = hash_secret(&parts.secret);
    Ok(row
        .filter(|r| bool::from(r.secret_hash.as_bytes().ct_eq(presented.as_bytes())))
        .filter(|r| !r.locked && r.key.revoked_at.is_none() && r.key.expires_at > now_ms())
        .map(|r| r.key))
}

/// Writes `last_used_at` at most once a minute. A program that signed in stays
/// connected as long as it is used.
pub async fn touch_last_used(app: &App, key: &KeyRow) -> Result<()> {
    let now = now_ms();
    if key.last_used_at.is_some_and(|at| now - at < TOUCH_MS) {
        return Ok(());
    }
    db::query(
        "update api_keys set last_used_at = $2,
           expires_at = case when program is null then expires_at else $4 end
         where id = $1 and (last_used_at is null or last_used_at < $3)",
    )
    .bind(&key.id)
    .bind(now)
    .bind(now - TOUCH_MS)
    .bind(now + UNUSED_DAYS * DAY_MS)
    .execute(&app.db)
    .await?;
    Ok(())
}

/// Rights as stored: `read` always, the rest in a fixed order.
pub fn normalize_scopes(scopes: &[impl AsRef<str>]) -> Vec<ApiKeyScope> {
    let has = |scope: ApiKeyScope| scopes.iter().any(|s| s.as_ref() == scope.as_str());
    ApiKeyScope::ALL.into_iter().filter(|s| *s == ApiKeyScope::Read || has(*s)).collect()
}

/// The person may manage master data in the organisation of that membership
/// (specs/015 R2).
pub fn may_manage_master_data(role: Option<Role>, personal: bool) -> bool {
    role.is_some_and(|role| {
        let standing = Standing { role, solo: personal, has_org: true, superadmin: false };
        MASTERDATA_ABILITIES.into_iter().all(|ability| can(standing, ability))
    })
}

/// The key's window counts as unlimited only in a personal organisation
/// (specs/015 R1). An unlimited key is stored with the flag and 90 days (R2): a
/// pod of the previous release that changes the window keeps the flag but
/// writes other days, so only both together mean unlimited.
pub fn is_unlimited(key: &KeyRow, personal: bool) -> bool {
    personal && key.write_window_unlimited && key.write_window_days == PERSONAL_CEILING
}

/// An organisation of the person and what a key may do there.
#[derive(Clone, Debug, Default)]
pub struct OrgOption {
    pub id: String,
    pub name: String,
    pub personal: bool,
    pub allowed: bool,
    pub ceiling: i32,
    /// "Unbegrenzt" may be chosen: personal organisations only (specs/015).
    pub unlimited_allowed: bool,
    /// The right "Stammdaten" may be granted (specs/015 R2).
    pub masterdata_allowed: bool,
}

/// The person's organisations, whether keys are allowed there and their
/// ceiling (FR-005).
pub async fn key_options(app: &App, me: &Actor) -> Result<Vec<OrgOption>> {
    #[derive(FromRow)]
    struct Row {
        id: String,
        name: String,
        personal: bool,
        agent_access: bool,
        ceiling: i32,
        role: String,
    }
    let rows: Vec<Row> = db::query_as(
        "select o.id, o.name, o.kind = 'personal' as personal, o.agent_access,
                o.agent_write_window_max as ceiling, m.role
         from memberships m join organizations o on o.id = m.org_id
         where m.user_id = $1 and ($2::text is null or m.org_id = $2)
           -- One that opens only through its provider, when it is open.
           and (m.org_id = $3 or not exists
                (select 1 from org_providers p where p.org_id = m.org_id and p.required))
         order by personal desc, o.name",
    )
    .bind(&me.id)
    .bind(&me.only_org)
    .bind(&me.org_id)
    .fetch_all(&app.db)
    .await?;
    let option = |r: Row| OrgOption {
        allowed: r.personal || r.agent_access,
        ceiling: if r.personal { PERSONAL_CEILING } else { r.ceiling },
        unlimited_allowed: r.personal,
        masterdata_allowed: may_manage_master_data(Role::parse(&r.role), r.personal),
        id: r.id,
        name: r.name,
        personal: r.personal,
    };
    Ok(rows.into_iter().map(option).collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InactiveReason {
    /// The person has left the organisation.
    Membership,
    /// The organisation has switched agents off.
    AgentAccess,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiKeyState {
    Active,
    Expired,
    Revoked,
    Inactive(InactiveReason),
}

#[derive(Clone, Debug)]
pub struct KeyListItem {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub org_id: String,
    pub org_name: String,
    pub scopes: Vec<ApiKeyScope>,
    /// `None`: unbegrenzt (specs/015).
    pub write_window_days: Option<i32>,
    pub effective_window_days: Option<i32>,
    /// `None`: it has no end.
    pub expires_at: Option<i64>,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
    pub revoked_at: Option<i64>,
    pub state: ApiKeyState,
    pub program: Option<String>,
}

pub async fn list_keys(app: &App, me: &Actor) -> Result<Vec<KeyListItem>> {
    #[derive(FromRow)]
    struct Row {
        #[sqlx(flatten)]
        key: KeyRow,
        org_name: String,
        personal: bool,
        agent_access: bool,
        ceiling: i32,
        member: bool,
    }
    let sql = format!(
        "select {COLUMNS}, o.name as org_name, o.kind = 'personal' as personal, o.agent_access,
                o.agent_write_window_max as ceiling, m.user_id is not null as member
         from api_keys k join organizations o on o.id = k.org_id
         left join memberships m on m.user_id = k.user_id and m.org_id = k.org_id
         where k.user_id = $1 and ($2::text is null or k.org_id = $2) order by k.created_at desc, k.id desc"
    );
    let rows: Vec<Row> =
        db::query_as(AssertSqlSafe(sql)).bind(&me.id).bind(&me.only_org).fetch_all(&app.db).await?;
    let now = now_ms();
    let item = |r: Row| {
        let key = r.key;
        let state = if key.revoked_at.is_some() {
            ApiKeyState::Revoked
        } else if key.expires_at <= now {
            ApiKeyState::Expired
        } else if !r.member {
            ApiKeyState::Inactive(InactiveReason::Membership)
        } else if !r.personal && !r.agent_access {
            ApiKeyState::Inactive(InactiveReason::AgentAccess)
        } else {
            ApiKeyState::Active
        };
        let ceiling = if r.personal { PERSONAL_CEILING } else { r.ceiling };
        let days = (!is_unlimited(&key, r.personal)).then_some(key.write_window_days);
        KeyListItem {
            prefix: key.prefix(),
            scopes: normalize_scopes(&key.scopes),
            write_window_days: days,
            effective_window_days: days.map(|d| d.min(ceiling)),
            expires_at: key.ends_at(),
            state,
            id: key.id,
            name: key.name,
            org_id: key.org_id,
            org_name: r.org_name,
            created_at: key.created_at,
            last_used_at: key.last_used_at,
            revoked_at: key.revoked_at,
            program: key.program,
        }
    };
    Ok(rows.into_iter().map(item).collect())
}

fn clean_name(name: &str) -> Result<String> {
    let value = trim(name);
    if !(1..=60).contains(&utf16_len(value)) {
        return Err(Error::invalid(Text::new(
            "Der Name braucht 1 bis 60 Zeichen.",
            "The name needs 1 to 60 characters.",
        )));
    }
    Ok(value.to_owned())
}

/// The stored window, days and flag: a number of days, or `None` for
/// unbegrenzt, which keeps 90 days so the previous release reads at most 90
/// (specs/015 R1).
fn check_window(days: Option<i32>, option: &OrgOption) -> Result<(i32, bool)> {
    let Some(days) = days else {
        if !option.unlimited_allowed {
            return Err(Error::invalid(Text::new(
                "Ein unbegrenztes Schreibfenster gibt es nur in der persönlichen Organisation.",
                "Only the personal organisation has an unlimited write window.",
            )));
        }
        return Ok((PERSONAL_CEILING, true));
    };
    if !(0..=PERSONAL_CEILING).contains(&days) {
        return Err(Error::invalid(Text::new(
            "Das Schreibfenster muss zwischen 0 und 90 Tagen liegen.",
            "The write window must be between 0 and 90 days.",
        )));
    }
    if days > option.ceiling {
        return Err(Error::invalid(text!(
            "Deine Organisation erlaubt höchstens {} Tage.",
            "Your organisation allows {} days at most.",
            option.ceiling
        )));
    }
    Ok((days, false))
}

/// "Stammdaten" only where the person manages master data (specs/015 R2).
fn check_scopes(scopes: &[ApiKeyScope], option: &OrgOption) -> Result<Json<Vec<&'static str>>> {
    if scopes.contains(&ApiKeyScope::Masterdata) && !option.masterdata_allowed {
        return Err(Error::forbidden(Text::new(
            "Stammdaten darfst du in dieser Organisation nicht verwalten.",
            "You may not manage master data in this organisation.",
        )));
    }
    let names: Vec<&str> = scopes.iter().map(|s| s.as_str()).collect();
    Ok(Json(normalize_scopes(&names).into_iter().map(ApiKeyScope::as_str).collect()))
}

#[derive(Clone, Debug)]
pub struct NewKey {
    pub name: String,
    pub org_id: String,
    pub scopes: Vec<ApiKeyScope>,
    /// `None`: unbegrenzt.
    pub write_window_days: Option<i32>,
    /// One of [`EXPIRY_DAYS`]; `None`: no end.
    pub expires_in_days: Option<i32>,
}

pub struct CreatedKey {
    pub id: String,
    /// The whole key; it exists only here.
    pub key: String,
    pub prefix: String,
}

impl fmt::Debug for CreatedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CreatedKey {{ id: {:?}, prefix: {:?}, .. }}", self.id, self.prefix)
    }
}

/// A key that the person may have, looked at and not made yet.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Approved {
    user_id: String,
    org_id: String,
    name: String,
    pub(crate) scopes: Vec<String>,
    days: i32,
    unlimited: bool,
}

/// Looks at everything but the number of keys. `window` finds the stored window.
pub(crate) async fn approve(
    app: &App,
    me: &Actor,
    name: &str,
    org_id: &str,
    scopes: &[ApiKeyScope],
    window: impl FnOnce(&OrgOption) -> Result<(i32, bool)>,
) -> Result<Approved> {
    let options = key_options(app, me).await?;
    let option = options.iter().find(|o| o.id == org_id).ok_or_else(|| {
        Error::not_found(Text::new("Organisation nicht gefunden.", "Organisation not found."))
    })?;
    if !option.allowed {
        return Err(Error::forbidden(Text::new(
            "Agent-Zugriff ist in dieser Organisation ausgeschaltet.",
            "Agent access is turned off in this organisation.",
        )));
    }
    let name = clean_name(name)?;
    let (days, unlimited) = window(option)?;
    let scopes = check_scopes(scopes, option)?.0.into_iter().map(str::to_owned).collect();
    Ok(Approved { user_id: me.id.clone(), org_id: org_id.to_owned(), name, scopes, days, unlimited })
}

pub(crate) async fn has_room(db: &mut Connection, user_id: &str) -> Result<()> {
    let active: i64 = db::query_scalar(
        "select count(*) from api_keys where user_id = $1 and revoked_at is null and expires_at > $2",
    )
    .bind(user_id)
    .bind(now_ms())
    .fetch_one(db)
    .await?;
    if active >= MAX_ACTIVE_KEYS {
        return Err(Error::conflict(text!(
            "Höchstens {MAX_ACTIVE_KEYS} Verbindungen und Schlüssel; trenne zuerst eine alte.",
            "{MAX_ACTIVE_KEYS} connections and keys at most; disconnect an old one first."
        )));
    }
    Ok(())
}

pub(crate) async fn make_key(
    app: &App,
    approved: &Approved,
    valid_days: Option<i64>,
    program: Option<&str>,
) -> Result<CreatedKey> {
    let now = now_ms();
    let mut tx = app.db.begin().await?;
    // One at a time per person: two calls at once must not both be the twentieth.
    db::lock(&mut tx, &[format!("api-keys:{}", approved.user_id)]).await?;
    has_room(&mut tx, &approved.user_id).await?;
    let parts = generate_key();
    let id = new_id("key");
    db::query(
        "insert into api_keys (id, user_id, org_id, name, lookup, secret_hash, scopes, write_window_days,
                               write_window_unlimited, expires_at, created_at, program)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(&id)
    .bind(&approved.user_id)
    .bind(&approved.org_id)
    .bind(&approved.name)
    .bind(&parts.lookup)
    .bind(hash_secret(&parts.secret))
    .bind(Json(&approved.scopes))
    .bind(approved.days)
    .bind(approved.unlimited)
    .bind(valid_days.map_or(NEVER, |days| now + days * DAY_MS))
    .bind(now)
    .bind(program)
    .execute(&mut *tx)
    .await?;
    let org: String = db::query_scalar("select name from organizations where id = $1")
        .bind(&approved.org_id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    let told = json!({ "name": approved.name, "org": org });
    tell_owner(app, &approved.user_id, NotificationType::AccountKey, told).await;
    Ok(CreatedKey { id, key: parts.key(), prefix: format!("{KEY_PREFIX}{}", parts.lookup) })
}

pub(crate) fn invalid_lifetime() -> Error {
    Error::invalid(Text::new("Ungültige Laufzeit.", "Invalid lifetime."))
}

pub async fn create_key(app: &App, me: &Actor, input: &NewKey) -> Result<CreatedKey> {
    if input.expires_in_days.is_some_and(|days| !EXPIRY_DAYS.contains(&days)) {
        return Err(invalid_lifetime());
    }
    let approved = approve(app, me, &input.name, &input.org_id, &input.scopes, |option| {
        check_window(input.write_window_days, option)
    })
    .await?;
    make_key(app, &approved, input.expires_in_days.map(i64::from), None).await
}

async fn own_key(app: &App, me: &Actor, id: &str) -> Result<KeyRow> {
    let sql = format!(
        "select {COLUMNS} from api_keys k
         where k.id = $1 and k.user_id = $2 and ($3::text is null or k.org_id = $3)"
    );
    db::query_as(AssertSqlSafe(sql))
        .bind(id)
        .bind(&me.id)
        .bind(&me.only_org)
        .fetch_optional(&app.db)
        .await?
        .ok_or_else(|| Error::not_found(Text::new("Schlüssel nicht gefunden.", "Key not found.")))
}

/// What is `None` stays.
#[derive(Clone, Debug, Default)]
pub struct KeyPatch {
    pub name: Option<String>,
    pub scopes: Option<Vec<ApiKeyScope>>,
    /// `Some(None)`: unbegrenzt.
    pub write_window_days: Option<Option<i32>>,
}

pub async fn update_key(app: &App, me: &Actor, id: &str, patch: &KeyPatch) -> Result<()> {
    let key = own_key(app, me, id).await?;
    if key.revoked_at.is_some() {
        return Err(Error::conflict(Text::new("Der Schlüssel ist widerrufen.", "The key is revoked.")));
    }
    let name = patch.name.as_deref().map(clean_name).transpose()?;
    let (mut scopes, mut window) = (None, None);
    if patch.scopes.is_some() || patch.write_window_days.is_some() {
        // Without a membership nothing may be widened.
        let options = key_options(app, me).await?;
        let option = options.into_iter().find(|o| o.id == key.org_id).unwrap_or_default();
        scopes = patch.scopes.as_deref().map(|s| check_scopes(s, &option)).transpose()?;
        window = patch.write_window_days.map(|days| check_window(days, &option)).transpose()?;
    }
    db::query(
        "update api_keys set name = coalesce($2, name), scopes = coalesce($3, scopes),
           write_window_days = coalesce($4, write_window_days),
           write_window_unlimited = coalesce($5, write_window_unlimited)
         where id = $1",
    )
    .bind(id)
    .bind(name)
    .bind(scopes)
    .bind(window.map(|(days, _)| days))
    .bind(window.map(|(_, unlimited)| unlimited))
    .execute(&app.db)
    .await?;
    Ok(())
}

pub async fn revoke_key(app: &App, me: &Actor, id: &str) -> Result<()> {
    if own_key(app, me, id).await?.revoked_at.is_none() {
        db::query("update api_keys set revoked_at = $2 where id = $1")
            .bind(id)
            .bind(now_ms())
            .execute(&app.db)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_key_is_a_key() {
        let made = generate_key();
        let key = made.key();
        let parsed = parse_key(Some(&format!(" bearer   {key} "))).unwrap();
        assert_eq!((&parsed.lookup, &parsed.secret), (&made.lookup, &made.secret));
        assert!(!format!("{parsed:?}").contains(&made.secret));
        for bad in [
            key.clone(),
            format!("Basic {key}"),
            format!("Bearer {key}x"),
            format!("Bearer {key} x"),
            format!("Bearer {}", &key[..key.len() - 1]),
            format!("Bearer {}", key.replacen("atk_", "pgk_", 1)),
            format!("Bearer atk_{}_{}", "A".repeat(16), made.secret),
            format!("Bearer atk_{}_{}", made.lookup, "ä".repeat(43)),
            "Bearer".into(),
        ] {
            assert!(parse_key(Some(&bad)).is_none(), "{bad}");
        }
        assert!(parse_key(None).is_none());
    }

    #[test]
    fn read_always_and_a_fixed_order() {
        use ApiKeyScope::*;
        assert_eq!(normalize_scopes(&["masterdata", "describe", "admin"]), [Read, Describe, Masterdata]);
        assert_eq!(normalize_scopes(&[""; 0]), [Read]);
    }
}
