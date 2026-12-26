//! A database of its own for each test. Other crates use it through the feature
//! `testdb` in their dev-dependencies.
//!
//! It is an SQLite file, so a test needs nothing beside it. With
//! `TEST_DATABASE_URL=postgres://…` it is a database on that server; CI runs the
//! tests on both.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code: a panic is the failed test")]

use std::panic::{AssertUnwindSafe, resume_unwind};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt;
use tokio::sync::watch;
use tokio::time::timeout;

use crate::config::{Config, Defaults};
use crate::db::postgres::Server;
use crate::events::Events;
use crate::mail::Mailer;
use crate::session::{Actor, load_actor};
use crate::storage::Storage;
use crate::zone::Zone;
use crate::{App, db, now_ms};

/// Runs `test` on a fresh database with all migrations and drops it again,
/// also when the test panics.
pub async fn with(test: impl AsyncFnOnce(App)) {
    let name = format!("acta_t_{}", uuid::Uuid::new_v4().simple());
    let folder = std::env::temp_dir().join(&name);
    let outcome = match std::env::var("TEST_DATABASE_URL") {
        Ok(server) => {
            let mut server = Server::connect(&server).await;
            let url = server.create(&name).await;
            let outcome = run(&url, &folder, test).await;
            server.drop(&name).await;
            outcome
        }
        Err(_) => run(&format!("sqlite:{}", folder.join("test.db").display()), &folder, test).await,
    };
    let _ = std::fs::remove_dir_all(&folder);
    if let Err(panic) = outcome {
        resume_unwind(panic);
    }
}

async fn run(url: &str, folder: &Path, test: impl AsyncFnOnce(App)) -> std::thread::Result<()> {
    // Held to the end: live streams take a gone sender for a shutdown.
    let (_running, shutdown) = watch::channel(false);
    AssertUnwindSafe(async {
        db::migrate(url).await.unwrap();
        let app = app(url, folder.join("files").to_str().unwrap(), shutdown);
        let pool = app.db.clone();
        let outcome = AssertUnwindSafe(test(app)).catch_unwind().await;
        // Ends the listener of the events; a connection the test still holds must not block.
        let _ = timeout(Duration::from_secs(2), pool.close()).await;
        outcome
    })
    .catch_unwind()
    .await
    .flatten()
}

fn app(url: &str, files: &str, shutdown: watch::Receiver<bool>) -> App {
    let env = |name: &str| match name {
        "DATABASE_URL" => Some(url.to_owned()),
        "STORAGE_PATH" => Some(files.to_owned()),
        "TZ" => Some("Europe/Berlin".to_owned()),
        _ => None,
    };
    let defaults =
        Defaults { data_dir: files.into(), production: false, host: "127.0.0.1", cookie_secure: false };
    let config = Config::read(&env, &defaults).unwrap();
    let http = reqwest::Client::new();
    let db = db::pool(url, 5).unwrap();
    App {
        zone: Zone::new(&config.time_zone).unwrap(),
        events: Events::start(db.clone()),
        storage: Storage::new(&config.storage, http.clone()).unwrap(),
        mail: Mailer::default(),
        config: Arc::new(config),
        db,
        shutdown,
        http,
    }
}

/// Two team organisations. The ids are readable, so a test may also write them
/// down. Nobody can sign in: the password hashes are no hashes.
pub struct People {
    /// The first organisation with its orgadmin and member, a customer, a
    /// project of it (active, billable, no budget, no lead) and an activity.
    pub org_id: String,
    pub admin: Actor,
    pub member: Actor,
    pub customer_id: String,
    pub project_id: String,
    pub activity_id: String,
    /// The second organisation with its orgadmin.
    pub other_org_id: String,
    pub other_admin: Actor,
}

pub async fn seed_people(app: &App) -> People {
    let people = "insert into organizations (id, name, slug, created_at) values
           ('org-one', 'Erste GmbH', 'erste', NOW), ('org-two', 'Zweite GmbH', 'zweite', NOW);
         insert into users (id, email, username, first_name, last_name, password_hash, org_id, initials,
                            color, created_at, updated_at) values
           ('u-admin', 'admin@one.test', 'admin', 'Ada', 'Admin', '-', 'org-one', 'AA', '#2B6CB0', NOW, NOW),
           ('u-member', 'member@one.test', 'member', 'Mia', 'Member', '-', 'org-one', 'MM', '#3D5A73', NOW, NOW),
           ('u-other', 'admin@two.test', 'other', 'Olaf', 'Other', '-', 'org-two', 'OO', '#2B6CB0', NOW, NOW);
         insert into memberships (user_id, org_id, role, created_at) values
           ('u-admin', 'org-one', 'orgadmin', NOW), ('u-member', 'org-one', 'member', NOW),
           ('u-other', 'org-two', 'orgadmin', NOW);
         insert into customers (id, org_id, name, short_name, city, color, initials) values
           ('c-one', 'org-one', 'Kundin AG', 'Kundin', 'Berlin', '#2B6CB0', 'KA');
         insert into projects (id, org_id, title, customer_id, status, budget_hours) values
           ('p-one', 'org-one', 'Projekt Eins', 'c-one', 'active', 0);
         insert into activities (id, org_id, name) values ('a-one', 'org-one', 'Entwicklung');"
        .replace("NOW", &now_ms().to_string());
    app.db.script(&people).await.unwrap();
    let actor = async |id: &str| load_actor(&app.db, id).await.unwrap().unwrap();
    People {
        org_id: "org-one".into(),
        admin: actor("u-admin").await,
        member: actor("u-member").await,
        customer_id: "c-one".into(),
        project_id: "p-one".into(),
        activity_id: "a-one".into(),
        other_org_id: "org-two".into(),
        other_admin: actor("u-other").await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acta_rules::permissions::Role;

    #[tokio::test]
    async fn people_and_a_database_that_goes_away() {
        let mut url = None;
        let failed = AssertUnwindSafe(with(async |app: App| {
            let people = seed_people(&app).await;
            assert_eq!((people.admin.role, people.member.role), (Role::Orgadmin, Role::Member));
            assert_eq!(people.other_admin.org().unwrap(), people.other_org_id);
            url = Some(app.config.database_url.clone());
            panic!("on purpose");
        }))
        .catch_unwind()
        .await;
        assert_eq!(*failed.unwrap_err().downcast::<&str>().unwrap(), "on purpose");
        let url = url.unwrap();
        match db::sqlite::file(&url) {
            Some(file) => assert!(!file.parent().unwrap().exists()),
            None => assert!(!Server::connect(&url).await.has(url.rsplit('/').next().unwrap()).await),
        }
    }
}
