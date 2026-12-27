//! The first steps of a new owner.

use acta_accounts::onboarding::{mark_onboarding_complete, needs_onboarding};
use acta_platform::db;
use acta_platform::{Actor, App, Error, Result};
use acta_rules::i18n::Text;
use acta_rules::permissions::Ability;

const DONE: Text = Text::new("Onboarding bereits abgeschlossen", "Onboarding is completed already");

async fn require_open(app: &App, me: &Actor) -> Result<()> {
    let completed: Option<i64> = db::query_scalar("select onboarding_completed_at from users where id = $1")
        .bind(&me.id)
        .fetch_one(&app.db)
        .await?;
    if needs_onboarding(me, completed) { Ok(()) } else { Err(Error::forbidden(DONE)) }
}

pub async fn save_worktime(app: &App, me: &Actor, weekly_hours: f64, work_days: &[i32]) -> Result<()> {
    if weekly_hours.is_nan() || weekly_hours < 1.0 {
        return Err(Error::invalid(Text::new("Mindestens 1 Stunde", "At least 1 hour")));
    }
    if weekly_hours > 168.0 {
        return Err(Error::invalid(Text::new("Maximal 168 Stunden", "168 hours at most")));
    }
    if work_days.is_empty() || work_days.iter().any(|d| !(1..=7).contains(d)) {
        return Err(Error::invalid(Text::new(
            "Bitte mindestens einen Arbeitstag wählen",
            "Please select at least one working day",
        )));
    }
    require_open(app, me).await?;
    me.require(Ability::SettingsManage)?;
    let org_id = me.org()?;

    let mut tx = app.db.begin().await?;
    // Locks the organisation: a second click waits and then finds the contract.
    db::query("update organizations set weekly_hours_target = $2, work_days = $3 where id = $1")
        .bind(org_id)
        .bind(weekly_hours)
        .bind(serde_json::to_string(work_days)?)
        .execute(&mut *tx)
        .await?;
    let today = app.zone.midnight(acta_platform::now_ms()).0;
    db::query(
        "insert into work_time_contracts (id, user_id, org_id, valid_from, weekly_hours_target, note, created_at)
         select $1, $2, $3, $4, $5, 'Eintritt', $6
         where not exists (select 1 from work_time_contracts where user_id = $2 and org_id = $3)",
    )
    .bind(acta_platform::ids::new_id("wtc"))
    .bind(&me.id)
    .bind(org_id)
    .bind(today)
    .bind(weekly_hours)
    .bind(acta_platform::now_ms())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn finish(app: &App, me: &Actor) -> Result<()> {
    require_open(app, me).await?;
    mark_onboarding_complete(app, &me.id).await
}

#[cfg(test)]
mod tests {
    use acta_platform::Kind;
    use acta_platform::testdb;

    use super::*;

    #[tokio::test]
    async fn the_first_contract_is_made_once_and_the_setup_ends() {
        testdb::with(async |app| {
            let p = testdb::seed_people(&app).await;
            db::query("update users set onboarding_completed_at = null").execute(&app.db).await.unwrap();
            db::query("delete from work_time_contracts").execute(&app.db).await.unwrap();
            save_worktime(&app, &p.admin, 32.0, &[1, 2, 3, 4]).await.unwrap();
            save_worktime(&app, &p.admin, 30.0, &[1, 2, 3]).await.unwrap();
            let contracts: Vec<(f64, String)> =
                db::query_as("select weekly_hours_target, note from work_time_contracts where user_id = $1")
                    .bind(&p.admin.id)
                    .fetch_all(&app.db)
                    .await
                    .unwrap();
            assert_eq!(contracts, [(32.0, "Eintritt".to_owned())]);
            let org: (f64, String) =
                db::query_as("select weekly_hours_target, work_days from organizations where id = $1")
                    .bind(&p.org_id)
                    .fetch_one(&app.db)
                    .await
                    .unwrap();
            assert_eq!(org, (30.0, "[1,2,3]".to_owned()));

            finish(&app, &p.admin).await.unwrap();
            let again = finish(&app, &p.admin).await.unwrap_err();
            assert_eq!((again.kind(), again.to_string().as_str()), (Some(Kind::Forbidden), &*DONE.de));
            assert_eq!(finish(&app, &p.member).await.unwrap_err().kind(), Some(Kind::Forbidden));
        })
        .await;
    }
}
