//! E-mail invitations and join links (docu/feat/collaboration I1–I7, plan
//! E6). An e-mail invitation is single-use and bound to
//! its address; a join link has an optional expiry and use limit.

use acta_platform::db::{self, FromRow};
use acta_platform::events::UserEvent;
use acta_platform::ids::new_id;
use acta_platform::notifications::{NotifyOptions, mark_read_by_key, notify, org_admin_ids};
use acta_platform::platform_settings::get_platform_settings;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::i18n::Text;
use acta_rules::notifications::NotificationType;
use acta_rules::permissions::Role;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::json;

use crate::memberships::{add_membership, team_role};
use crate::org::org_name;
use crate::seats::{claim_seat, has_seat, seat_for};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
pub const EMAIL_INVITE_TTL_MS: i64 = 14 * DAY_MS;
pub const ALREADY_MEMBER: Text = Text::new(
    "Diese Person ist bereits Mitglied der Organisation.",
    "This person is a member of the organisation already.",
);

#[derive(Clone, Debug, FromRow)]
pub struct Invite {
    pub id: String,
    pub org_id: String,
    /// The secret part of /join/<token>.
    pub token: String,
    /// `None`: a join link.
    pub email: Option<String>,
    pub role: String,
    pub label: String,
    pub created_by: Option<String>,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub max_uses: Option<i32>,
    pub use_count: i32,
    pub revoked_at: Option<i64>,
    pub declined_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InviteStatus {
    Pending,
    Accepted,
    Declined,
    Revoked,
    Expired,
    UsedUp,
}

impl InviteStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            InviteStatus::Pending => "pending",
            InviteStatus::Accepted => "accepted",
            InviteStatus::Declined => "declined",
            InviteStatus::Revoked => "revoked",
            InviteStatus::Expired => "expired",
            InviteStatus::UsedUp => "used-up",
        }
    }
}

impl Invite {
    pub fn role(&self) -> Role {
        team_role(Role::parse(&self.role))
    }

    pub fn status(&self) -> InviteStatus {
        if self.revoked_at.is_some() {
            InviteStatus::Revoked
        } else if self.declined_at.is_some() {
            InviteStatus::Declined
        } else if self.max_uses.is_some_and(|max| self.use_count >= max) {
            if self.email.is_some() { InviteStatus::Accepted } else { InviteStatus::UsedUp }
        } else if self.expires_at.is_some_and(|end| end <= now_ms()) {
            InviteStatus::Expired
        } else {
            InviteStatus::Pending
        }
    }
}

fn invite_key(invite_id: &str) -> String {
    format!("invite:{invite_id}")
}

fn new_token() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 24]>())
}

fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

const MEMBERS_PAGE: Option<&str> = Some("/settings/users");

/// Invites `email` with `role`. A still pending invitation for the same address
/// is replaced, so the newest link is the valid one. An existing account is
/// notified in the app (I1).
pub async fn create_email_invite(
    app: &App,
    org_id: &str,
    email: &str,
    role: Role,
    created_by: &Actor,
) -> Result<Invite> {
    let email = normalize_email(email);
    let account: Option<(String, bool)> = db::query_as(
        "select u.id, exists(select 1 from memberships m where m.user_id = u.id and m.org_id = $2)
         from users u where u.email = $1",
    )
    .bind(&email)
    .bind(org_id)
    .fetch_optional(&app.db)
    .await?;
    if account.as_ref().is_some_and(|(_, member)| *member) {
        return Err(Error::conflict(ALREADY_MEMBER));
    }

    let seats = get_platform_settings(app).await?.org_seats;
    let now = now_ms();
    let mut tx = app.db.begin().await?;
    db::query(
        "update org_invites set revoked_at = $3
         where org_id = $1 and email = $2 and revoked_at is null and declined_at is null and use_count = 0",
    )
    .bind(org_id)
    .bind(&email)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    claim_seat(&mut tx, org_id, seats).await?;
    let invite: Invite = db::query_as(
        "insert into org_invites (id, org_id, token, email, role, created_by, created_at, expires_at, max_uses)
         values ($1, $2, $3, $4, $5, $6, $7, $8, 1) returning *",
    )
    .bind(new_id("inv"))
    .bind(org_id)
    .bind(new_token())
    .bind(&email)
    .bind(team_role(Some(role)).as_str())
    .bind(&created_by.id)
    .bind(now)
    .bind(now + EMAIL_INVITE_TTL_MS)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    if let Some((user_id, _)) = account {
        let inviter = format!("{} {}", created_by.first_name, created_by.last_name);
        let org = org_name(app, org_id).await?;
        notify_invited(app, user_id, &org, &inviter, &invite.id, &invite.token, &invite.role).await?;
    }
    Ok(invite)
}

