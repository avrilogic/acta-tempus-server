//! Organisations and the settings of the active one.

use acta_platform::db::{self, FromRow};
use acta_platform::{App, Error, Result};
use acta_rules::address::{is_reserved, is_slug};
use acta_rules::i18n::AppLocale;

use crate::fields::{Fields, FormResult, INVALID_VALUES, NAME_REQUIRED, TOO_LONG, at, length};

pub const SLUG_TAKEN: &str = "Slug bereits vergeben";
const SLUG_INVALID: &str = "Nur Kleinbuchstaben, Ziffern und Bindestriche (2–48 Zeichen)";
const HEX_COLOR: &str = "Hex-Farbe im Format #RRGGBB";

/// A row of `organizations`.
#[derive(Clone, Debug, FromRow)]
pub struct Organization {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub weekly_hours_target: f64,
    /// JSON; `acta_rules::org::parse_work_days` reads it.
    pub work_days: String,
    pub logo_path: Option<String>,
    pub primary_color: String,
    pub secondary_color: String,
    pub kind: String,
    pub screenshots_enabled: bool,
    pub uploads_enabled: Option<bool>,
    pub default_locale: String,
    pub leave_approval: bool,
    pub leave_carryover_until: String,
    pub default_leave_days: Option<f64>,
    pub agent_access: bool,
    pub agent_write_window_max: i32,
    pub created_at: i64,
}

pub async fn get_organization(app: &App, org_id: &str) -> Result<Option<Organization>> {
    Ok(db::query_as("select * from organizations where id = $1").bind(org_id).fetch_optional(&app.db).await?)
}

pub async fn is_personal_org(app: &App, org_id: &str) -> Result<bool> {
    Ok(db::query_scalar("select exists(select 1 from organizations where id = $1 and kind = 'personal')")
        .bind(org_id)
        .fetch_one(&app.db)
        .await?)
}

/// The name for a notification; empty when the organisation is gone.
pub async fn org_name(app: &App, org_id: &str) -> Result<String> {
    let name: Option<String> = db::query_scalar("select name from organizations where id = $1")
        .bind(org_id)
        .fetch_optional(&app.db)
        .await?;
    Ok(name.unwrap_or_default())
}

/// What an organisation shows at its address before the sign-in.
#[derive(FromRow)]
pub struct Door {
    pub name: String,
    pub primary_color: String,
    pub has_logo: bool,
}

/// `None` for an unknown address, and for a personal space, whose name is that
/// of a person (specs/020 FR-002).
pub async fn door(app: &App, slug: &str) -> Result<Option<Door>> {
    Ok(db::query_as(
        "select name, primary_color, coalesce(logo_path, '') <> '' as has_logo
         from organizations where slug = $1 and kind = 'team'",
    )
    .bind(slug)
    .fetch_optional(&app.db)
    .await?)
}

/// Lower case, with one dash for everything that is no letter from a to z and
/// no digit; 48 characters at most.
pub fn to_slug(name: &str) -> String {
    let name = name.to_lowercase();
    let words = name.split(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit());
    let mut slug = words.filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-");
    slug.truncate(48);
    slug.truncate(slug.trim_end_matches('-').len());
    slug
}

/// A slug for something that needs one: never empty.
pub fn slugify(value: &str) -> String {
    let slug = to_slug(value);
    if slug.is_empty() { "user".to_owned() } else { slug }
}

/// What keeps `slug` from being an organisation's address.
pub fn slug_problem(slug: &str) -> Option<&'static str> {
    if is_reserved(slug) { Some(SLUG_TAKEN) } else { (!is_slug(slug)).then_some(SLUG_INVALID) }
}

pub struct General<'a> {
    pub name: &'a str,
    pub slug: &'a str,
    pub default_locale: Option<AppLocale>,
    pub screenshots_enabled: bool,
}

pub async fn update_general(app: &App, org_id: &str, input: &General<'_>) -> FormResult<()> {
    let name = input.name.trim();
    let slug = input.slug.trim().to_lowercase();
    let mut fields = Fields::default();
    fields.check(!name.is_empty(), "name", NAME_REQUIRED);
    fields.check(length(name) <= 80, "name", TOO_LONG);
    if let Some(problem) = slug_problem(&slug) {
        fields.check(false, "slug", problem);
    }
    fields.check(input.default_locale.is_some(), "defaultLocale", INVALID_VALUES);
    fields.finish()?;
    let done = db::query(
        "update organizations set name = $2, slug = $3, default_locale = $4, screenshots_enabled = $5
         where id = $1",
    )
    .bind(org_id)
    .bind(name)
    .bind(&slug)
    .bind(input.default_locale.map(AppLocale::as_str))
    .bind(input.screenshots_enabled)
    .execute(&app.db)
    .await;
    match done.map_err(Error::from) {
        Err(e) if e.is_unique_violation() => Err(at("slug", Error::invalid(SLUG_TAKEN))),
        done => Ok(done.map(|_| ())?),
    }
}

/// `#RRGGBB`
fn is_hex_color(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
}

pub async fn update_branding(app: &App, org_id: &str, primary: &str, secondary: &str) -> FormResult<()> {
    let (primary, secondary) = (primary.trim(), secondary.trim());
    let mut fields = Fields::default();
    fields.check(is_hex_color(primary), "primaryColor", HEX_COLOR);
    fields.check(is_hex_color(secondary), "secondaryColor", HEX_COLOR);
    fields.finish()?;
    db::query("update organizations set primary_color = $2, secondary_color = $3 where id = $1")
        .bind(org_id)
        .bind(primary)
        .bind(secondary)
        .execute(&app.db)
        .await?;
    Ok(())
}

/// Agent access and its ceiling; switching off stops every key at its next
/// call (specs/013).
pub async fn update_agent_access(app: &App, org_id: &str, access: bool, window_max: i32) -> FormResult<()> {
    let mut fields = Fields::default();
    fields.check((0..=90).contains(&window_max), "agentWriteWindowMax", INVALID_VALUES);
    fields.finish()?;
    db::query("update organizations set agent_access = $2, agent_write_window_max = $3 where id = $1")
        .bind(org_id)
        .bind(access)
        .bind(window_max)
        .execute(&app.db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(to_slug("  Müller & Söhne GmbH! "), "m-ller-s-hne-gmbh");
        assert_eq!((to_slug("???"), slugify("???")), (String::new(), "user".to_owned()));
        assert_eq!(slugify(&"abc".repeat(40)).len(), 48);
        assert_eq!(slugify(&format!("{} b", "a".repeat(47))), "a".repeat(47));
        assert_eq!(slug_problem("nordlicht"), None);
        assert_eq!(slug_problem("app"), Some(SLUG_TAKEN));
        assert_eq!(slug_problem("Nord licht"), Some(SLUG_INVALID));
    }
}
