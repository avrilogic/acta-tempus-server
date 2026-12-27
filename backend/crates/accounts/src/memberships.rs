//! The organisations of an account (docu/feat/collaboration O1). `users.org_id` is the active one; the role
//! in it reaches the [`Actor`](acta_platform::Actor) through `platform::session`.

use acta_platform::db::{self, Connection, FromRow};
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::i18n::Text;
use acta_rules::permissions::Role;
use serde::Deserialize;

pub const LAST_ORGADMIN: Text = Text::new(
    "Die Organisation braucht mindestens einen Org-Admin.",
    "The organisation needs at least one org admin.",
);
pub const NOT_MEMBER: Text =
    Text::new("Kein Mitglied dieser Organisation.", "Not a member of this organisation.");
pub const SWITCH_BLOCKED_TIMER: Text = Text::new(
    "Die Stoppuhr läuft noch in der aktuellen Organisation. Stoppe sie, bevor du wechselst.",
    "The timer is still running in the current organisation. Stop it before you switch.",
);
pub const SWITCH_BLOCKED_ATTENDANCE: Text = Text::new(
    "Du bist in der aktuellen Organisation noch eingestempelt. Stempel aus, bevor du wechselst.",
    "You are still clocked in in the current organisation. Clock out before you switch.",
);

/// The role a team organisation hands out: org admin only when asked for.
pub fn team_role(role: Option<Role>) -> Role {
    if role == Some(Role::Orgadmin) { Role::Orgadmin } else { Role::Member }
}

#[derive(Clone, Debug, FromRow, Deserialize)]
pub struct Membership {
    pub org_id: String,
    pub name: String,
    pub slug: String,
    pub kind: String,
    pub primary_color: String,
    pub role: String,
    pub joined_at: i64,
}

/// Every organisation of an account, for the switcher.
pub async fn list_memberships(app: &App, me: &Actor) -> Result<Vec<Membership>> {
    Ok(db::query_as(
        "select o.id as org_id, o.name, o.slug, o.kind, o.primary_color, m.role, m.created_at as joined_at
         from memberships m join organizations o on o.id = m.org_id
         where m.user_id = $1 and ($2::text is null or m.org_id = $2) order by o.name asc",
    )
    .bind(&me.id)
    .bind(&me.only_org)
    .fetch_all(&app.db)
    .await?)
}

/// The role of an account in an organisation; `None` when it is no member.
pub async fn get_membership(app: &App, user_id: &str, org_id: &str) -> Result<Option<Role>> {
    let role: Option<String> =
        db::query_scalar("select role from memberships where user_id = $1 and org_id = $2")
            .bind(user_id)
            .bind(org_id)
            .fetch_optional(&app.db)
            .await?;
    Ok(role.map(|r| Role::parse(&r).unwrap_or(Role::Member)))
}

/// Whether the account belongs to another organisation than this one as well.
pub async fn belongs_elsewhere(app: &App, user_id: &str, org_id: &str) -> Result<bool> {
    Ok(db::query_scalar("select exists(select 1 from memberships where user_id = $1 and org_id <> $2)")
        .bind(user_id)
        .bind(org_id)
        .fetch_one(&app.db)
        .await?)
}

/// Refuses to change what the whole account has, its name for example, in a
/// session that opens one organisation only while others see it too.
pub async fn may_change_account(app: &App, me: &Actor) -> Result<()> {
    match &me.only_org {
        Some(org_id) if belongs_elsewhere(app, &me.id, org_id).await? => me.whole(),
        _ => Ok(()),
    }
}

/// Whether a membership here has ended before: only an invitation brings them
/// back, not what the provider of the organisation says.
pub async fn was_member(app: &App, user_id: &str, org_id: &str) -> Result<bool> {
    Ok(db::query_scalar("select exists(select 1 from former_memberships where user_id = $1 and org_id = $2)")
        .bind(user_id)
        .bind(org_id)
        .fetch_one(&app.db)
        .await?)
}