async fn notify_invited(
    app: &App,
    user_id: String,
    org: &str,
    inviter: &str,
    invite_id: &str,
    token: &str,
    role: &str,
) -> Result<()> {
    notify(
        app,
        &[user_id],
        NotificationType::InviteReceived,
        json!({ "org": org, "inviter": inviter, "role": role, "inviteId": invite_id }),
        NotifyOptions {
            link: Some(&format!("/join/{token}")),
            dedupe_key: Some(&invite_key(invite_id)),
            ..Default::default()
        },
    )
    .await?;
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub struct NewLink<'a> {
    pub role: Role,
    pub label: &'a str,
    /// `None` = never.
    pub expires_in_days: Option<i32>,
    /// `None` = unlimited.
    pub max_uses: Option<i32>,
}

pub async fn create_join_link(
    app: &App,
    org_id: &str,
    link: &NewLink<'_>,
    created_by: &str,
) -> Result<Invite> {
    let now = now_ms();
    Ok(db::query_as(
        "insert into org_invites (id, org_id, token, role, label, created_by, created_at, expires_at, max_uses)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9) returning *",
    )
    .bind(new_id("inv"))
    .bind(org_id)
    .bind(new_token())
    .bind(team_role(Some(link.role)).as_str())
    .bind(link.label)
    .bind(created_by)
    .bind(now)
    .bind(link.expires_in_days.map(|days| now + i64::from(days) * DAY_MS))
    .bind(link.max_uses)
    .fetch_one(&app.db)
    .await?)
}

/// False when the organisation has no such invitation, or it is withdrawn already.
pub async fn revoke_invite(app: &App, org_id: &str, id: &str) -> Result<bool> {
    let done = db::query(
        "update org_invites set revoked_at = $3 where id = $1 and org_id = $2 and revoked_at is null",
    )
    .bind(id)
    .bind(org_id)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    Ok(done > 0)
}

/// Invitations and links of an organisation for its members page, newest first.
pub async fn list_invites(app: &App, org_id: &str) -> Result<Vec<Invite>> {
    Ok(db::query_as(
        "select * from org_invites where org_id = $1 and revoked_at is null order by created_at desc",
    )
    .bind(org_id)
    .fetch_all(&app.db)
    .await?)
}

/// An invitation with what the join page shows about it.
#[derive(Clone, Debug, FromRow)]
pub struct FoundInvite {
    #[sqlx(flatten)]
    pub invite: Invite,
    pub org_name: String,
    pub org_kind: String,
    pub org_color: String,
    /// Full name.
    pub inviter: Option<String>,
}

impl FoundInvite {
    /// A personal organisation takes nobody in, whatever a link says.
    pub fn is_personal(&self) -> bool {
        self.org_kind == "personal"
    }
}

pub async fn find_invite(app: &App, token: &str) -> Result<Option<FoundInvite>> {
    if token.is_empty() || token.len() > 64 {
        return Ok(None);
    }
    Ok(db::query_as(
        "select i.*, o.name as org_name, o.kind as org_kind, o.primary_color as org_color,
                u.first_name || ' ' || u.last_name as inviter
         from org_invites i join organizations o on o.id = i.org_id left join users u on u.id = i.created_by
         where i.token = $1",
    )
    .bind(token)
    .fetch_optional(&app.db)
    .await?)
}

/// What the page of an invitation can offer to `user`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinState {
    NotFound,
    Member,
    WrongEmail,
    /// Every seat of the organisation is taken (specs/023).
    Full,
    /// `Pending`: the person can join.
    Invite(InviteStatus),
}

