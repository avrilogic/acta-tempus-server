//! The holiday regions an organisation can subscribe to, the ones it does, and
//! their imported holidays. Read by the
//! team's work time settings and by a personal organisation's profile.

use acta_rules::leave::dates::parse_key;
use acta_rules::leave::days::{SpecialDayKind, SpecialDayLike, special_day_on};
use serde::Deserialize;

use crate::db::{self, FromRow};
use crate::zone::{Midnight, Zone};
use crate::{App, Error, Result};

#[derive(Clone, Debug, FromRow)]
pub struct HolidayRegion {
    pub id: String,
    pub country_code: String,
    pub country_name: String,
    pub subdivision_code: Option<String>,
    pub subdivision_name: Option<String>,
    pub last_synced_at: Option<i64>,
    pub created_at: i64,
    /// By the organisation asked for.
    pub subscribed: bool,
}

#[derive(Clone, Debug, FromRow)]
pub struct ImportedHoliday {
    pub id: String,
    pub region_id: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub name: String,
    pub r#type: String,
    /// An organisation-wide special day on the same date replaces it (specs/010 D7).
    #[sqlx(skip)]
    pub is_overridden: bool,
}

#[derive(Clone, Debug)]
pub struct HolidayRegions {
    pub all_regions: Vec<HolidayRegion>,
    /// Of the subscribed regions, by day.
    pub imported_holidays: Vec<ImportedHoliday>,
}

impl HolidayRegions {
    pub fn subscribed_region_ids(&self) -> impl Iterator<Item = &str> {
        self.all_regions.iter().filter(|r| r.subscribed).map(|r| r.id.as_str())
    }
}

/// A row of `special_days` for the rules.
#[derive(Clone, Debug, FromRow, Deserialize)]
pub struct SpecialDayRow {
    pub id: String,
    pub user_id: Option<String>,
    pub kind: String,
    #[serde(deserialize_with = "db::flag")]
    pub half_day: bool,
    pub date_from: Midnight,
    pub date_to: Midnight,
    #[serde(deserialize_with = "db::flag")]
    pub yearly: bool,
    pub note: String,
}

pub fn map_special_day(zone: &Zone, row: SpecialDayRow) -> Result<SpecialDayLike> {
    Ok(SpecialDayLike {
        kind: SpecialDayKind::parse(&row.kind)
            .ok_or_else(|| Error::fault(format!("special day {}: kind {:?}", row.id, row.kind)))?,
        date_from: zone.date_of(row.date_from.0),
        date_to: zone.date_of(row.date_to.0),
        id: row.id,
        user_id: row.user_id,
        half_day: row.half_day,
        yearly: row.yearly,
        note: row.note,
    })
}

pub async fn load_holiday_regions(app: &App, org_id: &str) -> Result<HolidayRegions> {
    let all_regions = db::query_as(
        "select r.*, s.org_id is not null as subscribed
         from holiday_regions r left join org_holiday_regions s on s.region_id = r.id and s.org_id = $1
         order by r.country_name, r.subdivision_name nulls last",
    )
    .bind(org_id)
    .fetch_all(&app.db)
    .await?;
    let mut imported_holidays: Vec<ImportedHoliday> = db::query_as(
        "select h.* from imported_holidays h join org_holiday_regions s on s.region_id = h.region_id
         where s.org_id = $1 order by h.date, h.id",
    )
    .bind(org_id)
    .fetch_all(&app.db)
    .await?;
    let rows: Vec<SpecialDayRow> = db::query_as(
        "select * from special_days where org_id = $1 and user_id is null order by date_from, id",
    )
    .bind(org_id)
    .fetch_all(&app.db)
    .await?;
    let org_wide = rows.into_iter().map(|row| map_special_day(&app.zone, row)).collect::<Result<Vec<_>>>()?;
    for holiday in &mut imported_holidays {
        holiday.is_overridden =
            parse_key(&holiday.date).is_some_and(|day| org_wide.iter().any(|s| special_day_on(s, day)));
    }
    Ok(HolidayRegions { all_regions, imported_holidays })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdb;

    #[tokio::test]
    async fn subscriptions_and_overrides() {
        testdb::with(async |app: App| {
            let people = testdb::seed_people(&app).await;
            app.db.script(
                "insert into holiday_regions (id, country_code, country_name, subdivision_name, created_at) values
                   ('DE', 'DE', 'Deutschland', null, 1), ('DE-BE', 'DE', 'Deutschland', 'Berlin', 1),
                   ('AT', 'AT', 'Oesterreich', null, 1);
                 insert into org_holiday_regions (org_id, region_id) values
                   ('org-one', 'DE'), ('org-one', 'DE-BE'), ('org-two', 'AT');
                 insert into imported_holidays (id, region_id, date, name) values
                   ('h1', 'DE', '2026-12-25', 'Weihnachten'), ('h2', 'DE-BE', '2026-03-08', 'Frauentag'),
                   ('h3', 'AT', '2026-12-08', 'Empfaengnis'), ('h4', 'DE', '2026-05-01', 'Tag der Arbeit');",
            )
            .await
            .unwrap();
            // Every year for all; the other one is for the member alone.
            for (id, user, day, yearly) in [
                ("s1", None, "2020-12-25", true),
                ("s2", Some(&people.member.id), "2026-05-01", false),
                ("s3", None, "2027-03-08", true),
            ] {
                let day = app.zone.midnight_of(day.parse().unwrap());
                db::query(
                    "insert into special_days (id, org_id, user_id, kind, date_from, date_to, yearly, created_at)
                     values ($1, 'org-one', $2, 'holiday', $3, $3, $4, 1)",
                )
                .bind(id)
                .bind(user)
                .bind(day)
                .bind(yearly)
                .execute(&app.db)
                .await
                .unwrap();
            }
            let found = load_holiday_regions(&app, &people.org_id).await.unwrap();
            let regions: Vec<_> = found.all_regions.iter().map(|r| r.id.as_str()).collect();
            assert_eq!(regions, ["DE-BE", "DE", "AT"], "the country after its parts");
            assert_eq!(found.subscribed_region_ids().collect::<Vec<_>>(), ["DE-BE", "DE"]);
            let holidays: Vec<_> =
                found.imported_holidays.iter().map(|h| (h.id.as_str(), h.is_overridden)).collect();
            assert_eq!(holidays, [("h2", false), ("h4", false), ("h1", true)]);
        })
        .await;
    }
}
