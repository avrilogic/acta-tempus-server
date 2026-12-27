//! Public holidays from openholidaysapi.org:
//! regions, import, its schedule, and which of them count for an organisation.

use std::collections::HashMap;
use std::time::Duration;

use acta_platform::db::{self, FromRow};
use acta_platform::holiday_regions::HolidayRegion;
use acta_platform::ids::new_id;
use acta_platform::language::say;
use acta_platform::{App, Error, Result, now_ms};
use acta_rules::i18n::Text;
use acta_rules::leave::dates::year_of;
use acta_rules::text;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::cron::Cron;

const OPENHOLIDAYS: &str = "https://openholidaysapi.org";

// ── Configuration ──────────────────────────────────────────────────────────

/// The one row of `holiday_sync_config`.
#[derive(Clone, Debug, FromRow)]
pub struct SyncConfig {
    pub cron_schedule: String,
    pub is_active: bool,
    pub years_ahead: i32,
    pub last_run_at: Option<i64>,
    /// `success` or `error`.
    pub last_run_status: Option<String>,
    pub last_run_message: Option<String>,
    pub updated_at: i64,
}

pub async fn get_or_create_config(app: &App) -> Result<SyncConfig> {
    const READ: &str = "select * from holiday_sync_config where id = 'main'";
    if let Some(config) = db::query_as(READ).fetch_optional(&app.db).await? {
        return Ok(config);
    }
    // Several replicas may get here at once on a fresh database; the first insert wins.
    db::query(
        "insert into holiday_sync_config (id, cron_schedule, is_active, years_ahead, updated_at)
         values ('main', '0 2 * * 0', false, 2, $1) on conflict do nothing",
    )
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    Ok(db::query_as(READ).fetch_one(&app.db).await?)
}

/// What is `None` stays.
#[derive(Clone, Copy, Debug, Default)]
pub struct ConfigChange<'a> {
    pub cron_schedule: Option<&'a str>,
    pub is_active: Option<bool>,
    pub years_ahead: Option<i32>,
}

pub async fn update_config(app: &App, change: ConfigChange<'_>) -> Result<()> {
    if change.cron_schedule.is_some_and(|c| !c.is_empty() && !is_valid_cron_schedule(c)) {
        return Err(Error::invalid(Text::new("Ungültiger Cron-Ausdruck", "Invalid cron expression")));
    }
    db::query(
        "update holiday_sync_config set cron_schedule = coalesce($1, cron_schedule),
           is_active = coalesce($2, is_active), years_ahead = coalesce($3, years_ahead), updated_at = $4
         where id = 'main'",
    )
    .bind(change.cron_schedule)
    .bind(change.is_active)
    .bind(change.years_ahead)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    Ok(())
}

async fn finish_run(app: &App, success: bool, message: &str) -> Result<()> {
    db::query(
        "update holiday_sync_config set last_run_at = $1, last_run_status = $2, last_run_message = $3,
           updated_at = $1 where id = 'main'",
    )
    .bind(now_ms())
    .bind(if success { "success" } else { "error" })
    .bind(message)
    .execute(&app.db)
    .await?;
    Ok(())
}

// ── The source ─────────────────────────────────────────────────────────────

/// The API at `base`, which a test replaces.
struct Source<'a> {
    app: &'a App,
    base: &'a str,
}

