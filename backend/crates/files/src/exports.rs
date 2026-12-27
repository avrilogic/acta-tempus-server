//! Loads what the exports are built from and decides who gets them.

use acta_accounts::memberships::org_people;
use acta_platform::db::{self, FromRow};
use acta_platform::zone::{Midnight, Zone};
use acta_platform::{Actor, App, Error, Result};
use acta_rules::i18n::Text;
use acta_rules::permissions::Ability;
use jiff::ToSpan;
use jiff::civil::Date;

use crate::export::ExportEntry;
use crate::kostenkontrolle_export::{
    PersonInitials, build_kostenkontrolle_rows, build_kostenkontrolle_workbook, kostenkontrolle_filename,
};
use crate::timesheet_export::{
    PersonName, build_timesheet_day_rows, build_timesheet_workbook, timesheet_filename,
};

pub struct ExportFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// `YYYY-MM-DD` read as `new Date(y, m - 1, d)` does: a day the month does not
/// have runs into the next one, a year below 100 is one of the 1900s.
fn parse_date_param(value: Option<&str>) -> Option<Date> {
    let value = value?;
    let shape = value.len() == 10
        && value
            .bytes()
            .enumerate()
            .all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    if !shape {
        return None;
    }
    let number = |from, to| value.get(from..to)?.parse::<i16>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let year = if year < 100 { year + 1900 } else { year };
    Date::new(year, 1, 1).ok()?.checked_add((month - 1).months()).ok()?.checked_add((day - 1).days()).ok()
}

/// The first and the last day, both included.
fn period(from: Option<&str>, to: Option<&str>) -> Result<(Date, Date)> {
    let (Some(from), Some(to)) = (parse_date_param(from), parse_date_param(to)) else {
        return Err(Error::invalid(Text::new(
            "from und to müssen im Format YYYY-MM-DD sein",
            "from and to must have the format YYYY-MM-DD",
        )));
    };
    if from > to {
        return Err(Error::invalid(Text::new("from darf nicht nach to liegen", "from cannot be after to")));
    }
    Ok((from, to))
}

#[derive(FromRow)]
struct EntryRow {
    user_id: String,
    project_id: String,
    date: Midnight,
    duration_sec: i32,
    description: String,
    transferred: bool,
}

/// Entries of an organisation in a period, of one person or on one project.
async fn load_entries(
    app: &App,
    org_id: &str,
    (user_id, project_id): (Option<&str>, Option<&str>),
    (from, to): (Date, Date),
) -> Result<Vec<ExportEntry>> {
    let rows: Vec<EntryRow> = db::query_as(
        "select e.user_id, e.project_id, e.date, e.duration_sec, e.description, e.transferred
         from time_entries e join projects p on p.id = e.project_id
         where p.org_id = $1 and ($2::text is null or e.user_id = $2) and ($3::text is null or e.project_id = $3)
           and e.date >= $4 and e.date < $5
         order by e.date, e.id",
    )
    .bind(org_id)
    .bind(user_id)
    .bind(project_id)
    .bind(app.zone.midnight_of(from))
    .bind(app.zone.midnight_of(Zone::next(to)))
    .fetch_all(&app.db)
    .await?;
    let entry = |r: EntryRow| ExportEntry {
        day: app.zone.date_of(r.date.0),
        user_id: r.user_id,
        project_id: r.project_id,
        duration_sec: r.duration_sec,
        description: r.description,
        transferred: r.transferred,
    };
    Ok(rows.into_iter().map(entry).collect())
}

