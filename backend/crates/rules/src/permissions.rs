//! Who may do what (its twin: `webui/src/lib/permissions.ts`). One role per organisation plus
//! the platform flag; `can` is the union of both.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Orgadmin,
    Member,
    Solo,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Orgadmin => "orgadmin",
            Role::Member => "member",
            Role::Solo => "solo",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        [Role::Orgadmin, Role::Member, Role::Solo].into_iter().find(|r| r.as_str() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ability {
    EntriesReadOwn,
    EntriesReadAll,
    EntriesCreate,
    EntriesEditOwn,
    EntriesEditAny,
    EntriesDeleteOwn,
    EntriesDeleteAny,
    ProjectsRead,
    ProjectsManage,
    CustomersRead,
    CustomersManage,
    UsersRead,
    UsersManage,
    SettingsRead,
    SettingsManage,
    ActivitiesManage,
    ExportKostenkontrolle,
    AttendanceReadOwn,
    AttendanceReadAll,
    AttendanceManageOwn,
    AttendanceManageAll,
    AbsencesReadOwn,
    AbsencesReadAll,
    AbsencesManageOwn,
    AbsencesManageAll,
    HolidaysManage,
    /// Decide requests (specs/010).
    LeaveApprove,
    /// Entitlements, overrides, adjustments.
    LeaveManageAll,
    LeaveManageOwn,
    AdminAccess,
    AdminOrgsManage,
    AdminUsersManage,
}

use Ability::*;

const MEMBER: &[Ability] = &[
    EntriesReadOwn,
    EntriesCreate,
    EntriesEditOwn,
    EntriesDeleteOwn,
    ProjectsRead,
    CustomersRead,
    UsersRead,
    AttendanceReadOwn,
    AttendanceManageOwn,
    AbsencesReadOwn,
    AbsencesManageOwn,
];

const SOLO: &[Ability] = &[
    EntriesReadOwn,
    EntriesCreate,
    EntriesEditOwn,
    EntriesDeleteOwn,
    ProjectsRead,
    ProjectsManage,
    CustomersRead,
    CustomersManage,
    SettingsRead,
    SettingsManage,
    ActivitiesManage,
    AttendanceReadOwn,
    AttendanceManageOwn,
    AbsencesReadOwn,
    AbsencesManageOwn,
    // A personal organisation's owner keeps its leave account and special days.
    LeaveManageOwn,
    HolidaysManage,
];

/// On top of what a member may.
const ORGADMIN: &[Ability] = &[
    EntriesReadAll,
    EntriesEditAny,
    EntriesDeleteAny,
    ProjectsManage,
    CustomersManage,
    UsersManage,
    SettingsRead,
    SettingsManage,
    ActivitiesManage,
    ExportKostenkontrolle,
    AttendanceReadAll,
    AttendanceManageAll,
    AbsencesReadAll,
    AbsencesManageAll,
    HolidaysManage,
    LeaveApprove,
    LeaveManageAll,
];

const PLATFORM: &[Ability] = &[AdminAccess, AdminOrgsManage, AdminUsersManage];

/// The facts a permission depends on. `has_org == false`: no organisation, so
/// no organisation abilities.
#[derive(Clone, Copy, Debug)]
pub struct Standing {
    pub role: Role,
    pub solo: bool,
    pub has_org: bool,
    pub superadmin: bool,
}

pub fn can(who: Standing, ability: Ability) -> bool {
    if who.superadmin && PLATFORM.contains(&ability) {
        return true;
    }
    if !who.has_org {
        return false;
    }
    if who.solo || who.role == Role::Solo {
        return SOLO.contains(&ability);
    }
    MEMBER.contains(&ability) || (who.role == Role::Orgadmin && ORGADMIN.contains(&ability))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_union_of_organisation_and_platform() {
        let member = Standing { role: Role::Member, solo: false, has_org: true, superadmin: false };
        let admin = Standing { role: Role::Orgadmin, ..member };
        let solo = Standing { role: Role::Solo, solo: true, ..member };
        let platform = Standing { has_org: false, superadmin: true, ..member };
        assert!(can(member, EntriesCreate) && !can(member, EntriesReadAll));
        assert!(can(admin, EntriesCreate) && can(admin, UsersManage) && !can(admin, AdminAccess));
        assert!(can(solo, ProjectsManage) && !can(solo, UsersRead) && !can(solo, LeaveManageAll));
        assert!(can(platform, AdminAccess) && !can(platform, EntriesReadOwn));
        assert!(can(Standing { superadmin: true, ..member }, EntriesCreate));
    }
}
