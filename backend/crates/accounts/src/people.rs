//! The members page of an org admin (`routes/settings/users`). What it shows
//! about contracts and recording modes is in the area `worktime`.

use acta_platform::db;
use acta_platform::events::UserEvent;
use acta_platform::notifications::{NotifyOptions, notify, org_admin_ids};
use acta_platform::platform_settings::get_platform_settings;
use acta_platform::{Actor, App, Error, Result};
use acta_rules::agent::text::cut;
use acta_rules::i18n::Text;
use acta_rules::notifications::NotificationType;
use acta_rules::permissions::Role;
use serde_json::json;

use crate::auth::{hash_password, set_password};
use crate::fields::{FormResult, INVALID_VALUES, at, length};
use crate::invites::{Invite, InviteStatus, NewLink, create_email_invite, create_join_link, list_invites};
use crate::memberships::{
    Change, LAST_ORGADMIN, NOT_MEMBER, Person, add_membership, belongs_elsewhere, org_members,
    remove_membership, set_member_role, team_role,
};
use crate::new_account::{FIELDS_MISSING, NewAccount, insert_account, taken};
use crate::org::{is_personal_org, org_name};
use crate::seats::{Seats, claim_seat, seats};

const NOT_CHANGEABLE: Text = Text::new(
    "Dieses Konto kannst du hier nicht ändern — Superadmin-Konten ändert nur ein Superadmin.",
    "You cannot change this account here — only a superadmin changes superadmin accounts.",
);
const PERSONAL: Text = Text::new(
    "Personal-Workspaces können keine weiteren Mitglieder aufnehmen.",
    "Personal workspaces cannot take in further members.",
);
const OWN_PROVIDER: Text = Text::new(
    "Diese Person meldet sich mit dem Anmeldedienst dieser Installation an und legt ihr Passwort selbst fest.",
    "This person signs in with the provider of this installation and sets their password themselves.",
);
const SHARED_ACCOUNT: Text = Text::new(
    "Das Konto gehört auch zu anderen Organisationen — das Passwort kann nur die Person selbst ändern.",
    "The account belongs to other organisations too — only the person can change the password.",
);
pub(crate) const PASSWORD_MIN: Text =
    Text::new("Passwort muss mindestens 8 Zeichen haben.", "The password must have at least 8 characters.");
pub(crate) const USER_ID_MISSING: Text = Text::new("User-ID fehlt.", "User ID missing.");

pub struct Members {
    /// With whether the account belongs to another organisation too: password
    /// and account then stay with the person.
    pub members: Vec<(Person, bool)>,
    /// Pending e-mail invitations.
    pub invites: Vec<Invite>,
    pub links: Vec<Invite>,
    pub seats: Seats,
}

pub async fn members_page(app: &App, org_id: &str) -> Result<Members> {
    let shared = async {
        let ids: Vec<String> = db::query_scalar(
            "select distinct o.user_id from memberships m
             join memberships o on o.user_id = m.user_id and o.org_id <> m.org_id
             where m.org_id = $1 order by o.user_id",
        )
        .bind(org_id)
        .fetch_all(&app.db)
        .await?;
        Ok(ids)
    };
    let (people, invites, shared, seats) =
        tokio::try_join!(org_members(app, org_id), list_invites(app, org_id), shared, seats(app, org_id))?;
    let (invites, links): (Vec<_>, Vec<_>) = invites.into_iter().partition(|i| i.email.is_some());
    let with_shared = |p: Person| {
        let shared = shared.contains(&p.id);
        (p, shared)
    };
    Ok(Members {
        members: people.into_iter().map(with_shared).collect(),
        invites: invites.into_iter().filter(|i| i.status() == InviteStatus::Pending).collect(),
        links,
        seats,
    })
}

/// Members the actor may change: members of the active organisation, platform
/// admins only if the actor is one too (docu/feat/multi-role A5).
async fn changeable_member(app: &App, user_id: &str, actor: &Actor) -> Result<()> {
    let superadmin: Option<bool> = db::query_scalar(
        "select u.is_superadmin from users u join memberships m on m.user_id = u.id and m.org_id = $2
         where u.id = $1",
    )
    .bind(user_id)
    .bind(actor.org()?)
    .fetch_optional(&app.db)
    .await?;
    match superadmin {
        Some(superadmin) if !superadmin || actor.is_superadmin => Ok(()),
        _ => Err(Error::forbidden(NOT_CHANGEABLE)),
    }
}

/// The fields of a form that makes an account, as the person typed them.
#[derive(Clone, Copy, Debug, Default)]
pub struct AccountForm<'a> {
    pub email: &'a str,
    pub username: &'a str,
    pub first_name: &'a str,
    pub last_name: &'a str,
    pub job_title: &'a str,
    pub password: &'a str,
}

