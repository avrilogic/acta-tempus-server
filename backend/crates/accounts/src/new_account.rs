//! A new account. Four places make one: an org admin, a platform admin (twice)
//! and the sign-up.

use acta_platform::db::{self, Connection};
use acta_platform::ids::new_id;
use acta_platform::{Error, Result, now_ms};
use acta_rules::i18n::Text;

pub const EMAIL_OR_USERNAME_TAKEN: Text =
    Text::new("E-Mail oder Benutzername bereits vergeben.", "E-mail or username is taken already.");
pub const FIELDS_MISSING: Text = Text::new("Alle Pflichtfelder ausfüllen.", "Fill in all required fields.");

const COLORS: [&str; 8] =
    ["#2B6CB0", "#3D5A73", "#A8312E", "#2E7D5B", "#C58A12", "#C0266B", "#44546A", "#5B7C92"];

/// The names are trimmed and not empty, the address is in lower case.
#[derive(Clone, Copy, Debug, Default)]
pub struct NewAccount<'a> {
    pub email: &'a str,
    pub username: &'a str,
    pub first_name: &'a str,
    pub last_name: &'a str,
    pub job_title: &'a str,
    /// From `auth::hash_password`, made before the transaction starts.
    pub password_hash: &'a str,
    pub is_superadmin: bool,
    /// Owns a personal organisation.
    pub solo: bool,
    /// The active organisation; the membership is the caller's to add.
    pub org_id: Option<&'a str>,
    pub onboarding_completed_at: Option<i64>,
    /// The address is known to be theirs (specs/027).
    pub email_confirmed: bool,
}

/// Inserts the account and returns its id. An address or a username that is
/// taken is the unique violation of the database (see [`taken`]).
pub async fn insert_account(tx: &mut Connection, a: &NewAccount<'_>) -> Result<String> {
    let (id, now) = (new_id("usr"), now_ms());
    db::query(
        "insert into users (id, email, username, first_name, last_name, password_hash, is_superadmin,
                            account_kind, org_id, initials, color, job_title, onboarding_completed_at,
                            created_at, updated_at, email_confirmed_at)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $14, $15)",
    )
    .bind(&id)
    .bind(a.email)
    .bind(a.username)
    .bind(a.first_name)
    .bind(a.last_name)
    .bind(a.password_hash)
    .bind(a.is_superadmin)
    .bind(if a.solo { "solo" } else { "team" })
    .bind(a.org_id)
    .bind(initials(a.first_name, a.last_name))
    .bind(COLORS[rand::random_range(0..COLORS.len())])
    .bind(a.job_title)
    .bind(a.onboarding_completed_at)
    .bind(now)
    .bind(a.email_confirmed.then_some(now))
    .execute(tx)
    .await?;
    Ok(id)
}

/// The refusal of a form when [`insert_account`] fails on what the person
/// entered: address or username taken, or no such organisation.
pub fn taken(e: Error) -> Error {
    if e.is_unique_violation() || e.is_foreign_key_violation() {
        Error::invalid(EMAIL_OR_USERNAME_TAKEN)
    } else {
        e
    }
}

/// First letters of both names, in capitals.
pub fn initials(first_name: &str, last_name: &str) -> String {
    first_name.chars().take(1).chain(last_name.chars().take(1)).collect::<String>().to_uppercase()
}
