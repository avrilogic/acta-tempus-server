//! The platform area (`routes/admin`): accounts, organisations and settings.
//! Only platform admins get here; ids are therefore not scoped.

use acta_platform::db::{self, Connection, FromRow, Json};
use acta_platform::events::UserEvent;
use acta_platform::notifications::{NotifyOptions, notify};
use acta_platform::platform_settings::{
    PlatformSettings, UPLOAD_MAX_MB_LIMIT, UploadPolicy, get_platform_settings, set_platform_settings,
    upload_policy,
};
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::i18n::Text;
use acta_rules::notifications::NotificationType;
use acta_rules::permissions::Role;
use futures::future::BoxFuture;
use serde::Deserialize;
use serde_json::json;

use crate::account_lock::{Locked, another_superadmin, lock_account, unlock_account};
use crate::deletion::{USER_HAS_BOOKINGS, delete_organization, delete_user};
use crate::fields::{Fields, FormResult, at};
use crate::memberships::{
    Change, LAST_ORGADMIN, Person, add_membership, org_members, remove_membership, set_member_role, team_role,
};
use crate::new_account::FIELDS_MISSING;
use crate::org::{NewTeam, is_personal_org, org_name, slug_problem, slug_taken};
use crate::people::{AccountForm, USER_ID_MISSING, account_of};
use crate::seats::{Seats, seats};

const NEEDS_ORG_OR_PLATFORM: Text = Text::new(
    "Ohne Organisation braucht das Konto die Superadmin-Rolle — sonst hätte es keine Rechte.",
    "Without an organisation the account needs the superadmin role — otherwise it would have no rights.",
);
const PERSONAL: Text = Text::new(
    "Personal-Workspaces können keine Team-Mitglieder aufnehmen.",
    "Personal workspaces cannot take in team members.",
);
const ID_MISSING: Text = Text::new("ID fehlt.", "ID missing.");
const USER_NOT_FOUND: Text = Text::new("Nutzer nicht gefunden.", "User not found.");
const NO_MEMBER: Text = Text::new("Kein Mitglied.", "Not a member.");
const ORG_SEATS: std::ops::RangeInclusive<i32> = 0..=100_000;
const SEATS_RANGE: Text = Text::new("0 bis 100.000 Plätze", "0 to 100,000 seats");

// ── Overview ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, FromRow)]
pub struct AdminOrg {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub kind: String,
    pub uploads_enabled: Option<bool>,
    /// `None` = the platform's number; 0 = unlimited.
    pub seats: Option<i32>,
    pub created_at: i64,
    pub member_count: i32,
}

/// Every organisation by name.
pub async fn list_orgs(app: &App) -> Result<Vec<AdminOrg>> {
    Ok(db::query_as(
        "select o.id, o.name, o.slug, o.kind, o.uploads_enabled, o.seats, o.created_at,
                (select count(*)::int from memberships m where m.org_id = o.id) as member_count
         from organizations o order by o.name",
    )
    .fetch_all(&app.db)
    .await?)
}

#[derive(Clone, Copy, Debug, FromRow)]
pub struct Totals {
    pub users: i32,
    pub entries: i32,
    /// Open reports to the developers.
    pub open_reports: i32,
}

pub async fn totals(app: &App) -> Result<Totals> {
    Ok(db::query_as(
        "select (select count(*)::int from users where closed_at is null) as users,
                (select count(*)::int from time_entries) as entries,
                (select count(*)::int from agent_reports where status = 'open') as open_reports",
    )
    .fetch_one(&app.db)
    .await?)
}

// ── Accounts ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Deserialize)]
pub struct Place {
    pub org_id: String,
    pub role: String,
}

#[derive(Clone, Debug, FromRow)]
pub struct AdminUser {
    pub id: String,
    pub email: String,
    pub username: String,
    pub first_name: String,
    pub last_name: String,
    pub is_superadmin: bool,
    pub org_id: Option<String>,
    pub initials: String,
    pub color: String,
    pub job_title: String,
    pub disabled_at: Option<i64>,
    pub created_at: i64,
    pub memberships: Json<Vec<Place>>,
    /// A timer or the Stempeluhr runs; locking does not stop it.
    pub recording: bool,
}

