//! Locking an account (specs/017): the person
//! is signed out everywhere, cannot sign in and their API keys answer 401 until
//! a platform admin unlocks it. Nothing is deleted or stopped: bookings,
//! memberships, keys, a running timer and an open clock-in stay as they are.

use acta_platform::db::{self, Connection};
use acta_platform::events::UserEvent;
use acta_platform::{App, Result, now_ms};
use acta_rules::i18n::Text;

use crate::auth::end_all_sessions;

pub const ACCOUNT_LOCKED: Text = Text::new(
    "Dieses Konto ist gesperrt. Wende dich an den Administrator.",
    "This account is locked. Please contact the administrator.",
);

/// True if a platform admin other than `user_id` can still sign in. Locks their
/// rows, so two concurrent changes cannot remove the last two.
pub async fn another_superadmin(tx: &mut Connection, user_id: &str) -> Result<bool> {
    let admins: Vec<String> = db::query_scalar(
        "select id from users where is_superadmin and disabled_at is null order by id for no key update",
    )
    .fetch_all(tx)
    .await?;
    Ok(admins.iter().any(|id| id != user_id))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Locked {
    Done,
    NotFound,
    LastAdmin,
}

pub async fn lock_account(app: &App, user_id: &str) -> Result<Locked> {
    let mut tx = app.db.begin().await?;
    let others = another_superadmin(&mut tx, user_id).await?;
    let superadmin: Option<bool> = db::query_scalar("select is_superadmin from users where id = $1")
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?;
    match superadmin {
        None => return Ok(Locked::NotFound),
        Some(true) if !others => return Ok(Locked::LastAdmin),
        Some(_) => {}
    }
    // First the account, then its sessions: a sign-in at the same moment either
    // finds the lock or its session is deleted here (`create_session`).
    db::query("update users set disabled_at = $2, updated_at = $2 where id = $1 and disabled_at is null")
        .bind(user_id)
        .bind(now_ms())
        .execute(&mut *tx)
        .await?;
    end_all_sessions(&mut tx, user_id).await?;
    tx.commit().await?;
    app.events.publish(user_id, UserEvent::Session).await;
    Ok(Locked::Done)
}

/// Opens the account again; the person signs in anew, the keys work again. One
/// that its owner has deleted stays closed (specs/026).
pub async fn unlock_account(app: &App, user_id: &str) -> Result<()> {
    db::query(
        "update users set disabled_at = null, updated_at = $2
         where id = $1 and disabled_at is not null and closed_at is null",
    )
    .bind(user_id)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    Ok(())
}