pub async fn join_state(app: &App, found: &FoundInvite, user: Option<&Actor>) -> Result<JoinState> {
    let invite = &found.invite;
    if let Some(user) = user
        && crate::memberships::get_membership(app, &user.id, &invite.org_id).await?.is_some()
    {
        return Ok(JoinState::Member);
    }
    let wrong_email = match (user, &invite.email) {
        (Some(user), Some(email)) => *email != user.email.to_lowercase(),
        _ => false,
    };
    Ok(match invite.status() {
        _ if found.is_personal() => JoinState::NotFound,
        InviteStatus::Pending if wrong_email => JoinState::WrongEmail,
        InviteStatus::Pending if !seat_for(app, invite).await? => JoinState::Full,
        status => JoinState::Invite(status),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accepted {
    pub org_id: String,
    /// False: was a member already.
    pub joined: bool,
}

/// Why nobody joined; the words the interface knows the reasons by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotAccepted {
    NotFound,
    Personal,
    WrongEmail,
    Full,
    Invite(InviteStatus),
}

impl NotAccepted {
    pub fn as_str(self) -> &'static str {
        match self {
            NotAccepted::NotFound => "not-found",
            NotAccepted::Personal => "personal",
            NotAccepted::WrongEmail => "wrong-email",
            NotAccepted::Full => "full",
            NotAccepted::Invite(status) => status.as_str(),
        }
    }
}

/// Joins the invitation's organisation and makes it active. The invitation row
/// is locked, so a use limit holds under concurrent clicks; joining twice keeps
/// the existing membership and does not count as a use (I6).
pub async fn accept_invite(
    app: &App,
    token: &str,
    user: &Actor,
) -> Result<std::result::Result<Accepted, NotAccepted>> {
    #[derive(FromRow)]
    struct Row {
        #[sqlx(flatten)]
        invite: Invite,
        org_name: String,
        org_kind: String,
    }
    let seats = get_platform_settings(app).await?.org_seats;
    let mut tx = app.db.begin().await?;
    let found: Option<Row> = db::query_as(
        "select i.*, o.name as org_name, o.kind as org_kind
         from org_invites i join organizations o on o.id = i.org_id
         where i.token = $1 for update of i",
    )
    .bind(token)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(Row { invite, org_name, org_kind }) = found else {
        return Ok(Err(NotAccepted::NotFound));
    };
    if org_kind == "personal" {
        return Ok(Err(NotAccepted::Personal));
    }
    // A statement of its own, after the lock: a double click finds the
    // membership of its first half.
    let member: bool =
        db::query_scalar("select exists(select 1 from memberships where user_id = $1 and org_id = $2)")
            .bind(&user.id)
            .bind(&invite.org_id)
            .fetch_one(&mut *tx)
            .await?;
    if !member {
        match invite.status() {
            InviteStatus::Pending => {}
            status => return Ok(Err(NotAccepted::Invite(status))),
        }
        if invite.email.as_ref().is_some_and(|email| *email != normalize_email(&user.email)) {
            return Ok(Err(NotAccepted::WrongEmail));
        }
        db::query("update org_invites set use_count = use_count + 1 where id = $1")
            .bind(&invite.id)
            .execute(&mut *tx)
            .await?;
        // An e-mail invitation is used now and has given its seat back.
        if !has_seat(&mut tx, &invite.org_id, seats).await? {
            return Ok(Err(NotAccepted::Full));
        }
    }
    add_membership(&mut tx, &user.id, &invite.org_id, invite.role(), true).await?;
    tx.commit().await?;

    if invite.email.is_some() {
        mark_read_by_key(app, &user.id, &invite_key(&invite.id)).await?;
    }
    app.events.publish(&user.id, UserEvent::Org).await;
    if !member {
        tell_joined(app, &invite, &org_name, user).await?;
    }
    Ok(Ok(Accepted { org_id: invite.org_id, joined: !member }))
}

/// Tells the inviter that the invitation was accepted, and the other org
/// admins that somebody is new.
async fn tell_joined(app: &App, invite: &Invite, org: &str, user: &Actor) -> Result<()> {
    let name = format!("{} {}", user.first_name, user.last_name);
    let options = NotifyOptions { org_id: Some(&invite.org_id), link: MEMBERS_PAGE, ..Default::default() };
    let inviter = invite.created_by.as_ref().filter(|_| invite.email.is_some());
    if let Some(inviter) = inviter {
        let data = json!({ "name": name, "org": org });
        notify(app, std::slice::from_ref(inviter), NotificationType::InviteAccepted, data, options).await?;
    }
    let mut admins = org_admin_ids(app, &invite.org_id, Some(&user.id)).await?;
    admins.retain(|id| Some(id) != inviter);
    let via = if invite.email.is_some() { "invite" } else { "link" };
    let data = json!({ "name": name, "org": org, "via": via });
    notify(app, &admins, NotificationType::MemberJoined, data, options).await?;
    Ok(())
}

/// Tells the org admins that somebody came in without an invitation.
pub(crate) async fn tell_new_member(
    app: &App,
    org_id: &str,
    org: &str,
    user: &Actor,
    via: &str,
) -> Result<()> {
    let options = NotifyOptions { org_id: Some(org_id), link: MEMBERS_PAGE, ..Default::default() };
    let admins = org_admin_ids(app, org_id, Some(&user.id)).await?;
    let data = json!({ "name": format!("{} {}", user.first_name, user.last_name), "org": org, "via": via });
    notify(app, &admins, NotificationType::MemberJoined, data, options).await?;
    Ok(())
}

/// The token of an open e-mail invitation of this organisation to an address.
pub(crate) async fn pending_invite_to(app: &App, org_id: &str, email: &str) -> Result<Option<String>> {
    Ok(db::query_scalar(
        "select token from org_invites
         where org_id = $1 and email = $2 and revoked_at is null and declined_at is null and use_count = 0
           and (expires_at is null or expires_at > $3)
         order by created_at desc limit 1",
    )
    .bind(org_id)
    .bind(normalize_email(email))
    .bind(now_ms())
    .fetch_optional(&app.db)
    .await?)
}

/// Declines an e-mail invitation addressed to `user`; the inviter is told.
pub async fn decline_invite(app: &App, invite_id: &str, user: &Actor) -> Result<bool> {
    let invite: Option<Invite> = db::query_as(
        "update org_invites set declined_at = $3
         where id = $1 and email = $2 and declined_at is null and revoked_at is null and use_count = 0
         returning *",
    )
    .bind(invite_id)
    .bind(normalize_email(&user.email))
    .bind(now_ms())
    .fetch_optional(&app.db)
    .await?;
    mark_read_by_key(app, &user.id, &invite_key(invite_id)).await?;
    let Some(invite) = invite else { return Ok(false) };
    if let Some(inviter) = &invite.created_by {
        let name = format!("{} {}", user.first_name, user.last_name);
        notify(
            app,
            std::slice::from_ref(inviter),
            NotificationType::InviteDeclined,
            json!({ "name": name, "org": org_name(app, &invite.org_id).await? }),
            NotifyOptions { org_id: Some(&invite.org_id), link: MEMBERS_PAGE, ..Default::default() },
        )
        .await?;
    }
    Ok(true)
}

#[derive(Clone, Debug, FromRow)]
pub struct PendingInvite {
    pub id: String,
    pub token: String,
    pub role: String,
    pub org_name: String,
    pub inviter_first: Option<String>,
    pub inviter_last: Option<String>,
    pub created_at: i64,
}

/// Pending e-mail invitations for an address, e.g. on the no-organisation page.
pub async fn pending_invites_for(app: &App, email: &str) -> Result<Vec<PendingInvite>> {
    Ok(db::query_as(
        "select i.id, i.token, i.role, o.name as org_name, u.first_name as inviter_first,
                u.last_name as inviter_last, i.created_at
         from org_invites i join organizations o on o.id = i.org_id left join users u on u.id = i.created_by
         where i.email = $1 and i.revoked_at is null and i.declined_at is null and i.use_count = 0
           and (i.expires_at is null or i.expires_at > $2)
         order by i.created_at desc",
    )
    .bind(normalize_email(email))
    .bind(now_ms())
    .fetch_all(&app.db)
    .await?)
}

/// Invitations sent before the account existed reach it in the bell (I1).
pub async fn notify_pending_invites(app: &App, user_id: &str, email: &str) -> Result<()> {
    for i in pending_invites_for(app, email).await? {
        let inviter = match (&i.inviter_first, &i.inviter_last) {
            (Some(first), Some(last)) => format!("{first} {last}"),
            _ => i.org_name.clone(),
        };
        notify_invited(app, user_id.to_owned(), &i.org_name, &inviter, &i.id, &i.token, &i.role).await?;
    }
    Ok(())
}
