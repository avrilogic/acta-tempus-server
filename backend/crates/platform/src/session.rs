//! The signed-in person. The cookie carries a token, `sessions.id` its SHA-256
//! (migration 0013): nobody signs in with a copy of the database.

use acta_rules::permissions::{self, Ability, Role, Standing};
use sha2::{Digest, Sha256};

use crate::db::{self, AssertSqlSafe, FromRow, Pool};
use crate::{Error, Result, now_ms};

pub const SESSION_COOKIE: &str = "session_token";
pub const SESSION_DURATION_MS: i64 = 30 * 24 * 60 * 60 * 1000;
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
}

impl Actor {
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

    /// Refuses with an empty message, as `error(403)` does.
    pub fn require(&self, ability: Ability) -> Result<()> {
        if self.can(ability) { Ok(()) } else { Err(Error::forbidden("")) }
    }

    /// The active organisation; what needs one is refused without.
    pub fn org(&self) -> Result<&str> {
        self.org_id.as_deref().ok_or_else(|| Error::forbidden(""))
    }
}

/// The session of a call: its stored id (not the token) and its end.
#[derive(Clone, Debug)]
pub struct Session {
    pub id: String,
    pub expires_at: i64,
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
            id: r.id,
            email: r.email,
            username: r.username,
            first_name: r.first_name,
            last_name: r.last_name,
            is_superadmin: r.is_superadmin,
            initials: r.initials,
            color: r.color,
            job_title: r.job_title,
        }
    }
}

const ACTOR: &str = "u.id, u.email, u.username, u.first_name, u.last_name, u.is_superadmin, u.org_id,
    u.initials, u.color, u.job_title, u.locale, m.role as member_role, o.kind as org_kind";
const ACTIVE_MEMBERSHIP: &str = "left join memberships m on m.user_id = u.id and m.org_id = u.org_id
    left join organizations o on o.id = m.org_id";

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
    }
    let now = now_ms();
    let id = session_id_of(token);
    let sql = format!(
        "select {ACTOR}, s.expires_at from sessions s join users u on u.id = s.user_id {ACTIVE_MEMBERSHIP}
         where s.id = $1 and s.expires_at > $2 and u.disabled_at is null"
    );
    let row: Option<Row> = db::query_as(AssertSqlSafe(sql)).bind(&id).bind(now).fetch_optional(db).await?;
    let Some(row) = row else { return Ok(None) };
    let mut expires_at = row.expires_at;
    let renewed = expires_at - now < SESSION_REFRESH_MS;
    if renewed {
        expires_at = now + SESSION_DURATION_MS;
        db::query("update sessions set expires_at = $2 where id = $1")
            .bind(&id)
            .bind(expires_at)
            .execute(db)
            .await?;
    }
    Ok(Some((row.actor.into(), Session { id, expires_at, renewed })))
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
