//! The services of this area. They translate between protobuf and the use cases
//! and decide nothing.

use std::sync::Arc;

use acta_platform::Actor;
use acta_platform::App;
use acta_platform::access::{Access, Need};
use acta_platform::platform_settings::{BlockedBy, UploadPolicy};
use acta_platform::rpc::timestamp;
use acta_rules::i18n::AppLocale;
use acta_rules::org::parse_work_days;
use acta_rules::permissions::{Ability, Role};
use buffa::EnumValue;
use connectrpc::Router;

use crate::admin::SeedActivities;
use crate::memberships::{Membership, Person};
use crate::org::Organization;
use crate::pb;
use crate::seats::Seats;

mod account;
mod admin;
mod notifications;
mod organization;
mod people;
mod providers;
mod session;

const ADMIN: Need = Need::Can(Ability::AdminAccess);
const MEMBERS: Need = Need::Can(Ability::UsersManage);
const SETTINGS: Need = Need::Can(Ability::SettingsManage);

/// What each call needs; the server refuses what is not here.
pub const ACCESS: &Access = &[
    ("acta.accounts.v1.SessionService/SignIn", Need::Public),
    ("acta.accounts.v1.SessionService/SignOut", Need::Public),
    ("acta.accounts.v1.SessionService/Me", Need::SignedIn),
    // Stands before the sign-in.
    ("acta.accounts.v1.SessionService/GetDoor", Need::Public),
    // For whoever has forgotten the password.
    ("acta.accounts.v1.SessionService/RequestPasswordCode", Need::Public),
    ("acta.accounts.v1.SessionService/SetPasswordByCode", Need::Public),
    ("acta.accounts.v1.AccountService/Memberships", Need::SignedIn),
    ("acta.accounts.v1.AccountService/SwitchOrg", Need::Account),
    ("acta.accounts.v1.AccountService/LeaveOrg", Need::Account),
    ("acta.accounts.v1.ProfileService/UpdateProfile", Need::SignedIn),
    ("acta.accounts.v1.ProfileService/ChangePassword", Need::Account),
    ("acta.accounts.v1.ProfileService/PreviewDeletion", Need::Account),
    ("acta.accounts.v1.ProfileService/DeleteAccount", Need::Account),
    // The token is the secret; the page also shows it before signing in.
    ("acta.accounts.v1.InvitesService/GetInvite", Need::Public),
    ("acta.accounts.v1.InvitesService/Accept", Need::Account),
    ("acta.accounts.v1.InvitesService/Decline", Need::Account),
    ("acta.accounts.v1.InvitesService/ListPending", Need::SignedIn),
    ("acta.accounts.v1.ProvidersService/Begin", Need::Public),
    // Asks for the token of the cookie, and for the password of the account.
    ("acta.accounts.v1.ProvidersService/GetArrival", Need::Public),
    ("acta.accounts.v1.ProvidersService/Connect", Need::Public),
    ("acta.accounts.v1.ProvidersService/ListWays", Need::Account),
    ("acta.accounts.v1.ProvidersService/Disconnect", Need::Account),
    ("acta.accounts.v1.ProvidersService/GetProvider", SETTINGS),
    ("acta.accounts.v1.ProvidersService/SaveProvider", SETTINGS),
    ("acta.accounts.v1.ProvidersService/SetProviderUse", SETTINGS),
    ("acta.accounts.v1.ProvidersService/RemoveProvider", SETTINGS),
    ("acta.accounts.v1.ProvidersService/LiftRequirement", ADMIN),
    ("acta.accounts.v1.NotificationsService/List", Need::SignedIn),
    ("acta.accounts.v1.NotificationsService/UnreadCount", Need::SignedIn),
    ("acta.accounts.v1.NotificationsService/MarkRead", Need::SignedIn),
    ("acta.accounts.v1.NotificationsService/MarkAllRead", Need::SignedIn),
    ("acta.accounts.v1.NotificationsService/Delete", Need::SignedIn),
    ("acta.accounts.v1.NotificationsService/Preferences", Need::SignedIn),
    ("acta.accounts.v1.NotificationsService/SetPreferences", Need::SignedIn),
    ("acta.accounts.v1.NotificationsService/SendAddressCode", Need::SignedIn),
    ("acta.accounts.v1.NotificationsService/ConfirmAddress", Need::SignedIn),
    ("acta.accounts.v1.PeopleService/ListPeople", Need::SignedIn),
    ("acta.accounts.v1.PeopleService/ListMembers", MEMBERS),
    ("acta.accounts.v1.PeopleService/CreateMember", MEMBERS),
    ("acta.accounts.v1.PeopleService/InviteMember", MEMBERS),
    ("acta.accounts.v1.PeopleService/CreateLink", MEMBERS),
    ("acta.accounts.v1.PeopleService/RevokeInvite", MEMBERS),
    // Also asks for the whole account.
    ("acta.accounts.v1.PeopleService/ResetPassword", MEMBERS),
    ("acta.accounts.v1.PeopleService/SetMemberRole", MEMBERS),
    ("acta.accounts.v1.PeopleService/RemoveMember", MEMBERS),
    ("acta.accounts.v1.OrganizationService/GetOrganization", Need::Can(Ability::SettingsRead)),
    ("acta.accounts.v1.OrganizationService/UpdateGeneral", SETTINGS),
    ("acta.accounts.v1.OrganizationService/UpdateBranding", SETTINGS),
    ("acta.accounts.v1.OrganizationService/UpdateAgentAccess", SETTINGS),
    ("acta.accounts.v1.AdminService/GetOverview", ADMIN),
    ("acta.accounts.v1.AdminService/ListUsers", ADMIN),
    ("acta.accounts.v1.AdminService/CreateUser", ADMIN),
    ("acta.accounts.v1.AdminService/SetSuperadmin", ADMIN),
    ("acta.accounts.v1.AdminService/LockUser", ADMIN),
    ("acta.accounts.v1.AdminService/UnlockUser", ADMIN),
    ("acta.accounts.v1.AdminService/DeleteUser", ADMIN),
    ("acta.accounts.v1.AdminService/ListOrgs", ADMIN),
    ("acta.accounts.v1.AdminService/GetOrg", ADMIN),
    ("acta.accounts.v1.AdminService/CreateOrg", ADMIN),
    ("acta.accounts.v1.AdminService/UpdateOrg", ADMIN),
    ("acta.accounts.v1.AdminService/DeleteOrg", ADMIN),
    ("acta.accounts.v1.AdminService/AddOrgMember", ADMIN),
    ("acta.accounts.v1.AdminService/SetOrgMemberRole", ADMIN),
    ("acta.accounts.v1.AdminService/RemoveOrgMember", ADMIN),
    ("acta.accounts.v1.AdminService/SetOrgUploads", ADMIN),
    ("acta.accounts.v1.AdminService/SetOrgSeats", ADMIN),
    ("acta.accounts.v1.AdminService/GetSettings", ADMIN),
    ("acta.accounts.v1.AdminService/UpdateSettings", ADMIN),
];

