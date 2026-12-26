//! Who goes through the setup first. The steps
//! themselves write master data and contracts and are not here.

use acta_platform::db;
use acta_platform::{Actor, App, Result, now_ms};
use acta_rules::permissions::{Ability, Role};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnboardingVariant {
    Solo,
    Orgadmin,
}

pub fn onboarding_variant(user: &Actor) -> Option<OnboardingVariant> {
    if user.solo {
        Some(OnboardingVariant::Solo)
    } else {
        (user.role == Role::Orgadmin).then_some(OnboardingVariant::Orgadmin)
    }
}

pub fn needs_onboarding(user: &Actor, completed_at: Option<i64>) -> bool {
    completed_at.is_none()
        && user.org_id.is_some()
        && user.can(Ability::ProjectsManage)
        && onboarding_variant(user).is_some()
}

pub async fn mark_onboarding_complete(app: &App, user_id: &str) -> Result<()> {
    db::query("update users set onboarding_completed_at = $2, updated_at = $2 where id = $1")
        .bind(user_id)
        .bind(now_ms())
        .execute(&app.db)
        .await?;
    Ok(())
}
