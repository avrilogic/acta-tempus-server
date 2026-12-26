//! The hours of one person, a row per day, in the table of the billing
//! template.

use std::collections::{BTreeMap, HashMap, HashSet};

use acta_platform::Result;
use acta_platform::db::FromRow;
use acta_rules::agent::text::{is_space, trim};
use acta_rules::leave::dates::round2;
use jiff::civil::Date;
use rust_xlsxwriter::{Format, FormatAlign};

use crate::export::{Cell, Column, ExportEntry, Look, Sheet, excel_date_serial};

const TABLE_NAME: &str = "Tabelle1423456789101213";
/// The date of a row, written as in the template (not `[@Date]`).
const DATE_THIS_ROW: &str = "Tabelle1423456789101213[[#This Row],[Date]]";
const WORKING_HOURS: &str = "Working Hours";

/// Name, width (following the template), look.
const COLUMNS: [(&str, u32, Look); 13] = [
    ("Year", 6, Look::Plain),
    ("KW", 5, Look::Plain),
    ("Weekday", 12, Look::Plain),
    ("Name", 18, Look::Plain),
    ("Customer", 14, Look::Plain),
    ("Team", 12, Look::Plain),
    ("Date", 12, Look::Date),
    ("Phase", 14, Look::Plain),
    ("BLI ID & Title", 42, Look::Wrapped),
    ("Task / Bug ID & Title and/or Description", 28, Look::Wrapped),
    (WORKING_HOURS, 10, Look::Plain),
    ("Comment", 24, Look::Wrapped),
    ("In Kostenkontrolle übertragen?", 22, Look::Plain),
];

const WEEKDAYS_DE: [&str; 7] =
    ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"];

#[derive(Clone, Debug, FromRow)]
pub struct ExportProject {
    pub id: String,
    pub title: String,
    pub customer_id: Option<String>,
    pub description: String,
    pub lead: Option<String>,
}

#[derive(Clone, Debug, FromRow)]
pub struct ExportCustomer {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub city: String,
}

#[derive(Clone, Debug)]
pub struct PersonName {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
}

impl PersonName {
    fn full(&self) -> String {
        trim(&format!("{} {}", self.first_name, self.last_name)).to_owned()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimesheetDayRow {
    pub name: String,
    pub customer: String,
    pub team: String,
    pub date: Date,
    pub phase: String,
    pub bli_title: String,
    pub tasks: String,
    pub hours: f64,
    pub description: String,
    pub transferred: &'static str,
}

fn unique_join<'a>(parts: impl IntoIterator<Item = &'a str>, sep: &str) -> String {
    let mut seen = HashSet::new();
    let parts: Vec<&str> = parts.into_iter().map(trim).filter(|p| !p.is_empty() && seen.insert(*p)).collect();
    parts.join(sep)
}

fn first_filled<'a>(texts: &[&'a str]) -> &'a str {
    texts.iter().map(|t| trim(t)).find(|t| !t.is_empty()).unwrap_or_default()
}

/// One row per day with entries, the oldest first. `projects` and `customers`
/// are those of the organisation, `users` its people (for a project's lead).
pub fn build_timesheet_day_rows(
    entries: &[ExportEntry],
    target_user: &PersonName,
    projects: &[ExportProject],
    customers: &[ExportCustomer],
    users: &[PersonName],
) -> Vec<TimesheetDayRow> {
    let projects: HashMap<&str, &ExportProject> = projects.iter().map(|p| (p.id.as_str(), p)).collect();
    let customers: HashMap<&str, &ExportCustomer> = customers.iter().map(|c| (c.id.as_str(), c)).collect();
    let names: HashMap<&str, String> = users.iter().map(|u| (u.id.as_str(), u.full())).collect();

    let mut by_day: BTreeMap<Date, Vec<&ExportEntry>> = BTreeMap::new();
    for entry in entries {
        by_day.entry(entry.day).or_default().push(entry);
    }

    let name = target_user.full();
    let row = |(date, entries): (Date, Vec<&ExportEntry>)| {
        let mut customer_names = Vec::new();
        let mut leads = Vec::new();
        let mut bli_parts = Vec::new();
        for entry in &entries {
            let project = projects.get(entry.project_id.as_str());
            if let Some(c) = project.and_then(|p| customers.get(p.customer_id.as_deref()?)) {
                customer_names.push(first_filled(&[&c.city, &c.short_name, &c.name]));
            }
            if let Some(lead) = project.and_then(|p| names.get(p.lead.as_deref()?)) {
                leads.push(lead.as_str());
            }
            bli_parts.push(match project {
                Some(p) => first_filled(&[&entry.description, &p.description, &p.title]),
                None => &entry.description,
            });
        }
        let seconds: i64 = entries.iter().map(|e| i64::from(e.duration_sec)).sum();
        TimesheetDayRow {
            name: name.clone(),
            customer: unique_join(customer_names, ", "),
            team: unique_join(leads, ", "),
            date,
            phase: String::new(),
            bli_title: unique_join(bli_parts, "; "),
            tasks: String::new(),
            hours: round2(seconds as f64 / 3600.0),
            description: unique_join(entries.iter().map(|e| e.description.as_str()), "; "),
            transferred: if entries.iter().all(|e| e.transferred) { "Ja" } else { "" },
        }
    };
    by_day.into_iter().map(row).collect()
}