pub async fn list_users(app: &App) -> Result<Vec<AdminUser>> {
    Ok(db::query_as(
        "select u.id, u.email, u.username, u.first_name, u.last_name, u.is_superadmin, u.org_id, u.initials,
                u.color, u.job_title, u.disabled_at, u.created_at,
                (select coalesce(jsonb_agg(jsonb_build_object('org_id', m.org_id, 'role', m.role)
                                           order by m.created_at, m.org_id), '[]')
                 from memberships m where m.user_id = u.id) as memberships,
                (exists(select 1 from active_timers t where t.user_id = u.id and t.state = 'running')
                 or exists(select 1 from attendance_records a where a.user_id = u.id
                           and a.clocked_out is null and not a.unresolved)) as recording
         from users u where u.closed_at is null order by u.last_name, u.first_name",
    )
    .fetch_all(&app.db)
    .await?)
}

pub async fn create_user(
    app: &App,
    form: &AccountForm<'_>,
    role: Option<Role>,
    is_superadmin: bool,
    org_id: &str,
) -> Result<String> {
    let org_id = Some(org_id.trim()).filter(|id| !id.is_empty());
    if form.email().is_empty() || !form.complete() {
        return Err(Error::invalid(FIELDS_MISSING));
    }
    // Without an organisation the organisation role grants nothing.
    if org_id.is_none() && !is_superadmin {
        return Err(Error::invalid(NEEDS_ORG_OR_PLATFORM));
    }
    if let Some(org_id) = org_id
        && is_personal_org(app, org_id).await?
    {
        return Err(Error::invalid(PERSONAL));
    }
    form.create(app, is_superadmin, org_id.map(|id| (id, team_role(role))), None).await
}

