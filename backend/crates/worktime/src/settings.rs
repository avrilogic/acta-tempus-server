//! The work-time settings of an organisation, for `/settings/worktime` and the
//! profile, and the worktime of its members for `/settings/users`.

use acta_accounts::memberships::org_members;
use acta_platform::db::{self, FromRow};
use acta_platform::{Actor, App, Error, Result};
use acta_rules::i18n::Text;
use acta_rules::leave::days::SpecialDayLike;
use acta_rules::org::parse_work_days;
use acta_rules::permissions::Ability;

use crate::special_days::list_special_days;
use crate::work_contracts::{HOURS, LEAVE_DAYS, active_contract, load_contracts};
use crate::worktime::{DayMode, load_recording, mode_on};
use crate::{INVALID, check};

#[derive(Clone, Debug, FromRow)]
pub struct OrgWorktime {
    pub weekly_hours_target: f64,
    /// JSON, ISO weekdays.
    pub work_days: String,
    pub leave_approval: bool,
    /// MM-DD; empty = no deadline.
    pub leave_carryover_until: String,
    pub default_leave_days: Option<f64>,
}

impl OrgWorktime {
    pub fn work_days(&self) -> Vec<i32> {
        parse_work_days(&self.work_days)
    }
}

/// What the keeper of the special days sees besides.
#[derive(Clone, Debug)]
pub struct SpecialDaySettings {
    pub special_days: Vec<SpecialDayLike>,
    /// Id and name, for a special day of one person; empty in a personal organisation.
    pub members: Vec<(String, String)>,
}

pub async fn get_settings(app: &App, user: &Actor) -> Result<(OrgWorktime, Option<SpecialDaySettings>)> {
    let org_id = user.org()?;
    let org = async {
        let org: Option<OrgWorktime> = db::query_as(
            "select weekly_hours_target, work_days, leave_approval, leave_carryover_until, default_leave_days
             from organizations where id = $1",
        )
        .bind(org_id)
        .fetch_optional(&app.db)
        .await?;
        org.ok_or_else(|| Error::not_found(Text::NONE))
    };
    if !user.can(Ability::HolidaysManage) {
        return Ok((org.await?, None));
    }
    let members = async {
        if user.solo {
            return Ok(vec![]);
        }
        let people = org_members(app, org_id).await?;
        Ok(people.into_iter().map(|p| (p.full_name(), p.id)).map(|(name, id)| (id, name)).collect())
    };
    let (org, special_days, members) = tokio::try_join!(org, list_special_days(app, user), members)?;
    Ok((org, Some(SpecialDaySettings { special_days, members })))
}

/// How a member records today and which contract is valid.
#[derive(Clone, Debug)]
pub struct MemberWorktime {
    pub user_id: String,
    pub recording: DayMode,
    pub has_contract: bool,
    /// Weekly hours and id of the contract valid today.
    pub active_contract: Option<(f64, String)>,
}

/// In the order of the members' names.
pub async fn list_member_worktimes(app: &App, user: &Actor) -> Result<Vec<MemberWorktime>> {
    let org_id = user.org()?;
    user.require(Ability::UsersManage)?;
    let (members, contracts, recording) = tokio::try_join!(
        org_members(app, org_id),
        load_contracts(app, org_id, None),
        load_recording(app, org_id, None),
    )?;
    let today = app.zone.today();
    Ok(members
        .into_iter()
        .map(|m| {
            let own: Vec<_> = contracts.iter().filter(|c| c.user_id == m.id).cloned().collect();
            let active = active_contract(app, &own);
            MemberWorktime {
                recording: mode_on(&recording, &m.id, today),
                has_contract: !own.is_empty(),
                active_contract: active.map(|c| (c.weekly_hours_target, c.id.clone())),
                user_id: m.id,
            }
        })
        .collect())
}

/// Weekly hours stay in a personal organisation: its owner's contract has them.
pub async fn update_work_settings(
    app: &App,
    user: &Actor,
    weekly_hours_target: f64,
    work_days: &[i32],
) -> Result<()> {
    check(weekly_hours_target >= 1.0, Text::new("Mindestens 1 Stunde", "At least 1 hour"))?;
    check(HOURS.contains(&weekly_hours_target), Text::new("Maximal 168 Stunden", "Maximum 168 hours"))?;
    check(
        !work_days.is_empty(),
        Text::new("Bitte mindestens einen Arbeitstag wählen", "Please select at least one work day"),
    )?;
    check(work_days.iter().all(|d| (1..=7).contains(d)), INVALID)?;
    user.require(Ability::SettingsManage)?;
    db::query(
        "update organizations set work_days = $2, weekly_hours_target = coalesce($3, weekly_hours_target)
         where id = $1",
    )
    .bind(user.org()?)
    .bind(serde_json::to_string(work_days)?)
    .bind((!user.solo).then_some(weekly_hours_target))
    .execute(&app.db)
    .await?;
    Ok(())
}

/// `None` leaves a setting as it is.
#[derive(Clone, Debug, Default)]
pub struct LeaveSettingsPatch {
    pub leave_approval: Option<bool>,
    /// MM-DD or empty for no deadline (FR-022).
    pub leave_carryover_until: Option<String>,
    pub default_leave_days: Option<Option<f64>>,
}

/// `MM-DD` with a month and a day from 1 to 31, or empty.
fn is_deadline(text: &str) -> bool {
    let number =
        |s: &str| s.parse::<u8>().ok().filter(|_| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()));
    text.is_empty()
        || text.split_once('-').is_some_and(|(month, day)| {
            number(month).is_some_and(|m| (1..=12).contains(&m))
                && number(day).is_some_and(|d| (1..=31).contains(&d))
        })
}

/// Leave settings of the organisation (specs/010 FR-016, FR-022).
pub async fn update_leave_settings(app: &App, user: &Actor, patch: &LeaveSettingsPatch) -> Result<()> {
    check(
        patch.leave_carryover_until.as_deref().is_none_or(is_deadline),
        Text::new("Frist als MM-TT", "Deadline as MM-DD"),
    )?;
    check(patch.default_leave_days.flatten().is_none_or(|d| LEAVE_DAYS.contains(&d)), INVALID)?;
    user.require(Ability::SettingsManage)?;
    db::query(
        "update organizations set leave_approval = coalesce($2, leave_approval),
           leave_carryover_until = coalesce($3, leave_carryover_until),
           default_leave_days = case when $4 then $5 else default_leave_days end
         where id = $1",
    )
    .bind(user.org()?)
    .bind(patch.leave_approval)
    .bind(&patch.leave_carryover_until)
    .bind(patch.default_leave_days.is_some())
    .bind(patch.default_leave_days.flatten())
    .execute(&app.db)
    .await?;
    Ok(())
}