fn cells(row: TimesheetDayRow) -> Vec<Cell> {
    let of_date = |then: String, result: String| Cell::Formula {
        formula: format!("IF(ISBLANK({DATE_THIS_ROW}), \"\", {then})"),
        result,
    };
    let day = row.date;
    let weekday = WEEKDAYS_DE[usize::from(day.weekday().to_sunday_zero_offset().unsigned_abs())];
    vec![
        of_date(format!("YEAR({DATE_THIS_ROW})"), day.year().to_string()),
        of_date(format!("WEEKNUM({DATE_THIS_ROW}, 21)"), day.iso_week_date().week().to_string()),
        // TTTT: the template is for a German Excel.
        of_date(format!("TEXT({DATE_THIS_ROW}, \"TTTT\")"), weekday.to_owned()),
        Cell::Text(row.name),
        Cell::Text(row.customer),
        Cell::Text(row.team),
        Cell::Number(excel_date_serial(day)),
        Cell::Text(row.phase),
        Cell::Text(row.bli_title),
        Cell::Text(row.tasks),
        Cell::Number(row.hours),
        Cell::Text(row.description),
        Cell::Text(row.transferred.to_owned()),
    ]
}

/// The file. `today` names the sheet when there is nothing in it.
pub fn build_timesheet_workbook(rows: Vec<TimesheetDayRow>, today: Date) -> Result<Vec<u8>> {
    let sheet_title = rows.first().map_or(today, |r| r.date).year().to_string();
    // `+ 0.0`: the sum of nothing is −0 in Rust.
    let hours = rows.iter().map(|r| r.hours).sum::<f64>() + 0.0;
    let columns = COLUMNS.map(|(name, width, look)| Column {
        name: name.to_owned(),
        width,
        look,
        summed: name == WORKING_HOURS,
    });
    Sheet {
        name: &sheet_title,
        table: TABLE_NAME,
        totals: Some(columns.iter().map(|c| c.summed.then_some(hours)).collect()),
        columns: columns.into(),
        rows: rows.into_iter().map(cells).collect(),
        header: Some(
            Format::new()
                .set_bold()
                .set_font_color(0xFF_FF_FF)
                .set_background_color(0x1A_4F_8A)
                .set_align(FormatAlign::Center)
                .set_align(FormatAlign::VerticalCenter)
                .set_text_wrap(),
        ),
    }
    .into_xlsx()
}

pub fn timesheet_filename(user: &PersonName, from: &str, to: &str) -> String {
    let mut slug = String::new();
    let mut in_space = false;
    for c in format!("{}_{}", user.first_name, user.last_name).chars() {
        let space = is_space(c);
        if !space {
            slug.push(c);
        } else if !in_space {
            slug.push('_');
        }
        in_space = space;
    }
    format!("Rechnungsstellung_{slug}_{from}_{to}.xlsx")
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_row_per_day() {
        let person = |id: &str, first: &str, last: &str| PersonName {
            id: id.to_owned(),
            first_name: first.to_owned(),
            last_name: last.to_owned(),
        };
        let project =
            |id: &str, customer: Option<&str>, description: &str, lead: Option<&str>| ExportProject {
                id: id.to_owned(),
                title: " Titel ".to_owned(),
                customer_id: customer.map(str::to_owned),
                description: description.to_owned(),
                lead: lead.map(str::to_owned),
            };
        let customer = |id: &str, short: &str, city: &str| ExportCustomer {
            id: id.to_owned(),
            name: "Name".to_owned(),
            short_name: short.to_owned(),
            city: city.to_owned(),
        };
        let entry = |project: &str, day, duration_sec, description: &str, transferred| ExportEntry {
            user_id: "u".to_owned(),
            project_id: project.to_owned(),
            day: date(2026, 12, day),
            duration_sec,
            description: description.to_owned(),
            transferred,
        };
        let users = [person("n", "Nora", "Ärmel"), person("z", "Zoe", "")];
        let projects = [
            project("p1", Some("c1"), "", Some("n")),
            project("p2", Some("c2"), " Beschrieben ", Some("z")),
            project("p3", None, "", Some("weg")),
        ];
        let customers = [customer("c1", "Kurz", " "), customer("c2", "Zw", "Köln")];
        let entries = [
            entry("p1", 31, 3600, " Text ", true),
            entry("p1", 30, 5000, "Text", true),
            entry("p2", 30, 1234, "", true),
            entry("p3", 30, 18, "", false),
            entry("p1", 30, 0, "Text", true),
        ];
        let rows =
            build_timesheet_day_rows(&entries, &person("u", "Kai", "M"), &projects, &customers, &users);
        let first = TimesheetDayRow {
            name: "Kai M".into(),
            customer: "Kurz, Köln".into(),
            team: "Nora Ärmel, Zoe".into(),
            date: date(2026, 12, 30),
            phase: String::new(),
            bli_title: "Text; Beschrieben; Titel".into(),
            tasks: String::new(),
            hours: 1.74,
            description: "Text".into(),
            transferred: "",
        };
        assert_eq!(rows[0], first);
        assert_eq!((rows.len(), rows[1].hours, rows[1].transferred), (2, 1.0, "Ja"));
    }
}
