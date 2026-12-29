//! People delete their own account (specs/026). What an organisation has to keep
//! stays with it under the person's name; everything else goes.

use std::collections::BTreeSet;

use acta_platform::db::{self, Connection, FromRow};
use acta_platform::events::UserEvent;
use acta_platform::session::Session;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::i18n::Text;

use crate::account_lock::another_superadmin;
use crate::auth::{confirm_again, end_all_sessions};
use crate::deletion::{Wiped, has_records, wipe};
use crate::fields::FormResult;
use crate::people::tell_admins_left;

const LAST_SUPERADMIN: Text = Text::new(
    "Du bist der letzte Superadmin. Gib das Recht zuerst jemand anderem.",
    "You are the last superadmin. Give the right to somebody else first.",
);
const NEEDS_ADMIN: Text = Text::new(
    "Eine deiner Organisationen hätte dann keinen Org-Admin mehr. Mach zuerst jemand anderen dazu.",
    "One of your organisations would be without an org admin. Make somebody else one first.",
);
const RUNNING: Text = Text::new(
    "Die Stoppuhr läuft noch, oder du bist noch eingestempelt. Beende das zuerst.",
    "The timer is still running, or you are still clocked in. Stop that first.",
);
const CHANGED: Text = Text::new(
    "Inzwischen hat sich etwas geändert. Sieh dir noch einmal an, was gelöscht wird.",
    "Something has changed in the meantime. Look again at what is deleted.",
);

#[derive(Clone, Debug, FromRow)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub personal: bool,
}

/// What becomes of the organisations, and what stands in the way.
#[derive(Debug, Default)]
pub struct Farewell {
    /// Go with everything in them.
    pub deleted: Vec<Place>,
    /// Keep what the person recorded there.
    pub kept: Vec<Place>,
    /// Would be without an org admin.
    pub blocked: Vec<Place>,
    pub last_superadmin: bool,
    /// A timer or a clock-in in an organisation that stays.
    pub running: bool,
}

impl Farewell {
    fn obstacle(&self) -> Option<Text> {
        if self.last_superadmin {
            Some(LAST_SUPERADMIN)
        } else if !self.blocked.is_empty() {
            Some(NEEDS_ADMIN)
        } else {
            self.running.then_some(RUNNING)
        }
    }

    fn deleted_ids(&self) -> Vec<String> {
        self.deleted.iter().map(|p| p.id.clone()).collect()
    }
}

pub async fn preview(app: &App, me: &Actor) -> Result<Farewell> {
    look(&mut *app.db.begin().await?, &me.id).await
}

