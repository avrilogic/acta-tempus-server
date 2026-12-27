//! Organisations and the settings of the active one.

use acta_platform::db::{self, Connection, FromRow};
use acta_platform::ids::new_id;
use acta_platform::{App, Error, Result, now_ms};
use acta_rules::address::{is_reserved, is_slug, to_slug};
use acta_rules::i18n::{AppLocale, Text};

use crate::fields::{Fields, FormError, FormResult, INVALID_VALUES, NAME_REQUIRED, TOO_LONG, at, length};

pub const SLUG_TAKEN: Text = Text::new("Diese Adresse ist schon vergeben.", "This address is taken already.");
const SLUG_INVALID: Text = Text::new(
    "Nur Kleinbuchstaben, Ziffern und Bindestriche (2–48 Zeichen)",
    "Lower-case letters, digits and hyphens only (2–48 characters)",
);
const HEX_COLOR: Text = Text::new("Hex-Farbe im Format #RRGGBB", "Hex colour in the format #RRGGBB");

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
    /// The name of its own provider, if people can sign in with it.
    pub provider: Option<String>,
    pub provider_required: bool,
}

/// `None` for an unknown address, and for a personal space, whose name is that
/// of a person (specs/020 FR-002).
pub async fn door(app: &App, slug: &str) -> Result<Option<Door>> {
    Ok(db::query_as(
        "select o.name, o.primary_color, coalesce(o.logo_path, '') <> '' as has_logo, p.label as provider,
                coalesce(p.required, false) as provider_required
         from organizations o left join org_providers p on p.org_id = o.id and p.enabled
         where o.slug = $1 and o.kind = 'team'",
    )
    .bind(slug)
    .fetch_optional(&app.db)
    .await?)
}

/// The id of a team.
pub async fn team_by_slug(app: &App, slug: &str) -> Result<Option<String>> {
    Ok(db::query_scalar("select id from organizations where slug = $1 and kind = 'team'")
        .bind(slug)
        .fetch_optional(&app.db)
        .await?)
}

/// A slug for something that needs one: never empty.
pub fn slugify(value: &str) -> String {
    let slug = to_slug(value);
    if slug.is_empty() { "user".to_owned() } else { slug }
}

/// What keeps `slug` from being an organisation's address.
pub fn slug_problem(slug: &str) -> Option<Text> {
    if is_reserved(slug) { Some(SLUG_TAKEN) } else { (!is_slug(slug)).then_some(SLUG_INVALID) }
}

/// Whether `slug` belongs to an organisation already.
pub async fn is_taken(app: &App, slug: &str) -> Result<bool> {
    Ok(db::query_scalar("select exists(select 1 from organizations where slug = $1)")
        .bind(slug)
        .fetch_one(&app.db)
        .await?)
}

/// The name and the address of a new team, checked. An empty address is made
/// from the name.
#[derive(Clone, Debug)]
pub struct NewTeam {
    name: String,
    slug: String,
}

impl NewTeam {
    /// What is wrong belongs to the fields with these names.
    pub fn check(name: &str, slug: &str, fields: [&'static str; 2]) -> FormResult<Self> {
        let (name, slug) = (name.trim(), slug.trim().to_lowercase());
        let slug = if slug.is_empty() { to_slug(name) } else { slug };
        let mut wrong = Fields::default();
        wrong.check(!name.is_empty(), fields[0], NAME_REQUIRED);
        wrong.check(length(name) <= 80, fields[0], TOO_LONG);
        if let Some(problem) = slug_problem(&slug).filter(|_| !name.is_empty()) {
            wrong.check(false, fields[1], problem);
        }
        wrong.finish()?;
        Ok(Self { name: name.to_owned(), slug })
    }

    pub fn slug(&self) -> &str {
        &self.slug
    }

    /// Returns the id. A taken address is the unique violation of the database.
    pub async fn insert(&self, tx: &mut Connection) -> Result<String> {
        let id = new_id("org");
        db::query(
            "insert into organizations (id, name, slug, kind, created_at) values ($1, $2, $3, 'team', $4)",
        )
        .bind(&id)
        .bind(&self.name)
        .bind(&self.slug)
        .bind(now_ms())
        .execute(tx)
        .await?;
        Ok(id)
    }
}

/// A taken address at its field.
pub fn slug_taken(field: &'static str, e: Error) -> FormError {
    if e.is_unique_violation() { at(field, Error::invalid(SLUG_TAKEN)) } else { e.into() }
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
    done.map(|_| ()).map_err(|e| slug_taken("slug", e.into()))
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
        assert_eq!(slugify("???"), "user");
        assert_eq!(slug_problem("nordlicht"), None);
        assert_eq!(slug_problem("app"), Some(SLUG_TAKEN));
        assert_eq!(slug_problem("Nord licht"), Some(SLUG_INVALID));

        let team = |name, slug| NewTeam::check(name, slug, ["name", "slug"]);
        assert_eq!(team(" Müller & Söhne ", "").unwrap().slug(), "mueller-soehne");
        assert_eq!(team("Müller", " Mueller-Bau ").unwrap().slug(), "mueller-bau");
        let problems = |name, slug| team(name, slug).unwrap_err().fields;
        assert_eq!(problems(" ", ""), [("name", NAME_REQUIRED.to_owned())]);
        assert_eq!(problems("Login", ""), [("slug", SLUG_TAKEN.to_owned())]);
        assert_eq!(problems("東京", ""), [("slug", SLUG_INVALID.to_owned())]);
    }
}
