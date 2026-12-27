//! Deletes that follow the foreign-key rules of the schema: sessions, timer, attendance, contracts and
//! documents go with their owner; bookings (`time_entries`) stay in the
//! reports, so a user or project that has some is refused by PostgreSQL itself
//! — no check-then-delete race.

use acta_platform::db::{self, Connection};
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

/// Whether the organisation `o` holds something that the person `u` recorded there
/// and that it may have to keep (specs/026 FR-004).
macro_rules! has_records {
    () => {
        "(exists(select 1 from time_entries r join projects p on p.id = r.project_id
                 where r.user_id = u.id and p.org_id = o.id)
          or exists(select 1 from attendance_records r where r.user_id = u.id and r.org_id = o.id)
          or exists(select 1 from work_absences r where r.user_id = u.id and r.org_id = o.id)
          or exists(select 1 from leaves r where r.user_id = u.id and r.org_id = o.id)
          or exists(select 1 from leave_years r where r.user_id = u.id and r.org_id = o.id)
          or exists(select 1 from leave_adjustments r where r.user_id = u.id and r.org_id = o.id)
          or exists(select 1 from work_time_contracts r where r.user_id = u.id and r.org_id = o.id)
          or exists(select 1 from documents r where r.user_id = u.id and r.org_id = o.id)
          or exists(select 1 from screenshots r where r.user_id = u.id and r.org_id = o.id))"
    };
}
pub(crate) use has_records;

/// What has to happen once the rows are gone for good.
#[derive(Default)]
pub(crate) struct Wiped {
    /// Accounts that went along.
    people: Vec<String>,
    files: Vec<String>,
}

impl Wiped {
    pub(crate) fn add(&mut self, other: Wiped) {
        self.people.extend(other.people);
        self.files.extend(other.files);
    }

    /// After the commit: ends open live streams and removes the files.
    pub(crate) async fn finish(self, app: &App) {
        if !self.people.is_empty() {
            app.events.publish_all(&self.people, UserEvent::Session).await;
        }
        stream::iter(self.files)
            .for_each_concurrent(8, async |key| {
                // The rows are gone; a file left behind costs space, not correctness.
                if let Err(e) = app.storage.delete(&key).await {
                    tracing::warn!(key, error = %e, "file of a deleted organisation stays");
                }
            })
            .await;
    }
}

/// Deletes an organisation with all its data, bookings included. Accounts that
/// belonged only to it go too — as before memberships existed — unless they
/// are platform admins or another organisation keeps something of theirs;
/// everyone else keeps their other organisations (docu/feat/collaboration E4).
pub async fn delete_organization(app: &App, org_id: &str) -> Result<()> {
    let mut tx = app.db.begin().await?;
    let wiped = wipe(&mut tx, org_id).await?;
    tx.commit().await?;
    wiped.finish(app).await;
    Ok(())
}

pub(crate) async fn wipe(tx: &mut Connection, org_id: &str) -> Result<Wiped> {
    let files: Vec<(i32, String)> = db::query_as(
        "select 0, logo_path from organizations where id = $1 and logo_path is not null
         union all select 1, id from documents where org_id = $1
         union all select 2, id from screenshots where org_id = $1",
    )
    .bind(org_id)
    .fetch_all(&mut *tx)
    .await?;
    db::query("delete from time_entries where project_id in (select id from projects where org_id = $1)")
        .bind(org_id)
        .execute(&mut *tx)
        .await?;
    let people: Vec<String> = db::query_scalar(concat!(
        "select u.id from users u join memberships m on m.user_id = u.id and m.org_id = $1
         where not u.is_superadmin
           and not exists (select 1 from memberships o where o.user_id = u.id and o.org_id <> $1)
           and not exists (select 1 from organizations o where o.id <> $1 and ",
        has_records!(),
        ")"
    ))
    .bind(org_id)
    .fetch_all(&mut *tx)
    .await?;
    reassign_active_org(&mut *tx, None, org_id).await?;
    db::query("delete from users where id = any($1)").bind(&people).execute(&mut *tx).await?;
    db::query("delete from organizations where id = $1").bind(org_id).execute(&mut *tx).await?;
    // A closed account stays for the organisations that keep something of it.
    db::query(concat!(
        "delete from users as u where u.closed_at is not null
           and not exists (select 1 from organizations o where ",
        has_records!(),
        ")"
    ))
    .execute(&mut *tx)
    .await?;
    let key = |(kind, name): (i32, String)| match kind {
        0 => logo_key_from_path(&name),
        1 => document_key(&name),
        _ => screenshot_key(&name),
    };
    Ok(Wiped { people, files: files.into_iter().map(key).collect() })
}