/// Grants or revokes the platform role; the last platform admin keeps it.
pub async fn set_superadmin(app: &App, user_id: &str, grant: bool) -> Result<()> {
    if user_id.is_empty() {
        return Err(Error::invalid(ID_MISSING));
    }
    let mut tx = app.db.begin().await?;
    let others = another_superadmin(&mut tx, user_id).await?;
    let member: Option<bool> = db::query_scalar(
        "select exists(select 1 from memberships m where m.user_id = u.id) from users u where u.id = $1",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let member = member.ok_or_else(|| Error::not_found(USER_NOT_FOUND))?;
    if !grant && !others {
        return Err(Error::conflict(Text::new(
            "Der letzte Superadmin kann die Rolle nicht abgeben.",
            "The last superadmin cannot give up the role.",
        )));
    }
    if !grant && !member {
        return Err(Error::conflict(NEEDS_ORG_OR_PLATFORM));
    }
    db::query("update users set is_superadmin = $2, updated_at = $3 where id = $1 and is_superadmin <> $2")
        .bind(user_id)
        .bind(grant)
        .bind(now_ms())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Makes the account of an address platform admin: for who runs the program, on
/// its machine.
pub async fn make_superadmin(app: &App, email: &str) -> Result<()> {
    let id: Option<String> = db::query_scalar("select id from users where email = $1")
        .bind(email.trim().to_lowercase())
        .fetch_optional(&app.db)
        .await?;
    set_superadmin(app, &id.ok_or_else(|| Error::not_found(USER_NOT_FOUND))?, true).await
}

/// Signs the person out everywhere and refuses them until unlocked (specs/017).
pub async fn lock_user(app: &App, actor: &Actor, user_id: &str) -> Result<()> {
    if user_id.is_empty() {
        return Err(Error::invalid(ID_MISSING));
    }
    if user_id == actor.id {
        return Err(Error::invalid(Text::new(
            "Du kannst dich nicht selbst sperren.",
            "You cannot lock yourself.",
        )));
    }
    match lock_account(app, user_id).await? {
        Locked::Done => Ok(()),
        Locked::NotFound => Err(Error::not_found(USER_NOT_FOUND)),
        Locked::LastAdmin => Err(Error::conflict(Text::new(
            "Der letzte Superadmin kann nicht gesperrt werden.",
            "The last superadmin cannot be locked.",
        ))),
    }
}

pub async fn unlock_user(app: &App, user_id: &str) -> Result<()> {
    if user_id.is_empty() {
        return Err(Error::invalid(ID_MISSING));
    }
    unlock_account(app, user_id).await
}

pub async fn remove_user(app: &App, actor: &Actor, user_id: &str) -> Result<()> {
    if user_id.is_empty() {
        return Err(Error::invalid(ID_MISSING));
    }
    if user_id == actor.id {
        return Err(Error::invalid(Text::new(
            "Du kannst dich nicht selbst löschen.",
            "You cannot delete yourself.",
        )));
    }
    let last_admin: bool = db::query_scalar(
        "select exists(select 1 from users where id = $1 and is_superadmin)
            and not exists(select 1 from users where id <> $1 and is_superadmin and disabled_at is null)",
    )
    .bind(user_id)
    .fetch_one(&app.db)
    .await?;
    if last_admin {
        return Err(Error::conflict(Text::new(
            "Der letzte Superadmin kann nicht gelöscht werden.",
            "The last superadmin cannot be deleted.",
        )));
    }
    if delete_user(app, user_id).await? { Ok(()) } else { Err(Error::conflict(USER_HAS_BOOKINGS)) }
}

// ── Organisations ───────────────────────────────────────────────────────────

/// Gives a new organisation its default activities, in the transaction that
/// makes it: connection, organisation, who did it. The master data is written
/// in the area `entries`, which builds on this one, so the caller brings it.
pub type SeedActivities =
    for<'a> fn(&'a mut Connection, &'a str, Option<&'a str>) -> BoxFuture<'a, Result<()>>;

/// An empty slug is made from the name.
pub async fn create_org(
    app: &App,
    actor: &Actor,
    name: &str,
    slug: &str,
    seed: SeedActivities,
) -> FormResult<String> {
    let team = NewTeam::check(name, slug, ["name", "slug"])?;
    let mut tx = app.db.begin().await?;
    let id = team.insert(&mut tx).await.map_err(|e| slug_taken("slug", e))?;
    seed(&mut tx, &id, Some(&actor.id)).await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn update_org(app: &App, org_id: &str, name: &str, slug: &str) -> FormResult<()> {
    let (name, slug) = (name.trim(), slug.trim());
    if org_id.is_empty() || name.is_empty() || slug.is_empty() {
        return Err(Error::invalid(Text::new("Fehlende Felder.", "Fields missing.")).into());
    }
    if let Some(problem) = slug_problem(slug) {
        return Err(at("slug", Error::invalid(problem)));
    }
    db::query("update organizations set name = $2, slug = $3 where id = $1")
        .bind(org_id)
        .bind(name)
        .bind(slug)
        .execute(&app.db)
        .await
        .map_err(|e| slug_taken("slug", e.into()))?;
    Ok(())
}

pub async fn remove_org(app: &App, org_id: &str) -> Result<()> {
    if org_id.is_empty() {
        return Err(Error::invalid(ID_MISSING));
    }
    delete_organization(app, org_id).await
}

pub struct OrgPage {
    pub org: AdminOrg,
    pub members: Vec<Person>,
    pub uploads: UploadPolicy,
    pub seats: Seats,
}

pub async fn org_page(app: &App, org_id: &str) -> Result<OrgPage> {
    let org = async {
        let org: Option<AdminOrg> = db::query_as(
            "select o.id, o.name, o.slug, o.kind, o.uploads_enabled, o.seats, o.created_at,
                    (select count(*)::int from memberships m where m.org_id = o.id) as member_count
             from organizations o where o.id = $1",
        )
        .bind(org_id)
        .fetch_optional(&app.db)
        .await?;
        org.ok_or_else(|| {
            Error::not_found(Text::new("Organisation nicht gefunden", "Organisation not found"))
        })
    };
    let org = org.await?;
    let (members, uploads, seats) =
        tokio::try_join!(org_members(app, org_id), upload_policy(app, org_id), seats(app, org_id))?;
    Ok(OrgPage { org, members, uploads, seats })
}

/// Adds an existing account by its address, or creates one. True: it existed.
pub async fn add_org_member(
    app: &App,
    org_id: &str,
    form: &AccountForm<'_>,
    role: Option<Role>,
) -> Result<bool> {
    if org_id.is_empty() || is_personal_org(app, org_id).await? {
        return Err(Error::forbidden(PERSONAL));
    }
    let (email, role) = (form.email(), team_role(role));
    if email.is_empty() {
        return Err(Error::invalid(Text::new("E-Mail ist erforderlich.", "E-mail is required.")));
    }
    let Some(user_id) = account_of(app, &email).await? else {
        if !form.complete() {
            let message = Text::new(
                "Kein Konto mit dieser E-Mail — für ein neues Konto alle Felder ausfüllen.",
                "There is no account with this e-mail — fill in all fields for a new one.",
            );
            return Err(Error::invalid(message));
        }
        form.create(app, false, Some((org_id, role)), None).await?;
        return Ok(false);
    };
    let mut tx = app.db.begin().await?;
    let created = add_membership(&mut tx, &user_id, org_id, role, false).await?;
    tx.commit().await?;
    if !created {
        return Err(Error::conflict(Text::new(
            "Das Konto ist bereits Mitglied.",
            "The account is a member already.",
        )));
    }
    let data = json!({ "org": org_name(app, org_id).await?, "role": role.as_str() });
    let options = NotifyOptions { org_id: Some(org_id), ..Default::default() };
    notify(app, std::slice::from_ref(&user_id), NotificationType::MembershipRole, data, options).await?;
    app.events.publish(&user_id, UserEvent::Org).await;
    Ok(true)
}

pub async fn set_org_member_role(app: &App, org_id: &str, user_id: &str, role: Option<Role>) -> Result<()> {
    if user_id.is_empty() || org_id.is_empty() {
        return Err(Error::invalid(USER_ID_MISSING));
    }
    changed(app, user_id, set_member_role(app, org_id, user_id, team_role(role)).await?).await
}

pub async fn remove_org_member(app: &App, org_id: &str, user_id: &str) -> Result<()> {
    if user_id.is_empty() || org_id.is_empty() {
        return Err(Error::invalid(USER_ID_MISSING));
    }
    changed(app, user_id, remove_membership(app, org_id, user_id).await?).await
}

async fn changed(app: &App, user_id: &str, change: Change) -> Result<()> {
    match change {
        Change::NotMember => Err(Error::not_found(NO_MEMBER)),
        Change::LastAdmin => Err(Error::conflict(LAST_ORGADMIN)),
        Change::Done => {
            app.events.publish(user_id, UserEvent::Org).await;
            Ok(())
        }
    }
}

/// Upload override of one organisation; `None` = the platform's switch (P2).
pub async fn set_org_uploads(app: &App, org_id: &str, enabled: Option<bool>) -> Result<()> {
    db::query("update organizations set uploads_enabled = $2 where id = $1")
        .bind(org_id)
        .bind(enabled)
        .execute(&app.db)
        .await?;
    Ok(())
}

/// Number of seats of one organisation; `None` = the platform's (specs/023).
pub async fn set_org_seats(app: &App, org_id: &str, seats: Option<i32>) -> FormResult<()> {
    let mut fields = Fields::default();
    fields.check(seats.is_none_or(|n| ORG_SEATS.contains(&n)), "seats", SEATS_RANGE);
    fields.finish()?;
    db::query("update organizations set seats = $2 where id = $1")
        .bind(org_id)
        .bind(seats)
        .execute(&app.db)
        .await?;
    Ok(())
}

// ── Settings ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, FromRow)]
pub struct UploadOverride {
    pub id: String,
    pub name: String,
    pub uploads: bool,
}

pub struct SettingsPage {
    pub settings: PlatformSettings,
    /// Documents and screenshots of all organisations.
    pub storage_bytes: i64,
    pub overrides: Vec<UploadOverride>,
}

pub async fn settings_page(app: &App) -> Result<SettingsPage> {
    let storage = async {
        let bytes: i64 = db::query_scalar(
            "select (select coalesce(sum(size), 0) from documents)::bigint
                  + (select coalesce(sum(size), 0) from screenshots)::bigint",
        )
        .fetch_one(&app.db)
        .await?;
        Ok(bytes)
    };
    let overrides = async {
        let list: Vec<UploadOverride> = db::query_as(
            "select id, name, uploads_enabled as uploads from organizations
             where uploads_enabled is not null order by name",
        )
        .fetch_all(&app.db)
        .await?;
        Ok(list)
    };
    let (settings, storage_bytes, overrides) =
        tokio::try_join!(get_platform_settings(app), storage, overrides)?;
    Ok(SettingsPage { settings, storage_bytes, overrides })
}

pub async fn update_settings(app: &App, settings: &PlatformSettings) -> FormResult<()> {
    let mut fields = Fields::default();
    let max_mb = 1..=UPLOAD_MAX_MB_LIMIT;
    fields.check(
        max_mb.contains(&settings.upload_max_mb),
        "uploadMaxMb",
        Text::new("1 bis 100 MB", "1 to 100 MB"),
    );
    fields.check(
        (0..=1_000_000).contains(&settings.org_quota_mb),
        "orgQuotaMb",
        Text::new("0 bis 1.000.000 MB", "0 to 1,000,000 MB"),
    );
    fields.check(ORG_SEATS.contains(&settings.org_seats), "orgSeats", SEATS_RANGE);
    fields.finish()?;
    Ok(set_platform_settings(app, settings).await?)
}