/// Adds the services of this area. `seed` makes the first activities of a new
/// organisation; they belong to an area above this one.
pub fn register(app: &App, router: Router, seed: SeedActivities) -> Router {
    let service = Arc::new(Accounts { app: app.clone(), seed });
    let router = pb::SessionServiceExt::register(service.clone(), router);
    let router = pb::AccountServiceExt::register(service.clone(), router);
    let router = pb::ProfileServiceExt::register(service.clone(), router);
    let router = pb::InvitesServiceExt::register(service.clone(), router);
    let router = pb::NotificationsServiceExt::register(service.clone(), router);
    let router = pb::PeopleServiceExt::register(service.clone(), router);
    let router = pb::ProvidersServiceExt::register(service.clone(), router);
    let router = pb::OrganizationServiceExt::register(service.clone(), router);
    pb::AdminServiceExt::register(service, router)
}

struct Accounts {
    app: App,
    seed: SeedActivities,
}

// ── What several services say ───────────────────────────────────────────────

pub fn to_role(role: Option<Role>) -> EnumValue<pb::Role> {
    match role {
        Some(Role::Orgadmin) => pb::Role::ROLE_ORGADMIN,
        Some(Role::Member) => pb::Role::ROLE_MEMBER,
        Some(Role::Solo) => pb::Role::ROLE_SOLO,
        None => pb::Role::ROLE_UNSPECIFIED,
    }
    .into()
}

/// `None`: unspecified or a value of a newer client.
pub fn from_role(role: EnumValue<pb::Role>) -> Option<Role> {
    match role.as_known()? {
        pb::Role::ROLE_ORGADMIN => Some(Role::Orgadmin),
        pb::Role::ROLE_MEMBER => Some(Role::Member),
        pb::Role::ROLE_SOLO => Some(Role::Solo),
        pb::Role::ROLE_UNSPECIFIED => None,
    }
}

