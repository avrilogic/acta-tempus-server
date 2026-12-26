//! The demo organisation of an empty database. All of it is fictional.

use acta_accounts::auth::hash_password;
use acta_platform::db;
use acta_platform::zone::Midnight;
use acta_platform::{App, Result, now_ms};
use jiff::ToSpan;
use jiff::civil::time;
use serde::Deserialize;
use serde_json::Value;

const ORG_ID: &str = "org-demo";
const DATA: &str = include_str!("demo.json");

#[derive(Deserialize)]
struct Demo {
    people: Value,
    activities: Value,
    customers: Value,
    projects: Value,
    entries: Vec<Entry>,
}

/// `day` counts from today.
#[derive(Deserialize)]
struct Entry {
    day: i32,
    hour: i8,
    minute: i8,
    minutes: i32,
    project_id: String,
    activity_id: String,
    description: String,
    user_id: String,
    billable: bool,
}

/// Fills an empty database, once, also when several programs start at the same
/// moment: the lock makes them wait for each other, and under it the second
/// finds an organisation. Never in production without `ALLOW_DEMO_SEED=1`.
pub async fn seed_if_empty(app: &App) -> Result<()> {
    if !app.config.demo_seed {
        return Ok(());
    }
    let mut tx = app.db.begin().await?;
    db::lock(&mut tx, &["acta:demo-seed".to_owned()]).await?;
    if db::query_scalar("select exists (select 1 from organizations)").fetch_one(&mut *tx).await? {
        return Ok(());
    }
    let demo: Demo = serde_json::from_str(DATA)?;
    let now = now_ms();
    let member = hash_password("password123").await?;
    let admin = hash_password("superadmin").await?;

    db::query("insert into organizations (id, name, slug, created_at) values ($1, 'Nordlicht Demo GmbH', 'nordlicht', $2)")
        .bind(ORG_ID)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    // The platform admin belongs to no organisation (lands on /admin).
    db::query(
        "insert into users (id, email, username, first_name, last_name, password_hash, is_superadmin, initials,
                            color, job_title, created_at, updated_at)
         values ('usr-superadmin', 'superadmin@example.com', 'superadmin', 'Super', 'Admin', $1, true, 'SA',
                 '#44546A', 'Platform Administrator', $2, $2)",
    )
    .bind(admin)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    db::query(
        "insert into users (id, email, username, first_name, last_name, password_hash, org_id, initials, color,
                            job_title, created_at, updated_at)
         select p.value->>'id', p.value->>'email', p.value->>'username', p.value->>'first_name',
                p.value->>'last_name', $2, $3, p.value->>'initials', p.value->>'color', p.value->>'job_title', $4, $4
         from jsonb_array_elements($1) p",
    )
    .bind(&demo.people)
    .bind(member)
    .bind(ORG_ID)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    db::query(
        "insert into memberships (user_id, org_id, role, created_at)
         select id, org_id, case id when 'u-nora' then 'orgadmin' else 'member' end, $2
         from users where org_id = $1",
    )
    .bind(ORG_ID)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    let tables = [
        (
            "insert into activities (org_id, id, name, color)
             select $2, t.value->>'id', t.value->>'name', t.value->>'color' from jsonb_array_elements($1) t",
            &demo.activities,
        ),
        (
            "insert into customers (org_id, id, name, short_name, city, color, initials)
             select $2, t.value->>'id', t.value->>'name', t.value->>'short_name', t.value->>'city',
                    t.value->>'color', t.value->>'initials' from jsonb_array_elements($1) t",
            &demo.customers,
        ),
        (
            "insert into projects (org_id, id, title, customer_id, status, budget_hours, billable, lead, description)
             select $2, t.value->>'id', t.value->>'title', t.value->>'customer_id', t.value->>'status',
                    cast(t.value->>'budget_hours' as double precision), (t.value->>'billable')::boolean,
                    t.value->>'lead', t.value->>'description' from jsonb_array_elements($1) t",
            &demo.projects,
        ),
    ];
    for (sql, rows) in tables {
        db::query(sql).bind(rows).bind(ORG_ID).execute(&mut *tx).await?;
    }

    let today = app.zone.date_of(now);
    for (i, e) in demo.entries.iter().enumerate() {
        let start = today.checked_add(e.day.days())?.to_datetime(time(e.hour, e.minute, 0, 0));
        db::query(
            "insert into time_entries (id, user_id, project_id, activity_id, date, started_at, duration_sec,
                                       description, billable)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(format!("e-{}", i + 1))
        .bind(&e.user_id)
        .bind(&e.project_id)
        .bind(&e.activity_id)
        .bind(Midnight(app.zone.ms_of(start)))
        .bind(app.zone.ms_of(start))
        .bind(e.minutes * 60)
        .bind(&e.description)
        .bind(e.billable)
        .execute(&mut *tx)
        .await?;
    }

    // Developers book entries, the workshop clocks in (specs/012).
    db::query(
        "insert into work_models (id, org_id, name, weekly_hours, work_days, leave_days, created_at, updated_at)
         values ('wm-dev', $1, 'Entwicklung', 40, '[1,2,3,4,5]', 30, $2, $2),
                ('wm-shop', $1, 'Werkstatt', 38.5, '[1,2,3,4,5]', 28, $2, $2)",
    )
    .bind(ORG_ID)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    db::query(
        "insert into recording_modes (id, org_id, model_id, valid_from, mode, created_at)
         values ('rm-dev', $1, 'wm-dev', $3, 'entries', $2), ('rm-shop', $1, 'wm-shop', $3, 'clock', $2)",
    )
    .bind(ORG_ID)
    .bind(now)
    .bind(Midnight(0))
    .execute(&mut *tx)
    .await?;
    let since = app.zone.midnight_of(jiff::civil::date(2020, 1, 1));
    db::query(
        "insert into work_assignments (id, org_id, user_id, valid_from, model_id, created_at)
         select 'wa-' || user_id, org_id, user_id, $2,
                case user_id when 'u-finn' then 'wm-shop' else 'wm-dev' end, $3
         from memberships where org_id = $1 and role = 'member'",
    )
    .bind(ORG_ID)
    .bind(since)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!("demo data written");
    Ok(())
}

#[cfg(test)]
mod tests {
    use acta_accounts::auth::sign_in;
    use acta_platform::testdb;
    use std::sync::Arc;

    use super::*;

    #[tokio::test]
    async fn an_empty_database_is_filled_once() {
        testdb::with(async |app| {
            let with = |demo_seed| {
                let mut config = (*app.config).clone();
                config.demo_seed = demo_seed;
                App { config: Arc::new(config), ..app.clone() }
            };
            let count = async || -> (i64, i64) {
                db::query_as("select (select count(*) from users), (select count(*) from time_entries)")
                    .fetch_one(&app.db)
                    .await
                    .unwrap()
            };
            seed_if_empty(&with(false)).await.unwrap();
            assert_eq!(count().await, (0, 0), "not asked for");

            let app = with(true);
            let (one, two) = futures::join!(seed_if_empty(&app), seed_if_empty(&app));
            one.unwrap();
            two.unwrap();
            assert_eq!(count().await, (6, 21));
            sign_in(&app, "nora@example.com", "password123").await.map_err(|e| e.error).unwrap();
        })
        .await;
    }
}
