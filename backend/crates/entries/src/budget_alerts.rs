//! "This project's budget is used up to 80 %, 100 %".

use acta_platform::db;
use acta_platform::notifications::{NotifyOptions, notify, org_admin_ids};
use acta_platform::{App, Result};
use acta_rules::notifications::NotificationType;
use serde_json::json;

const THRESHOLDS: [i32; 2] = [80, 100];

/// Tells the project lead and the org admins once when a project's bookings
/// reach 80 % and 100 % of its budget (docu/feat/collaboration N3). The dedupe
/// key contains the budget, so raising the budget re-arms the alerts.
pub async fn check_budget(app: &App, project_id: &str) -> Result<()> {
    let row: Option<(String, String, f64, Option<String>, i64)> = db::query_as(
        "select p.org_id, p.title, p.budget_hours, p.lead,
                (select coalesce(sum(t.duration_sec), 0) from time_entries t where t.project_id = p.id)
         from projects p where p.id = $1 and p.budget_hours > 0",
    )
    .bind(project_id)
    .fetch_optional(&app.db)
    .await?;
    let Some((org_id, title, budget_hours, lead, seconds)) = row else { return Ok(()) };
    let percent = seconds as f64 / (budget_hours * 3600.0) * 100.0;
    // Only the highest threshold reached now; a lower one still unsent is skipped.
    let Some(threshold) = THRESHOLDS.into_iter().rev().find(|t| percent >= f64::from(*t)) else {
        return Ok(());
    };
    let mut recipients = org_admin_ids(app, &org_id, None).await?;
    recipients.extend(lead);
    notify(
        app,
        &recipients,
        NotificationType::BudgetThreshold,
        json!({ "project": title, "percent": threshold, "budget": budget_hours }),
        NotifyOptions {
            org_id: Some(&org_id),
            link: Some(&format!("/projects/{project_id}")),
            // `{budget_hours}` writes 40.0 as `40`, as the old backend does.
            dedupe_key: Some(&format!("budget:{project_id}:{budget_hours}:{threshold}")),
        },
    )
    .await?;
    Ok(())
}
