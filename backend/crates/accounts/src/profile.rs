//! One's own account (`routes/profile`).

use acta_platform::db;
use acta_platform::session::Session;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::agent::text::cut;
use acta_rules::i18n::{AppLocale, Text};
use acta_rules::user_colors::USER_PROFILE_COLORS;

use crate::auth::{confirm_again, set_password, verify_password};
use crate::fields::{FormResult, at, length};
use crate::memberships::may_change_account;
use crate::new_account;

pub struct Profile<'a> {
    pub first_name: &'a str,
    pub last_name: &'a str,
    pub job_title: &'a str,
    pub initials: &'a str,
    pub color: &'a str,
    /// `None` keeps the stored one.
    pub locale: Option<AppLocale>,
}

pub async fn update_profile(app: &App, user: &Actor, input: &Profile<'_>) -> Result<()> {
    may_change_account(app, user).await?;
    let (first_name, last_name) = (input.first_name.trim(), input.last_name.trim());
    if first_name.is_empty() || last_name.is_empty() {
        return Err(Error::invalid(Text::new(
            "Vor- und Nachname sind erforderlich.",
            "First and last name are required.",
        )));
    }
    let initials = input.initials.trim().to_uppercase();
    let initials = match cut(&initials, 3) {
        "" => new_account::initials(first_name, last_name),
        some => some.to_owned(),
    };
    // Colours of the seed (superadmin #1a1a2e) are not in the palette; then the
    // form sends none, and the stored one stays.
    let color = input.color.trim();
    let color = USER_PROFILE_COLORS.contains(&color).then_some(color);
    let done = db::query(
        "update users set first_name = $2, last_name = $3, job_title = $4, initials = $5,
           color = coalesce($6, nullif(color, ''), $7), locale = coalesce($8, locale), updated_at = $9
         where id = $1",
    )
    .bind(&user.id)
    .bind(first_name)
    .bind(last_name)
    .bind(input.job_title.trim())
    .bind(initials)
    .bind(color)
    .bind(USER_PROFILE_COLORS[0])
    .bind(input.locale.map(AppLocale::as_str))
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    if done == 0 {
        return Err(Error::not_found(Text::new("Nicht gefunden", "Not found")));
    }
    Ok(())
}

/// `session`: the current one; the others end. An account without a password gets
/// its first one just after the sign-in.
pub async fn change_password(
    app: &App,
    user: &Actor,
    session: &Session,
    current: &str,
    new: &str,
    confirm: &str,
) -> FormResult<()> {
    let hash: Option<String> = db::query_scalar("select password_hash from users where id = $1")
        .bind(&user.id)
        .fetch_optional(&app.db)
        .await?;
    let hash =
        hash.ok_or_else(|| Error::not_found(Text::new("Benutzer nicht gefunden.", "User not found.")))?;
    if (current.is_empty() && !hash.is_empty()) || new.is_empty() || confirm.is_empty() {
        return Err(Error::invalid(Text::new(
            "Alle Passwortfelder ausfüllen.",
            "Fill in all password fields.",
        ))
        .into());
    }
    if length(new) < 8 {
        let message = Text::new(
            "Neues Passwort muss mindestens 8 Zeichen haben.",
            "The new password must have at least 8 characters.",
        );
        return Err(at("newPassword", Error::invalid(message)));
    }
    if new != confirm {
        let message = Text::new(
            "Neues Passwort und Bestätigung stimmen nicht überein.",
            "New password and confirmation do not match.",
        );
        return Err(at("confirmPassword", Error::invalid(message)));
    }
    if hash.is_empty() {
        confirm_again(app, user, session, "").await?;
    } else if !verify_password(&hash, current).await? {
        return Err(at(
            "currentPassword",
            Error::invalid(Text::new("Aktuelles Passwort ist falsch.", "The current password is wrong.")),
        ));
    }
    Ok(set_password(app, &user.id, new, Some(&session.id)).await?)
}