/// The timesheet of one person: their own, or anybody's of the organisation for
/// who may read all entries. The texts are those of the address.
pub async fn timesheet(
    app: &App,
    user: &Actor,
    user_id: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<ExportFile> {
    let forbidden = || Error::forbidden(Text::same("Forbidden"));
    let user_id = user_id
        .filter(|id| !id.is_empty())
        .ok_or_else(|| Error::invalid(Text::new("userId fehlt", "userId is missing")))?;
    let days = period(from, to)?;
    let known: Option<(i32,)> =
        db::query_as("select 1 from users where id = $1").bind(user_id).fetch_optional(&app.db).await?;
    if known.is_none() {
        return Err(Error::not_found(Text::new("Nutzer nicht gefunden", "User not found")));
    }
    let org_id = user.org_id.as_deref().ok_or_else(forbidden)?;
    // Members and former members with bookings here (plan E4).
    let people: Vec<PersonName> = org_people(app, org_id)
        .await?
        .into_iter()
        .map(|p| PersonName { id: p.id, first_name: p.first_name, last_name: p.last_name })
        .collect();
    let target = people.iter().find(|p| p.id == user_id).cloned().ok_or_else(forbidden)?;
    if !user.can(Ability::EntriesReadAll) && user.id != user_id {
        return Err(forbidden());
    }

    let entries = load_entries(app, org_id, (Some(user_id), None), days);
    let projects = db::query_as(
        "select id, title, customer_id, description, lead from projects where org_id = $1 order by id",
    )
    .bind(org_id)
    .fetch_all(&app.db);
    let customers =
        db::query_as("select id, name, short_name, city from customers where org_id = $1 order by id")
            .bind(org_id)
            .fetch_all(&app.db);
    let (entries, projects, customers) = tokio::join!(entries, projects, customers);
    let rows = build_timesheet_day_rows(&entries?, &target, &projects?, &customers?, &people);
    let today = app.zone.today();
    Ok(ExportFile {
        name: timesheet_filename(&target, from.unwrap_or_default(), to.unwrap_or_default()),
        data: tokio::task::spawn_blocking(move || build_timesheet_workbook(rows, today)).await??,
    })
}

/// The hours on one project of the organisation.
pub async fn kostenkontrolle(
    app: &App,
    user: &Actor,
    project_id: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<ExportFile> {
    if !user.can(Ability::ExportKostenkontrolle) {
        return Err(Error::forbidden(Text::same("Forbidden")));
    }
    let project_id = project_id
        .filter(|id| !id.is_empty())
        .ok_or_else(|| Error::invalid(Text::new("projectId fehlt", "projectId is missing")))?;
    let days = period(from, to)?;
    let org_id = user.org()?;
    let project: Option<(String, Option<String>)> = db::query_as(
        "select p.title, c.name from projects p left join customers c on c.id = p.customer_id
         where p.id = $1 and p.org_id = $2",
    )
    .bind(project_id)
    .bind(org_id)
    .fetch_optional(&app.db)
    .await?;
    let (title, customer) =
        project.ok_or_else(|| Error::not_found(Text::new("Projekt nicht gefunden", "Project not found")))?;

    let entries = load_entries(app, org_id, (None, Some(project_id)), days);
    let (entries, people) = tokio::join!(entries, org_people(app, org_id));
    let people: Vec<PersonInitials> =
        people?.into_iter().map(|p| PersonInitials { id: p.id, initials: p.initials }).collect();
    let rows = build_kostenkontrolle_rows(&entries?, &people)?;
    Ok(ExportFile {
        name: kostenkontrolle_filename(
            customer.as_deref(),
            &title,
            from.unwrap_or_default(),
            to.unwrap_or_default(),
        ),
        data: tokio::task::spawn_blocking(move || build_kostenkontrolle_workbook(&rows, &title)).await??,
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn days_of_the_address() {
        for (text, day) in [
            ("2026-12-25", Some(date(2026, 12, 25))),
            ("2026-02-30", Some(date(2026, 3, 2))),
            ("2026-13-01", Some(date(2027, 1, 1))),
            ("2026-00-00", Some(date(2025, 11, 30))),
            ("0026-01-01", Some(date(1926, 1, 1))),
            ("2026-1-1", None),
            ("2026-12-2é", None),
            ("", None),
        ] {
            assert_eq!(parse_date_param(Some(text)), day, "{text}");
        }
        assert!(period(Some("2026-01-02"), Some("2026-01-01")).is_err());
        assert!(period(Some("2026-01-01"), None).is_err());
    }
}