#[derive(Deserialize)]
struct Name {
    language: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Country {
    iso_code: String,
    name: Option<Vec<Name>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Subdivision {
    code: String,
    short_name: Option<String>,
    name: Option<Vec<Name>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PublicHoliday {
    start_date: String,
    r#type: Option<String>,
    name: Option<Vec<Name>>,
}

/// The German name, else the first one.
fn name_of(names: Option<Vec<Name>>) -> Option<String> {
    let names = names?;
    let german = names.iter().position(|n| n.language == "DE" && !n.text.is_empty()).unwrap_or(0);
    names.into_iter().nth(german).map(|n| n.text).filter(|text| !text.is_empty())
}

impl Source<'_> {
    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        // Without an end a silent server would hold the schedule for good.
        let request = self.app.http.get(format!("{}{path}", self.base)).timeout(Duration::from_secs(30));
        let answer = request.send().await?;
        if !answer.status().is_success() {
            return Err(Error::fault(format!("HTTP {}", answer.status().as_u16())));
        }
        Ok(answer.json().await?)
    }
}

// ── Regions ────────────────────────────────────────────────────────────────

/// Imports countries and their parts; returns how many were new and how many
/// known.
pub async fn refresh_regions(app: &App) -> Result<(usize, usize)> {
    refresh_regions_from(&Source { app, base: OPENHOLIDAYS }).await
}

async fn refresh_regions_from(source: &Source<'_>) -> Result<(usize, usize)> {
    let countries: Vec<Country> =
        source.get("/Countries").await.map_err(|e| Error::fault(format!("Countries API error: {e}")))?;
    let (mut added, mut updated) = (0, 0);
    for country in countries {
        let code = country.iso_code;
        let country_name = name_of(country.name).unwrap_or_else(|| code.clone());
        // Id and name of the part; the country itself has none.
        let mut regions = HashMap::from([(code.clone(), None)]);
        // A country whose parts cannot be read is imported without them.
        let parts: Result<Vec<Subdivision>> =
            source.get(&format!("/Subdivisions?countryIsoCode={code}")).await;
        for part in parts.unwrap_or_default() {
            regions.insert(part.code, name_of(part.name).or(part.short_name));
        }
        let (ids, names): (Vec<String>, Vec<Option<String>>) = regions.into_iter().unzip();
        let inserted: Vec<bool> = db::query_scalar(
            "insert into holiday_regions
               (id, country_code, country_name, subdivision_code, subdivision_name, created_at)
             select r.id, $1, $2, nullif(r.id, $1), r.name, $5 from unnest($3::text[], $4::text[]) r (id, name)
             where true
             on conflict (id) do update set country_name = excluded.country_name,
               subdivision_name = excluded.subdivision_name
             returning created_at = $5",
        )
        .bind(&code)
        .bind(&country_name)
        .bind(ids)
        .bind(names)
        .bind(now_ms())
        .fetch_all(&source.app.db)
        .await?;
        let new = inserted.iter().filter(|new| **new).count();
        added += new;
        updated += inserted.len() - new;
    }
    Ok((added, updated))
}

/// Every region by name, a country after its parts.
pub async fn list_regions(app: &App) -> Result<Vec<HolidayRegion>> {
    Ok(db::query_as(
        "select *, false as subscribed from holiday_regions order by country_name, subdivision_name nulls last, id",
    )
    .fetch_all(&app.db)
    .await?)
}

/// The region's row, or `None`.
async fn region(app: &App, id: &str) -> Result<Option<HolidayRegion>> {
    Ok(db::query_as("select *, false as subscribed from holiday_regions where id = $1")
        .bind(id)
        .fetch_optional(&app.db)
        .await?)
}

/// The regions whose holidays apply to an organisation.
pub async fn set_subscription(app: &App, org_id: &str, region_id: &str, subscribed: bool) -> Result<()> {
    if region(app, region_id).await?.is_none() {
        return Err(Error::not_found(Text::new("Region nicht gefunden", "Region not found")));
    }
    let sql = if subscribed {
        "insert into org_holiday_regions (org_id, region_id) values ($1, $2) on conflict do nothing"
    } else {
        "delete from org_holiday_regions where org_id = $1 and region_id = $2"
    };
    db::query(sql).bind(org_id).bind(region_id).execute(&app.db).await?;
    Ok(())
}

// ── Import ─────────────────────────────────────────────────────────────────

/// Replaces the holidays of a region; returns how many there are, 0 when the
/// source did not answer.
async fn sync_region(source: &Source<'_>, region: &HolidayRegion, years_ahead: i32) -> Result<usize> {
    let app = source.app;
    let this_year = year_of(app.zone.today());
    let mut holidays: Vec<(String, String, String)> = Vec::new();
    // Fetch everything first: the slow part must not run while the region's
    // holidays are deleted.
    for year in this_year..=this_year.saturating_add(years_ahead) {
        let mut path = format!(
            "/PublicHolidays?countryIsoCode={}&languageIsoCode=DE&validFrom={year}-01-01&validTo={year}-12-31",
            region.country_code
        );
        if let Some(part) = &region.subdivision_code {
            path += &format!("&subdivisionCode={part}");
        }
        let found: Vec<PublicHoliday> = match source.get(&path).await {
            Ok(found) => found,
            // Keep the region's current holidays rather than replacing them with a partial set.
            Err(e) => {
                tracing::warn!(region = region.id, year, error = %e, "holidays not fetched, region left unchanged");
                return Ok(0);
            }
        };
        for holiday in found {
            let name = name_of(holiday.name).unwrap_or_else(|| "Feiertag".to_owned());
            if holidays.iter().any(|(date, known, _)| *date == holiday.start_date && *known == name) {
                continue;
            }
            let kind =
                holiday.r#type.filter(|t| !t.is_empty()).map_or("public".to_owned(), |t| t.to_lowercase());
            holidays.push((holiday.start_date, name, kind));
        }
    }

    // Readers see the old or the new set, never an empty one; a concurrent sync
    // of the same region cannot add duplicates (unique index + do nothing).
    let count = holidays.len();
    let (dates, names, kinds) = holidays.into_iter().collect::<(Vec<_>, Vec<_>, Vec<_>)>();
    let mut tx = app.db.begin().await?;
    db::query("delete from imported_holidays where region_id = $1")
        .bind(&region.id)
        .execute(&mut *tx)
        .await?;
    db::query(
        "insert into imported_holidays (id, region_id, date, name, type)
         select h.id, $1, h.date, h.name, h.type
         from unnest($2::text[], $3::text[], $4::text[], $5::text[]) h (id, date, name, type) where true
         on conflict do nothing",
    )
    .bind(&region.id)
    .bind(dates.iter().map(|_| new_id("hol")).collect::<Vec<_>>())
    .bind(dates)
    .bind(names)
    .bind(kinds)
    .execute(&mut *tx)
    .await?;
    db::query("update holiday_regions set last_synced_at = $2 where id = $1")
        .bind(&region.id)
        .bind(now_ms())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(count)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SyncResult {
    pub success: bool,
    pub message: String,
}

/// Imports the holidays of every region. A failure is a result, kept in the
/// configuration for the administrators to see.
pub async fn run_sync(app: &App) -> SyncResult {
    run_sync_from(&Source { app, base: OPENHOLIDAYS }).await
}

async fn run_sync_from(source: &Source<'_>) -> SyncResult {
    let app = source.app;
    let run = async {
        let config = get_or_create_config(app).await?;
        let regions = list_regions(app).await?;
        let result = if regions.is_empty() {
            let message = Text::new(
                "Keine Regionen vorhanden. Bitte zuerst Regionen importieren.",
                "There are no regions yet. Please import regions first.",
            );
            SyncResult { success: false, message: say(&message) }
        } else {
            let mut total = 0;
            for region in &regions {
                total += sync_region(source, region, config.years_ahead).await?;
            }
            let message = text!(
                "{} Regionen synchronisiert, {total} Feiertage importiert.",
                "{} regions synchronised, {total} holidays imported.",
                regions.len()
            );
            SyncResult { success: true, message: say(&message) }
        };
        finish_run(app, result.success, &result.message).await?;
        Ok::<_, Error>(result)
    };
    match run.await {
        Ok(result) => result,
        Err(e) => {
            let message = text!("Fehler beim Synchronisieren: {e}", "Error while synchronising: {e}");
            let message = say(&message);
            if let Err(e) = finish_run(app, false, &message).await {
                tracing::warn!(error = %e, "result of the holiday import not kept");
            }
            SyncResult { success: false, message }
        }
    }
}

// ── Schedule ───────────────────────────────────────────────────────────────
//
// Every replica ticks once a minute and claims the latest due slot with a
// conditional UPDATE: exactly one of them runs each slot, and a changed
// schedule applies everywhere at the next tick without a broadcast. See
// docu/feat/multi-node/02_plan.md E3.

/// A slot missed while nothing was running is caught up, but not one older
/// than this: a deploy after a long pause should not trigger a stale run.
const MAX_CATCH_UP_MS: i64 = 24 * 60 * 60 * 1000;

pub fn is_valid_cron_schedule(expression: &str) -> bool {
    Cron::parse(expression).is_some()
}

/// Imports the holidays when a slot is due. To be called once a minute, the
/// next time only after it has returned: an import takes minutes.
pub async fn tick(app: &App) {
    if let Err(e) = tick_from(&Source { app, base: OPENHOLIDAYS }, now_ms()).await {
        tracing::error!(error = %e, "holidays: tick failed");
    }
}

/// Whether this call ran the import.
async fn tick_from(source: &Source<'_>, now: i64) -> Result<bool> {
    let app = source.app;
    let config = get_or_create_config(app).await?;
    if !config.is_active {
        return Ok(false);
    }
    let slot =
        Cron::parse(&config.cron_schedule).and_then(|c| c.latest_slot(&app.zone, now, MAX_CATCH_UP_MS));
    // Slots before the last change of the configuration or run are not run retroactively.
    let Some(slot) = slot.filter(|slot| *slot >= config.updated_at) else { return Ok(false) };
    let claimed = db::query(
        "update holiday_sync_config set claimed_slot_at = $1
         where id = 'main' and is_active and (claimed_slot_at is null or claimed_slot_at < $1)",
    )
    .bind(slot)
    .execute(&app.db)
    .await?;
    if claimed == 0 {
        return Ok(false); // another replica has this slot
    }
    tracing::info!(slot = %app.zone.at(slot), "holidays: scheduled import started");
    let result = run_sync_from(source).await;
    tracing::info!(message = result.message, "holidays: scheduled import done");
    Ok(true)
}

// ── Reading ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, FromRow)]
pub struct Holiday {
    pub id: String,
    pub region_id: String,
    /// `YYYY-MM-DD`
    pub date: String,
    pub name: String,
    pub r#type: String,
}

/// The imported holidays of one region and year, for the administrators.
pub async fn preview(app: &App, region_id: &str, year: i32) -> Result<(HolidayRegion, Vec<Holiday>)> {
    let region =
        region(app, region_id).await?.ok_or_else(|| Error::not_found(Text::same("Region not found")))?;
    let holidays = db::query_as(
        "select * from imported_holidays where region_id = $1 and date >= $2 and date <= $3 order by date, id",
    )
    .bind(region_id)
    .bind(format!("{year}-01-01"))
    .bind(format!("{year}-12-31"))
    .fetch_all(&app.db)
    .await?;
    Ok((region, holidays))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code: a panic is the failed test")]

    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use acta_platform::testdb::{seed_people, with};
    use acta_rules::leave::dates::key_of;
    use axum::extract::{Query, State};
    use axum::http::StatusCode;
    use axum::routing::get;
    use axum::{Json, Router};
    use serde_json::{Value, json};

    use super::*;
    use crate::leave::load_day_context;

    /// What the made-up source was asked for, and whether it fails.
    #[derive(Clone, Default)]
    struct Fake {
        asked: Arc<AtomicUsize>,
        down: Arc<AtomicUsize>,
    }

    /// The source on a port of its own.
    async fn serve(fake: Fake) -> String {
        let texts =
            |de: &str, en: &str| json!([{ "language": "EN", "text": en }, { "language": "DE", "text": de }]);
        let countries =
            json!([{ "isoCode": "DE", "name": texts("Deutschland", "Germany") }, { "isoCode": "XX" }]);
        let parts = json!([{ "code": "DE-BY", "shortName": "BY", "name": texts("Bayern", "Bavaria") }]);
        let subdivisions =
            async move |Query(q): Query<HashMap<String, String>>| match q["countryIsoCode"].as_str() {
                "DE" => Ok(Json(parts)),
                _ => Err(StatusCode::NOT_FOUND),
            };
        let holidays = async move |State(fake): State<Fake>, Query(q): Query<HashMap<String, String>>| {
            fake.asked.fetch_add(1, Ordering::SeqCst);
            if fake.down.load(Ordering::SeqCst) > 0 {
                return Err(StatusCode::BAD_GATEWAY);
            }
            let day = q["validFrom"].clone();
            let new_year =
                json!({ "startDate": day, "type": "Public", "name": texts("Neujahr", "New Year") });
            // Twice in the answer, and one without a name.
            let unnamed = json!({ "startDate": q["validTo"] });
            Ok(Json(json!([new_year, new_year, unnamed]) as Value))
        };
        let router = Router::new()
            .route("/Countries", get(async move || Json(countries)))
            .route("/Subdivisions", get(subdivisions))
            .route("/PublicHolidays", get(holidays))
            .with_state(fake);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await });
        base
    }

