//! The signed-in person. The cookie carries a token, `sessions.id` its SHA-256
//! (migration 0013): nobody signs in with a copy of the database.

use acta_rules::i18n::Text;
use acta_rules::permissions::{self, Ability, Role, Standing};
use sha2::{Digest, Sha256};

use crate::db::{self, AssertSqlSafe, FromRow, Pool};
use crate::{Error, Result, now_ms};

pub const SESSION_COOKIE: &str = "session_token";
pub const SESSION_DURATION_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// So long an organisation stays open after a visit to its provider (specs/020 FR-006).
pub const PROVIDER_MS: i64 = 12 * 60 * 60 * 1000;
const ONLY_THIS_ORG: Text = Text::new(
    "Du bist über deine Organisation angemeldet. Dafür melde dich bitte mit deinem eigenen Passwort an.",
    "You are signed in through your organisation. For this, please sign in with your own password.",
);
/// Renewed when less than this is left.
const SESSION_REFRESH_MS: i64 = 15 * 24 * 60 * 60 * 1000;

/// The account with the role it holds in its active organisation
/// (`locals.user`). Role, kind and organisation come from the membership, not
/// from `users`: a removed membership leaves the account without an
/// organisation on the next request.
#[derive(Clone, Debug)]
pub struct Actor {
    pub id: String,
    pub email: String,
    pub username: String,
    pub first_name: String,
    pub last_name: String,
    pub role: Role,
    pub is_superadmin: bool,
    /// `accountKind === 'solo'`: the active organisation is a personal one.
    pub solo: bool,
    pub org_id: Option<String>,
    pub initials: String,
    pub color: String,
    pub job_title: String,
    pub locale: Option<String>,
    /// What the active organisation speaks to those who chose no language.
    pub org_locale: Option<String>,
    /// The provider of this organisation opened the session: it opens nothing
    /// else of the account (specs/020 D2).
    pub only_org: Option<String>,
    /// The active organisation when it opens only through its provider and the
    /// session has not been there. `org_id` is empty then.
    pub closed_org: Option<String>,
}

impl Actor {
    /// Refuses in a session that opens one organisation only.
    pub fn whole(&self) -> Result<()> {
        if self.only_org.is_none() { Ok(()) } else { Err(Error::forbidden(ONLY_THIS_ORG)) }
    }

    pub fn can(&self, ability: Ability) -> bool {
        permissions::can(
            Standing {
                role: self.role,
                solo: self.solo,
                has_org: self.org_id.is_some(),
                superadmin: self.is_superadmin,
            },
            ability,
        )
    }

    /// The active organisation needs its provider first.
    fn close(&mut self) {
        self.closed_org = self.org_id.take();
        self.role = Role::Member;
        self.solo = false;
    }

    /// Refuses with an empty message, as `error(403)` does.
    pub fn require(&self, ability: Ability) -> Result<()> {
        if self.can(ability) { Ok(()) } else { Err(Error::forbidden(Text::NONE)) }
    }

    /// The active organisation; what needs one is refused without.
    pub fn org(&self) -> Result<&str> {
        self.org_id.as_deref().ok_or_else(|| Error::forbidden(Text::NONE))
    }
}

/// The session of a call: its stored id (not the token) and its end.
#[derive(Clone, Debug)]
pub struct Session {
    pub id: String,
    pub expires_at: i64,
    pub created_at: i64,
    /// This call moved its end, so the cookie has to follow.
    pub renewed: bool,
}

#[derive(FromRow)]
struct ActorRow {
    id: String,
    email: String,
    username: String,
    first_name: String,
    last_name: String,
    is_superadmin: bool,
    org_id: Option<String>,
    initials: String,
    color: String,
    job_title: String,
    locale: Option<String>,
    org_locale: Option<String>,
    member_role: Option<String>,
    org_kind: Option<String>,
}

impl From<ActorRow> for Actor {
    fn from(r: ActorRow) -> Self {
        Actor {
            role: r.member_role.as_deref().and_then(Role::parse).unwrap_or(Role::Member),
            solo: r.org_kind.as_deref() == Some("personal"),
            org_id: r.member_role.is_some().then_some(r.org_id).flatten(),
            locale: r.locale.filter(|l| l == "de" || l == "en"),
            org_locale: r.org_locale,
            id: r.id,
            email: r.email,
            username: r.username,
            first_name: r.first_name,
            last_name: r.last_name,
            is_superadmin: r.is_superadmin,
            initials: r.initials,
            color: r.color,
            job_title: r.job_title,
            only_org: None,
            closed_org: None,
        }
    }
}