/// Adds a membership; joining twice keeps the first one (I6). The account's
/// active organisation moves to the new one when `activate` is set or when it
/// has none yet. Returns whether a membership was created.
pub async fn add_membership(
    tx: &mut Connection,
    user_id: &str,
    org_id: &str,
    role: Role,
    activate: bool,
) -> Result<bool> {
    let now = now_ms();
    let inserted = db::query(
        "insert into memberships (user_id, org_id, role, created_at) values ($1, $2, $3, $4)
         on conflict do nothing",
    )
    .bind(user_id)
    .bind(org_id)
    .bind(role.as_str())
    .bind(now)
    .execute(&mut *tx)
    .await?;
    db::query("update users set org_id = $2, updated_at = $3 where id = $1 and ($4 or org_id is null)")
        .bind(user_id)
        .bind(org_id)
        .bind(now)
        .bind(activate)
        .execute(tx)
        .await?;
    Ok(inserted > 0)
}

/// What became of a change to a membership; each caller has its own words for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Change {
    Done,
    NotMember,
    LastAdmin,
}

/// Locks a membership and returns its role.
async fn lock_role(tx: &mut Connection, org_id: &str, user_id: &str) -> Result<Option<String>> {
    Ok(db::query_scalar("select role from memberships where org_id = $1 and user_id = $2 for update")
        .bind(org_id)
        .bind(user_id)
        .fetch_optional(tx)
        .await?)
}

/// Locks the org admins of an organisation; true if someone other than `user_id` stays.
async fn another_orgadmin(tx: &mut Connection, org_id: &str, user_id: &str) -> Result<bool> {
    let admins: Vec<String> = db::query_scalar(
        "select user_id from memberships where org_id = $1 and role = 'orgadmin' for update",
    )
    .bind(org_id)
    .fetch_all(tx)
    .await?;
    Ok(admins.iter().any(|id| id != user_id))
}

/// Changes a member's role; the last org admin cannot be demoted (O7).
pub async fn set_member_role(app: &App, org_id: &str, user_id: &str, role: Role) -> Result<Change> {
    let mut tx = app.db.begin().await?;
    let current = match lock_role(&mut tx, org_id, user_id).await? {
        None => return Ok(Change::NotMember),
        Some(role) if role == Role::Solo.as_str() => return Ok(Change::NotMember),
        Some(role) => role,
    };
    if current == Role::Orgadmin.as_str()
        && role != Role::Orgadmin
        && !another_orgadmin(&mut tx, org_id, user_id).await?
    {
        return Ok(Change::LastAdmin);
    }
    db::query("update memberships set role = $3 where org_id = $1 and user_id = $2")
        .bind(org_id)
        .bind(user_id)
        .bind(team_role(Some(role)).as_str())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Change::Done)
}

