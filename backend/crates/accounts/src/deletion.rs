//! Deletes that follow the foreign-key rules of the schema: sessions, timer, attendance, contracts and
//! documents go with their owner; bookings (`time_entries`) stay in the
//! reports, so a user or project that has some is refused by PostgreSQL itself
//! — no check-then-delete race.

use acta_platform::db;
use acta_platform::events::UserEvent;
use acta_platform::storage::{document_key, logo_key_from_path, screenshot_key};
use acta_platform::{App, Error, Result};
use acta_rules::i18n::Text;
use futures::{StreamExt, stream};

use crate::memberships::reassign_active_org;

pub const USER_HAS_BOOKINGS: Text = Text::new(
    "Das Konto hat Buchungen und kann nicht gelöscht werden — sie gehören in die Auswertungen.",
    "The account has time entries and cannot be deleted — they belong in the reports.",
);
pub const PROJECT_HAS_BOOKINGS: Text = Text::new(
    "Das Projekt hat Buchungen und kann nicht gelöscht werden. Setze es stattdessen auf „Abgeschlossen“.",
    "The project has time entries and cannot be deleted. Set it to “Completed” instead.",
);

/// False when the user still has bookings; nothing is deleted then.
pub async fn delete_user(app: &App, user_id: &str) -> Result<bool> {
    let deleted = db::query("delete from users where id = $1").bind(user_id).execute(&app.db).await;
    match deleted.map_err(Error::from) {
        // Their sessions went with them; open live streams end too.
        Ok(done) if done > 0 => app.events.publish(user_id, UserEvent::Session).await,
        Ok(_) => {}
        Err(e) if e.is_foreign_key_violation() => return Ok(false),
        Err(e) => return Err(e),
    }
    Ok(true)
}

/// Deletes an organisation with all its data, bookings included. Accounts that
/// belonged only to it go too — as before memberships existed — unless they
/// are platform admins or have bookings elsewhere; everyone else keeps their
/// other organisations (docu/feat/collaboration E4).
pub async fn delete_organization(app: &App, org_id: &str) -> Result<()> {
    let files: Vec<(i32, String)> = db::query_as(
        "select 0, logo_path from organizations where id = $1 and logo_path is not null
         union all select 1, id from documents where org_id = $1
         union all select 2, id from screenshots where org_id = $1",
    )
    .bind(org_id)
    .fetch_all(&app.db)
    .await?;

    let mut tx = app.db.begin().await?;
    db::query("delete from time_entries where project_id in (select id from projects where org_id = $1)")
        .bind(org_id)
        .execute(&mut *tx)
        .await?;
    let only_here: Vec<String> = db::query_scalar(
        "select u.id from users u join memberships m on m.user_id = u.id and m.org_id = $1
         where not u.is_superadmin
           and not exists (select 1 from memberships o where o.user_id = u.id and o.org_id <> $1)
           and not exists (select 1 from time_entries t where t.user_id = u.id)",
    )
    .bind(org_id)
    .fetch_all(&mut *tx)
    .await?;
    reassign_active_org(&mut tx, None, org_id).await?;
    db::query("delete from users where id = any($1)").bind(&only_here).execute(&mut *tx).await?;
    db::query("delete from organizations where id = $1").bind(org_id).execute(&mut *tx).await?;
    tx.commit().await?;
    if !only_here.is_empty() {
        app.events.publish_all(&only_here, UserEvent::Session).await;
    }

    let keys = files.iter().map(|(kind, name)| match kind {
        0 => logo_key_from_path(name),
        1 => document_key(name),
        _ => screenshot_key(name),
    });
    stream::iter(keys)
        .for_each_concurrent(8, async |key| {
            // The rows are gone; a file left behind costs space, not correctness.
            if let Err(e) = app.storage.delete(&key).await {
                tracing::warn!(key, error = %e, "file of a deleted organisation stays");
            }
        })
        .await;
    Ok(())
}