impl AccountForm<'_> {
    pub(crate) fn email(&self) -> String {
        self.email.trim().to_lowercase()
    }

    /// Everything but the address, which each caller checks for itself.
    pub(crate) fn complete(&self) -> bool {
        [self.username, self.first_name, self.last_name].iter().all(|v| !v.trim().is_empty())
            && !self.password.is_empty()
    }

    /// Makes the account, a member of `org` with its role when there is one.
    /// `seats` holds an org admin to the number of the platform.
    pub(crate) async fn create(
        &self,
        app: &App,
        is_superadmin: bool,
        org: Option<(&str, Role)>,
        seats: Option<i32>,
    ) -> Result<String> {
        let password_hash = hash_password(self.password).await?;
        let mut tx = app.db.begin().await?;
        if let (Some((org_id, _)), Some(seats)) = (org, seats) {
            claim_seat(&mut tx, org_id, seats).await?;
        }
        let account = NewAccount {
            email: &self.email(),
            username: self.username.trim(),
            first_name: self.first_name.trim(),
            last_name: self.last_name.trim(),
            job_title: self.job_title.trim(),
            password_hash: &password_hash,
            is_superadmin,
            org_id: org.map(|(id, _)| id),
            ..Default::default()
        };
        let id = insert_account(&mut tx, &account).await.map_err(taken)?;
        if let Some((org_id, role)) = org {
            add_membership(&mut tx, &id, org_id, role, false).await?;
        }
        tx.commit().await?;
        Ok(id)
    }
}

/// The id of the account with this address, if there is one.
pub(crate) async fn account_of(app: &App, email: &str) -> Result<Option<String>> {
    Ok(db::query_scalar("select id from users where email = $1").bind(email).fetch_optional(&app.db).await?)
}

/// The role an org admin hands out. Another org admin only out of the whole
/// account: a session of the organisation's provider would get itself one with a
/// password this way, and with it what is closed to the provider.
fn may_give(actor: &Actor, role: Option<Role>) -> Result<Role> {
    let role = team_role(role);
    if role == Role::Orgadmin {
        actor.whole()?;
    }
    Ok(role)
}

/// Creates an account in the actor's organisation (for people without e-mail access).
pub async fn create_member(
    app: &App,
    actor: &Actor,
    form: &AccountForm<'_>,
    role: Option<Role>,
) -> FormResult<String> {
    let (org_id, role) = (actor.org()?, may_give(actor, role)?);
    if is_personal_org(app, org_id).await? {
        return Err(Error::forbidden(PERSONAL).into());
    }
    let email = form.email();
    if email.is_empty() || !form.complete() {
        return Err(Error::invalid(FIELDS_MISSING).into());
    }
    if length(form.password) < 8 {
        return Err(at("password", Error::invalid(PASSWORD_MIN)));
    }
    if account_of(app, &email).await?.is_some() {
        let message = Text::new(
            "Zu dieser E-Mail gibt es schon ein Konto — lade die Person stattdessen ein.",
            "There is an account with this e-mail already — invite the person instead.",
        );
        return Err(at("email", Error::invalid(message)));
    }
    let seats = get_platform_settings(app).await?.org_seats;
    Ok(form.create(app, false, Some((org_id, role)), Some(seats)).await?)
}

/// `^[^\s@]+@[^\s@]+\.[^\s@]+$`
fn looks_like_email(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else { return false };
    !local.is_empty()
        && !s.contains(char::is_whitespace)
        && !domain.contains('@')
        && domain.char_indices().any(|(i, c)| c == '.' && i > 0 && i + 1 < domain.len())
}

pub async fn invite_member(app: &App, actor: &Actor, email: &str, role: Option<Role>) -> FormResult<Invite> {
    let (org_id, role) = (actor.org()?, may_give(actor, role)?);
    if is_personal_org(app, org_id).await? {
        return Err(Error::forbidden(PERSONAL).into());
    }
    let email = email.trim().to_lowercase();
    if !looks_like_email(&email) {
        return Err(at(
            "email",
            Error::invalid(Text::new(
                "Bitte eine gültige E-Mail-Adresse angeben.",
                "Please enter a valid e-mail address.",
            )),
        ));
    }
    Ok(create_email_invite(app, org_id, &email, role, actor).await?)
}

/// 0 days = never ends, 0 uses = unlimited.
pub async fn create_link(
    app: &App,
    actor: &Actor,
    role: Option<Role>,
    label: &str,
    expires_in_days: i32,
    max_uses: i32,
) -> Result<Invite> {
    let (org_id, role) = (actor.org()?, may_give(actor, role)?);
    if is_personal_org(app, org_id).await? {
        return Err(Error::forbidden(PERSONAL));
    }
    if expires_in_days < 0 || max_uses < 0 {
        return Err(Error::invalid(INVALID_VALUES));
    }
    let link = NewLink {
        role,
        label: cut(label.trim(), 80),
        expires_in_days: Some(expires_in_days).filter(|n| *n > 0),
        max_uses: Some(max_uses).filter(|n| *n > 0),
    };
    create_join_link(app, org_id, &link, &actor.id).await
}

pub async fn revoke_invite(app: &App, actor: &Actor, id: &str) -> Result<()> {
    if crate::invites::revoke_invite(app, actor.org()?, id).await? {
        Ok(())
    } else {
        Err(Error::not_found(Text::new("Einladung nicht gefunden.", "Invitation not found.")))
    }
}

