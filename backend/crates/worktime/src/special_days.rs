//! Holidays and closures of an organisation or of one person (specs/010 D7).

use acta_accounts::memberships::get_membership;
use acta_leave::leave_requests::{Closure, notify_closure_shortfall};
use acta_platform::db;
use acta_platform::holiday_regions::{SpecialDayRow, map_special_day};
use acta_platform::ids::new_id;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::i18n::Text;
use acta_rules::leave::days::{SpecialDayKind, SpecialDayLike};
use acta_rules::permissions::Ability;
use jiff::civil::Date;

use crate::{INVALID, check};

/// Organisation-wide special days and those of members are kept by admins; a
/// personal organisation's owner keeps them for themselves (FR-023). Returns
/// the organisation.
async fn assert_access<'a>(app: &App, user: &'a Actor, user_id: Option<&str>) -> Result<&'a str> {
    let org_id = user.org()?;
    user.require(Ability::HolidaysManage)?;
    if let Some(id) = user_id.filter(|id| *id != user.id)
        && (user.solo || get_membership(app, id, org_id).await?.is_none())
    {
        return Err(Error::forbidden(Text::NONE));
    }
    Ok(org_id)
}

/// By their first day.
pub async fn list_special_days(app: &App, user: &Actor) -> Result<Vec<SpecialDayLike>> {
    let org_id = assert_access(app, user, None).await?;
    let rows: Vec<SpecialDayRow> = db::query_as(
        "select id, user_id, kind, half_day, date_from, date_to, yearly, note from special_days
         where org_id = $1 order by date_from, id",
    )
    .bind(org_id)
    .fetch_all(&app.db)
    .await?;
    rows.into_iter().map(|row| map_special_day(&app.zone, row)).collect()
}

#[derive(Clone, Copy, Debug)]
pub struct NewSpecialDay<'a> {
    pub kind: SpecialDayKind,
    pub half_day: bool,
    pub date_from: Date,
    /// `None` = one day.
    pub date_to: Option<Date>,
    pub yearly: bool,
    pub note: &'a str,
    /// `None` = everyone in the organisation.
    pub user_id: Option<&'a str>,
}

pub async fn add_special_day(app: &App, user: &Actor, day: NewSpecialDay<'_>) -> Result<String> {
    let to = day.date_to.unwrap_or(day.date_from);
    check(day.note.encode_utf16().count() <= 200, INVALID)?;
    check(to >= day.date_from, Text::new("Das Ende liegt vor dem Beginn.", "The end is before the start."))?;
    check(
        !day.yearly || to == day.date_from,
        Text::new("Jährlich gilt nur für einen Tag.", "Yearly is only for a single day."),
    )?;
    let org_id = assert_access(app, user, day.user_id).await?;
    let id = new_id("sd");
    db::query(
        "insert into special_days
           (id, org_id, user_id, kind, half_day, date_from, date_to, yearly, note, created_by, created_at)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(&id)
    .bind(org_id)
    .bind(day.user_id)
    .bind(day.kind.as_str())
    .bind(day.half_day)
    .bind(app.zone.midnight_of(day.date_from))
    .bind(app.zone.midnight_of(to))
    .bind(day.yearly)
    .bind(day.note.trim())
    .bind(&user.id)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    if day.kind == SpecialDayKind::Closure {
        // A closure beyond someone's balance is still recorded; they and the admins hear of it (D6).
        let closure = Closure { id: &id, user_id: day.user_id, from: day.date_from, to, yearly: day.yearly };
        if let Err(e) = notify_closure_shortfall(app, org_id, closure).await {
            tracing::error!(error = %e, "closure shortfall notice failed");
        }
    }
    Ok(id)
}

/// Deleting a closure is its whole undo (D6); a legacy copy goes with it (D11).
pub async fn delete_special_day(app: &App, user: &Actor, id: &str) -> Result<()> {
    let org_id = assert_access(app, user, None).await?;
    let person: Option<Option<String>> =
        db::query_scalar("select user_id from special_days where id = $1 and org_id = $2")
            .bind(id)
            .bind(org_id)
            .fetch_optional(&app.db)
            .await?;
    assert_access(app, user, person.flatten().as_deref()).await?;
    let mut tx = app.db.begin().await?;
    for sql in [
        "delete from work_absences where id = $1 and org_id = $2 and user_id is null",
        "delete from special_days where id = $1 and org_id = $2",
    ] {
        db::query(sql).bind(id).bind(org_id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