    #[tokio::test]
    async fn regions_and_holidays_are_imported_and_survive_a_failure() {
        with(async |app: App| {
            let fake = Fake::default();
            let base = serve(fake.clone()).await;
            let source = Source { app: &app, base: &base };
            let none = run_sync_from(&source).await;
            assert_eq!(none.message, "Keine Regionen vorhanden. Bitte zuerst Regionen importieren.");
            assert_eq!(refresh_regions_from(&source).await.unwrap(), (3, 0));
            assert_eq!(refresh_regions_from(&source).await.unwrap(), (0, 3));
            let regions = list_regions(&app).await.unwrap();
            let names: Vec<_> = regions
                .iter()
                .map(|r| (r.id.as_str(), r.country_name.as_str(), r.subdivision_name.as_deref()))
                .collect();
            let expected =
                [("DE-BY", "Deutschland", Some("Bayern")), ("DE", "Deutschland", None), ("XX", "XX", None)];
            assert_eq!(names, expected);

            // Three regions, this year and two ahead, two holidays each.
            let done = run_sync_from(&source).await;
            assert_eq!(done.message, "3 Regionen synchronisiert, 18 Feiertage importiert.");
            let year = year_of(app.zone.today());
            let seen = async || {
                let (_, holidays) = preview(&app, "DE-BY", year).await.unwrap();
                holidays.into_iter().map(|h| (h.date, h.name, h.r#type)).collect::<Vec<_>>()
            };
            let of = |day: &str, name: &str| (format!("{year}-{day}"), name.to_owned(), "public".to_owned());
            let imported = [of("01-01", "Neujahr"), of("12-31", "Feiertag")];
            assert_eq!(seen().await, imported);
            fake.down.store(1, Ordering::SeqCst);
            assert_eq!(
                run_sync_from(&source).await.message,
                "3 Regionen synchronisiert, 0 Feiertage importiert."
            );
            assert_eq!(seen().await, imported);
            let config = get_or_create_config(&app).await.unwrap();
            assert_eq!(config.last_run_status.as_deref(), Some("success"));

            // They count for the organisation that chose the region.
            let people = seed_people(&app).await;
            let (from, to) = (key_of(year, 1, 1), key_of(year, 12, 30));
            let holidays_of = async |org: &str| {
                let person = load_day_context(&app.db, &app.zone, "u-member", org, from, to).await.unwrap();
                person.ctx.imported_holidays
            };
            set_subscription(&app, &people.org_id, "DE-BY", true).await.unwrap();
            assert_eq!(holidays_of(&people.org_id).await, HashMap::from([(from, "Neujahr".to_owned())]));
            assert!(holidays_of(&people.other_org_id).await.is_empty());
            set_subscription(&app, &people.org_id, "DE-BY", false).await.unwrap();
            assert!(holidays_of(&people.org_id).await.is_empty());
            assert!(set_subscription(&app, &people.org_id, "FR", true).await.is_err());
        })
        .await;
    }

    #[tokio::test]
    async fn one_of_two_ticks_gets_the_slot() {
        with(async |app: App| {
            let fake = Fake::default();
            let base = serve(fake.clone()).await;
            let source = Source { app: &app, base: &base };
            refresh_regions_from(&source).await.unwrap();
            let now = now_ms();
            assert!(!tick_from(&source, now).await.unwrap(), "switched off at first");

            let on = ConfigChange {
                cron_schedule: Some("* * * * *"),
                is_active: Some(true),
                years_ahead: Some(0),
            };
            update_config(&app, on).await.unwrap();
            assert!(!tick_from(&source, now).await.unwrap(), "slots before the change are not run");
            assert_eq!(fake.asked.load(Ordering::SeqCst), 0);

            let next = now_ms() + 120_000;
            let (a, b) = tokio::join!(tick_from(&source, next), tick_from(&source, next));
            assert!(a.unwrap() != b.unwrap());
            assert_eq!(fake.asked.load(Ordering::SeqCst), 3, "one import of three regions");
            assert!(!tick_from(&source, next).await.unwrap());
            assert!(tick_from(&source, next + 60_000).await.unwrap(), "the slot after it");

            let bad = ConfigChange { cron_schedule: Some("jeden Tag"), ..Default::default() };
            assert_eq!(update_config(&app, bad).await.unwrap_err().to_string(), "Ungültiger Cron-Ausdruck");
        })
        .await;
    }
}