/// `session`: the actor's own (its stored id); it goes on when the password is
/// the actor's own.
pub async fn reset_password(
    app: &App,
    actor: &Actor,
    session: &str,
    user_id: &str,
    password: &str,
) -> FormResult<()> {
    actor.whole()?;
    if user_id.is_empty() || password.is_empty() {
        return Err(Error::invalid(Text::new("Fehlende Felder.", "Fields missing.")).into());
    }
    if length(password) < 8 {
        return Err(at("password", Error::invalid(PASSWORD_MIN)));
    }
    changeable_member(app, user_id, actor).await?;
    // An org admin must not take over an account that also belongs elsewhere.
    if belongs_elsewhere(app, user_id, actor.org()?).await? {
        return Err(Error::forbidden(SHARED_ACCOUNT).into());
    }
    // Nor one that its owner opens another way: they would not notice.
    let connected: bool =
        db::query_scalar("select exists(select 1 from identities where user_id = $1 and org_id is null)")
            .bind(user_id)
            .fetch_one(&app.db)
            .await?;
    if connected {
        return Err(Error::forbidden(OWN_PROVIDER).into());
    }
    let keep = (user_id == actor.id).then_some(session);
    Ok(set_password(app, user_id, password, keep).await?)
}

pub async fn set_role(app: &App, actor: &Actor, user_id: &str, role: Option<Role>) -> Result<()> {
    let (org_id, role) = (actor.org()?, may_give(actor, role)?);
    if user_id.is_empty() {
        return Err(Error::invalid(USER_ID_MISSING));
    }
    changeable_member(app, user_id, actor).await?;
    match set_member_role(app, org_id, user_id, role).await? {
        Change::NotMember => return Err(Error::forbidden(NOT_CHANGEABLE)),
        Change::LastAdmin => return Err(Error::conflict(LAST_ORGADMIN)),
        Change::Done => {}
    }
    if user_id != actor.id {
        let data = json!({ "org": org_name(app, org_id).await?, "role": role.as_str() });
        let options = NotifyOptions { org_id: Some(org_id), link: Some("/"), ..Default::default() };
        notify(app, &[user_id.to_owned()], NotificationType::MembershipRole, data, options).await?;
    }
    app.events.publish(user_id, UserEvent::Org).await;
    Ok(())
}

/// Removes the membership; the account and its bookings stay (plan E4).
pub async fn remove_member(app: &App, actor: &Actor, user_id: &str) -> Result<()> {
    let org_id = actor.org()?;
    if user_id.is_empty() {
        return Err(Error::invalid(USER_ID_MISSING));
    }
    if user_id == actor.id {
        return Err(Error::invalid(Text::new(
            "Dich selbst entfernst du unter „Mein Konto → Organisationen“.",
            "You remove yourself under “My account → Organisations”.",
        )));
    }
    changeable_member(app, user_id, actor).await?;
    match remove_membership(app, org_id, user_id).await? {
        Change::NotMember => return Err(Error::not_found(Text::new("Kein Mitglied.", "Not a member."))),
        Change::LastAdmin => return Err(Error::conflict(LAST_ORGADMIN)),
        Change::Done => {}
    }
    let data = json!({ "org": org_name(app, org_id).await? });
    let options = NotifyOptions::default();
    notify(app, &[user_id.to_owned()], NotificationType::MembershipRemoved, data, options).await?;
    app.events.publish(user_id, UserEvent::Org).await;
    Ok(())
}

/// Leaves an organisation oneself (`account.leaveOrg`).
pub async fn leave_org(app: &App, actor: &Actor, org_id: &str) -> Result<()> {
    if is_personal_org(app, org_id).await? {
        return Err(Error::invalid(Text::new(
            "Den persönlichen Arbeitsbereich kannst du nicht verlassen.",
            "You cannot leave the personal workspace.",
        )));
    }
    match remove_membership(app, org_id, &actor.id).await? {
        Change::NotMember => return Err(Error::not_found(NOT_MEMBER)),
        Change::LastAdmin => return Err(Error::conflict(LAST_ORGADMIN)),
        Change::Done => {}
    }
    app.events.publish(&actor.id, UserEvent::Org).await;
    tell_admins_left(app, actor, org_id).await
}

/// The org admins hear that somebody has left on their own.
pub(crate) async fn tell_admins_left(app: &App, actor: &Actor, org_id: &str) -> Result<()> {
    let admins = org_admin_ids(app, org_id, None).await?;
    let name = format!("{} {}", actor.first_name, actor.last_name);
    let data = json!({ "name": name, "org": org_name(app, org_id).await?, "self": 1 });
    let options = NotifyOptions { org_id: Some(org_id), link: Some("/settings/users"), ..Default::default() };
    notify(app, &admins, NotificationType::MembershipRemoved, data, options).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_an_invitation_takes() {
        for good in ["a@b.de", "ä+x@sub.b.c", "a@b..c"] {
            assert!(looks_like_email(good), "{good}");
        }
        for bad in ["", "a@b", "@b.de", "a@.de", "a@b.", "a b@c.de", "a@b@c.de"] {
            assert!(!looks_like_email(bad), "{bad}");
        }
    }
}