pub fn to_locale(locale: Option<&str>) -> EnumValue<pb::Locale> {
    match locale.and_then(AppLocale::parse) {
        Some(AppLocale::De) => pb::Locale::LOCALE_DE,
        Some(AppLocale::En) => pb::Locale::LOCALE_EN,
        None => pb::Locale::LOCALE_UNSPECIFIED,
    }
    .into()
}

pub fn from_locale(locale: EnumValue<pb::Locale>) -> Option<AppLocale> {
    match locale.as_known()? {
        pb::Locale::LOCALE_DE => Some(AppLocale::De),
        pb::Locale::LOCALE_EN => Some(AppLocale::En),
        pb::Locale::LOCALE_UNSPECIFIED => None,
    }
}

fn to_org_kind(kind: &str) -> EnumValue<pb::OrgKind> {
    match kind {
        "personal" => pb::OrgKind::ORG_KIND_PERSONAL,
        _ => pb::OrgKind::ORG_KIND_TEAM,
    }
    .into()
}

fn to_account_kind(solo: bool) -> EnumValue<pb::AccountKind> {
    if solo { pb::AccountKind::ACCOUNT_KIND_SOLO } else { pb::AccountKind::ACCOUNT_KIND_TEAM }.into()
}

impl From<&Actor> for pb::CurrentUser {
    fn from(a: &Actor) -> Self {
        let a = a.clone();
        pb::CurrentUser {
            id: a.id,
            email: a.email,
            username: a.username,
            first_name: a.first_name,
            last_name: a.last_name,
            role: to_role(Some(a.role)),
            is_superadmin: a.is_superadmin,
            account_kind: to_account_kind(a.solo),
            org_id: a.org_id,
            initials: a.initials,
            color: a.color,
            job_title: a.job_title,
            locale: to_locale(a.locale.as_deref()),
            ..Default::default()
        }
    }
}

impl From<Membership> for pb::Membership {
    fn from(m: Membership) -> Self {
        pb::Membership {
            org_id: m.org_id,
            name: m.name,
            slug: m.slug,
            kind: to_org_kind(&m.kind),
            primary_color: m.primary_color,
            role: to_role(Role::parse(&m.role)),
            joined_at: timestamp(m.joined_at).into(),
            ..Default::default()
        }
    }
}

impl From<Person> for pb::Person {
    fn from(p: Person) -> Self {
        let (role, is_member) = (p.role(), p.is_member());
        pb::Person {
            id: p.id,
            email: p.email,
            username: p.username,
            first_name: p.first_name,
            last_name: p.last_name,
            role: to_role(Some(role)),
            is_superadmin: p.is_superadmin,
            account_kind: to_account_kind(role == Role::Solo),
            initials: p.initials,
            color: p.color,
            job_title: p.job_title,
            is_member,
            ..Default::default()
        }
    }
}

impl From<Organization> for pb::Organization {
    fn from(o: Organization) -> Self {
        pb::Organization {
            work_days: parse_work_days(&o.work_days),
            kind: to_org_kind(&o.kind),
            default_locale: to_locale(Some(&o.default_locale)),
            created_at: timestamp(o.created_at).into(),
            id: o.id,
            name: o.name,
            slug: o.slug,
            weekly_hours_target: o.weekly_hours_target,
            logo_path: o.logo_path,
            primary_color: o.primary_color,
            secondary_color: o.secondary_color,
            screenshots_enabled: o.screenshots_enabled,
            leave_approval: o.leave_approval,
            leave_carryover_until: o.leave_carryover_until,
            default_leave_days: o.default_leave_days,
            agent_access: o.agent_access,
            agent_write_window_max: o.agent_write_window_max,
            ..Default::default()
        }
    }
}

impl From<Seats> for pb::Seats {
    fn from(s: Seats) -> Self {
        pb::Seats { limit: s.limit, taken: s.taken, ..Default::default() }
    }
}

impl From<UploadPolicy> for pb::UploadPolicy {
    fn from(p: UploadPolicy) -> Self {
        let reason = match p.blocked_by {
            None => pb::UploadBlock::UPLOAD_BLOCK_UNSPECIFIED,
            Some(BlockedBy::Platform) => pb::UploadBlock::UPLOAD_BLOCK_PLATFORM,
            Some(BlockedBy::Organization) => pb::UploadBlock::UPLOAD_BLOCK_ORGANIZATION,
        };
        pb::UploadPolicy {
            enabled: p.enabled(),
            reason: reason.into(),
            max_file_bytes: p.max_file_bytes as f64,
            quota_bytes: p.quota_bytes as f64,
            used_bytes: p.used_bytes as f64,
            ..Default::default()
        }
    }
}