const ACTOR: &str = "u.id, u.email, u.username, u.first_name, u.last_name, u.is_superadmin, m.org_id,
    u.initials, u.color, u.job_title, u.locale, m.role as member_role, o.kind as org_kind,
    o.default_locale as org_locale";
const ACTIVE_MEMBERSHIP: &str = "left join memberships m on m.user_id = u.id and m.org_id = u.org_id
    left join organizations o on o.id = m.org_id";
/// The same for a session: one of a provider has its organisation, whatever is
/// active elsewhere.
const MEMBERSHIP_OF_SESSION: &str = "left join memberships m on m.user_id = u.id
      and m.org_id = coalesce(s.scope_org_id, u.org_id)
    left join organizations o on o.id = m.org_id
    left join org_providers p on p.org_id = m.org_id and p.required and s.scope_org_id is null
    left join session_proofs sp on sp.session_id = s.id and sp.org_id = m.org_id and sp.until > $2";

/// `sessions.id` of a token.
pub fn session_id_of(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// The account as a call would see it, e.g. right after signing in, or of an API key.
pub async fn load_actor(db: &Pool, user_id: &str) -> Result<Option<Actor>> {
    let sql = format!("select {ACTOR} from users u {ACTIVE_MEMBERSHIP} where u.id = $1");
    let row: Option<ActorRow> = db::query_as(AssertSqlSafe(sql)).bind(user_id).fetch_optional(db).await?;
    Ok(row.map(Actor::from))
}

/// The account and session behind a cookie. Locking an account deletes its
/// sessions; `disabled_at` here is the second bolt, e.g. for a lock set by hand
/// in the database.
pub async fn validate_session(db: &Pool, token: &str) -> Result<Option<(Actor, Session)>> {
    #[derive(FromRow)]
    struct Row {
        #[sqlx(flatten)]
        actor: ActorRow,
        expires_at: i64,
        created_at: i64,
        scope_org_id: Option<String>,
        closed: bool,
    }
    let now = now_ms();
    let id = session_id_of(token);
    let sql = format!(
        "select {ACTOR}, s.expires_at, s.created_at, s.scope_org_id,
                p.org_id is not null and sp.until is null as closed
         from sessions s join users u on u.id = s.user_id {MEMBERSHIP_OF_SESSION}
         where s.id = $1 and s.expires_at > $2 and u.disabled_at is null
           and (s.scope_org_id is null or m.org_id is not null)"
    );
    let row: Option<Row> = db::query_as(AssertSqlSafe(sql)).bind(&id).bind(now).fetch_optional(db).await?;
    let Some(row) = row else { return Ok(None) };
    let mut expires_at = row.expires_at;
    // One of a provider is not renewed: the provider is asked again.
    let renewed = row.scope_org_id.is_none() && expires_at - now < SESSION_REFRESH_MS;
    if renewed {
        expires_at = now + SESSION_DURATION_MS;
        db::query("update sessions set expires_at = $2 where id = $1")
            .bind(&id)
            .bind(expires_at)
            .execute(db)
            .await?;
    }
    let mut actor = Actor::from(row.actor);
    if row.closed {
        actor.close();
    }
    // Its administrators can come as any of their people: no platform with it.
    actor.is_superadmin &= row.scope_org_id.is_none();
    actor.only_org = row.scope_org_id;
    let session = Session { id, expires_at, created_at: row.created_at, renewed };
    Ok(Some((actor, session)))
}

/// The account anew after it was changed, in the same session.
pub async fn reload_actor(db: &Pool, before: &Actor) -> Result<Option<Actor>> {
    let mut actor = load_actor(db, &before.id).await?;
    if let Some(actor) = &mut actor {
        if before.closed_org.is_some() {
            actor.close();
        }
        actor.is_superadmin &= before.only_org.is_none();
        actor.only_org.clone_from(&before.only_org);
    }
    Ok(actor)
}

/// Whether a session (by its stored id) is still open; for live streams.
pub async fn session_exists(db: &Pool, id: &str) -> Result<bool> {
    let row: Option<(i32,)> = db::query_as("select 1 from sessions where id = $1 and expires_at > $2")
        .bind(id)
        .bind(now_ms())
        .fetch_optional(db)
        .await?;
    Ok(row.is_some())
}