/// Ends a membership; the account and its bookings stay (plan E4). An account
/// whose active organisation this was moves to another of its organisations.
pub async fn remove_membership(app: &App, org_id: &str, user_id: &str) -> Result<Change> {
    let mut tx = app.db.begin().await?;
    let Some(current) = lock_role(&mut tx, org_id, user_id).await? else {
        return Ok(Change::NotMember);
    };
    if current == Role::Orgadmin.as_str() && !another_orgadmin(&mut tx, org_id, user_id).await? {
        return Ok(Change::LastAdmin);
    }
    db::query("delete from memberships where org_id = $1 and user_id = $2")
        .bind(org_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    db::query(
        "insert into former_memberships (user_id, org_id, ended_at) values ($1, $2, $3)
         on conflict (user_id, org_id) do update set ended_at = excluded.ended_at",
    )
    .bind(user_id)
    .bind(org_id)
    .bind(now_ms())
    .execute(&mut *tx)
    .await?;
    reassign_active_org(&mut tx, Some(&[user_id.to_owned()]), org_id).await?;
    tx.commit().await?;
    Ok(Change::Done)
}

/// Accounts (`None`: all) whose active organisation was `org_id` move to
/// another membership, or to none.
pub async fn reassign_active_org(
    tx: &mut Connection,
    user_ids: Option<&[String]>,
    org_id: &str,
) -> Result<()> {
    db::query(
        "update users as u set
           org_id = (select m.org_id from memberships m where m.user_id = u.id and m.org_id <> $1
                     order by m.created_at limit 1),
           updated_at = $2
         where u.org_id = $1 and ($3::text[] is null or u.id = any($3))",
    )
    .bind(org_id)
    .bind(now_ms())
    .bind(user_ids)
    .execute(tx)
    .await?;
    Ok(())
}

/// Refused while a timer or an open attendance record belongs to another
/// organisation than `org_id` (plan E3).
pub async fn may_switch_to(app: &App, user_id: &str, org_id: &str) -> Result<()> {
    let (timer, clocked_in): (bool, bool) = db::query_as(
        "select exists(select 1 from active_timers where user_id = $1 and org_id <> $2),
                exists(select 1 from attendance_records where user_id = $1 and org_id <> $2
                       and clocked_out is null and not unresolved)",
    )
    .bind(user_id)
    .bind(org_id)
    .fetch_one(&app.db)
    .await?;
    if timer {
        return Err(Error::conflict(SWITCH_BLOCKED_TIMER));
    }
    if clocked_in {
        return Err(Error::conflict(SWITCH_BLOCKED_ATTENDANCE));
    }
    Ok(())
}

/// Makes `org_id` the account's active organisation, see [`may_switch_to`].
pub async fn switch_active_org(app: &App, user_id: &str, org_id: &str) -> Result<()> {
    if get_membership(app, user_id, org_id).await?.is_none() {
        return Err(Error::forbidden(NOT_MEMBER));
    }
    may_switch_to(app, user_id, org_id).await?;
    db::query("update users set org_id = $2, updated_at = $3 where id = $1")
        .bind(user_id)
        .bind(org_id)
        .bind(now_ms())
        .execute(&app.db)
        .await?;
    Ok(())
}

/// Somebody of an organisation as the app shows them; never the password hash.
#[derive(Clone, Debug, FromRow)]
pub struct Person {
    pub id: String,
    pub email: String,
    pub username: String,
    pub first_name: String,
    pub last_name: String,
    pub is_superadmin: bool,
    pub initials: String,
    pub color: String,
    pub job_title: String,
    /// `None`: has left, but has bookings here.
    pub member_role: Option<String>,
}

impl Person {
    pub fn is_member(&self) -> bool {
        self.member_role.is_some()
    }
    pub fn role(&self) -> Role {
        self.member_role.as_deref().and_then(Role::parse).unwrap_or(Role::Member)
    }
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }
}

/// People of an organisation by name: members with their role, plus former
/// members who still have bookings there — their names must stay in the reports
/// (plan E4).
pub async fn org_people(app: &App, org_id: &str) -> Result<Vec<Person>> {
    // The bookings are looked up only for accounts that are no members: reading
    // those of the whole organisation takes as long as it has history.
    Ok(db::query_as(
        "with former as (
           select u.id from users u
           where not exists (select 1 from memberships m where m.user_id = u.id and m.org_id = $1)
             and exists (select 1 from time_entries t join projects p on p.id = t.project_id
                         where t.user_id = u.id and p.org_id = $1))
         select u.id, u.email, u.username, u.first_name, u.last_name, u.is_superadmin, u.initials, u.color,
                u.job_title, m.role as member_role
         from users u left join memberships m on m.user_id = u.id and m.org_id = $1
         where m.org_id is not null or u.id in (select id from former)
         order by u.first_name, u.last_name",
    )
    .bind(org_id)
    .fetch_all(&app.db)
    .await?)
}

/// The members among [`org_people`], without looking at any booking.
pub async fn org_members(app: &App, org_id: &str) -> Result<Vec<Person>> {
    Ok(db::query_as(
        "select u.id, u.email, u.username, u.first_name, u.last_name, u.is_superadmin, u.initials, u.color,
                u.job_title, m.role as member_role
         from memberships m join users u on u.id = m.user_id
         where m.org_id = $1
         order by u.first_name, u.last_name",
    )
    .bind(org_id)
    .fetch_all(&app.db)
    .await?)
}