async fn look(tx: &mut Connection, user_id: &str) -> Result<Farewell> {
    #[derive(FromRow)]
    struct Row {
        id: String,
        name: String,
        personal: bool,
        orgadmin: bool,
        others: bool,
        other_admins: bool,
    }
    let rows: Vec<Row> = db::query_as(
        "select o.id, o.name, o.kind = 'personal' as personal, m.role = 'orgadmin' as orgadmin,
                exists(select 1 from memberships x where x.org_id = o.id and x.user_id <> $1) as others,
                exists(select 1 from memberships x where x.org_id = o.id and x.user_id <> $1
                       and x.role = 'orgadmin') as other_admins
         from memberships m join organizations o on o.id = m.org_id where m.user_id = $1
         order by o.kind, o.name",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut farewell = Farewell::default();
    for Row { id, name, personal, orgadmin, others, other_admins } in rows {
        let place = Place { id, name, personal };
        if personal || (orgadmin && !others) {
            farewell.deleted.push(place);
        } else if orgadmin && !other_admins {
            farewell.blocked.push(place);
        }
    }
    let deleted = farewell.deleted_ids();
    farewell.kept = db::query_as(concat!(
        "select o.id, o.name, o.kind = 'personal' as personal from organizations o, users u
         where u.id = $1 and not (o.id = any($2)) and ",
        has_records!(),
        " order by o.name"
    ))
    .bind(user_id)
    .bind(&deleted)
    .fetch_all(&mut *tx)
    .await?;
    (farewell.last_superadmin, farewell.running) = db::query_as(
        "select exists(select 1 from users where id = $1 and is_superadmin)
                  and not exists(select 1 from users where id <> $1 and is_superadmin and disabled_at is null),
                exists(select 1 from active_timers where user_id = $1 and not (org_id = any($2)))
                  or exists(select 1 from attendance_records where user_id = $1 and not (org_id = any($2))
                            and clocked_out is null and not unresolved)",
    )
    .bind(user_id)
    .bind(&deleted)
    .fetch_one(tx)
    .await?;
    Ok(farewell)
}

/// `seen`: the organisations that the person was shown as deleted.
pub async fn delete_account(
    app: &App,
    me: &Actor,
    session: &Session,
    password: &str,
    seen: &[&str],
) -> FormResult<()> {
    confirm_again(app, me, session, password).await?;
    let mut tx = app.db.begin().await?;
    lock(&mut tx, me).await?;
    let farewell = look(&mut tx, &me.id).await?;
    if let Some(reason) = farewell.obstacle() {
        return Err(Error::conflict(reason).into());
    }
    let deleted = farewell.deleted_ids();
    if deleted.iter().map(String::as_str).collect::<BTreeSet<_>>() != seen.iter().copied().collect() {
        return Err(Error::conflict(CHANGED).into());
    }

    let mut wiped = Wiped::default();
    for org_id in &deleted {
        wiped.add(wipe(&mut tx, org_id).await?);
    }
    let left: Vec<String> = db::query_scalar("select org_id from memberships where user_id = $1")
        .bind(&me.id)
        .fetch_all(&mut *tx)
        .await?;
    end_all_sessions(&mut tx, &me.id).await?;
    for sql in ["delete from org_invites where email = $1", "delete from mail_codes where email = $1"] {
        db::query(sql).bind(&me.email).execute(&mut *tx).await?;
    }
    db::query("update agent_reports set user_id = null, person_name = '—' where user_id = $1")
        .bind(&me.id)
        .execute(&mut *tx)
        .await?;
    if farewell.kept.is_empty() {
        db::query("delete from users where id = $1").bind(&me.id).execute(&mut *tx).await?;
    } else {
        close(&mut tx, &me.id).await?;
    }
    tx.commit().await?;

    app.events.publish(&me.id, UserEvent::Session).await;
    wiped.finish(app).await;
    for org_id in &left {
        // The account is gone; that somebody does not hear of it changes nothing.
        if let Err(e) = tell_admins_left(app, me, org_id).await {
            tracing::warn!(org_id, error = %e, "org admins not told of a deleted account");
        }
    }
    Ok(())
}

/// Nobody joins or leaves these organisations, books for the person or takes the
/// other platform admin away until this is done.
async fn lock(tx: &mut Connection, me: &Actor) -> Result<()> {
    if me.is_superadmin {
        another_superadmin(tx, &me.id).await?;
    }
    for sql in [
        "select id from users where id = $1 for update",
        "select id from organizations where id in (select org_id from memberships where user_id = $1)
         order by id for update",
    ] {
        db::query(sql).bind(&me.id).execute(&mut *tx).await?;
    }
    Ok(())
}

/// Leaves the name, the initials and the colour for the reports.
async fn close(tx: &mut Connection, user_id: &str) -> Result<()> {
    for sql in [
        "delete from memberships where user_id = $1",
        "delete from former_memberships where user_id = $1",
        "delete from active_timers where user_id = $1",
        "delete from agent_timer_ops where user_id = $1",
        "delete from api_keys where user_id = $1",
        "delete from identities where user_id = $1",
        "delete from notifications where user_id = $1",
        "delete from mails where user_id = $1",
    ] {
        db::query(sql).bind(user_id).execute(&mut *tx).await?;
    }
    db::query(
        "update users set email = id || '@deleted.invalid', username = id, password_hash = '', job_title = '',
                org_id = null, is_superadmin = false, locale = null, notification_prefs = '{}',
                weekly_hours_target = null, email_confirmed_at = null, disabled_at = $2, closed_at = $2, updated_at = $2
         where id = $1",
    )
    .bind(user_id)
    .bind(now_ms())
    .execute(tx)
    .await?;
    Ok(())
}
