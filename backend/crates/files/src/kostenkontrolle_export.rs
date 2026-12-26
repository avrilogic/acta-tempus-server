//! The hours booked on one project, a row per day and description and a column
//! per person.

use std::collections::{BTreeMap, HashMap};

use acta_platform::Result;
use acta_rules::agent::text::{cut, trim};
use acta_rules::leave::dates::round2;
use icu_collator::options::CollatorOptions;
use icu_collator::{Collator, CollatorBorrowed};
use jiff::civil::Date;

use crate::export::{Cell, Column, ExportEntry, Look, Sheet, excel_date_serial, plain};

const TABLE_NAME: &str = "TabelleKostenkontrolle";
const FIXED_COLUMNS: [(&str, u32, Look); 4] = [
    ("#", 5, Look::Plain),
    ("Dev Ops Item Nr.", 14, Look::Plain),
    ("Description Feature/Task", 36, Look::Wrapped),
    ("Date", 12, Look::Date),
];
const PERSON_COLUMN_WIDTH: u32 = 9;

#[derive(Clone, Debug)]
pub struct PersonInitials {
    pub id: String,
    pub initials: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KostenkontrolleRow {
    pub dev_ops: String,
    pub description: String,
    pub date: Date,
    /// Hours of this day by the initials of who booked them.
    pub by_initials: BTreeMap<String, f64>,
}

/// `localeCompare`: the root order of Unicode, which German and English share.
fn collator() -> Result<CollatorBorrowed<'static>> {
    Ok(Collator::try_new(Default::default(), CollatorOptions::default())?)
}

/// Aggregated per description (free text) and day, in the order of the sheet.
pub fn build_kostenkontrolle_rows(
    entries: &[ExportEntry],
    users: &[PersonInitials],
) -> Result<Vec<KostenkontrolleRow>> {
    let initials: HashMap<&str, &str> = users.iter().map(|u| (u.id.as_str(), trim(&u.initials))).collect();
    let mut rows: Vec<KostenkontrolleRow> = Vec::new();
    let mut known: HashMap<(Date, &str), usize> = HashMap::new();
    for entry in entries {
        let initials = initials.get(entry.user_id.as_str()).copied().unwrap_or_default();
        if initials.is_empty() || entry.duration_sec <= 0 {
            continue;
        }
        let description = match trim(&entry.description) {
            "" => "Ohne Beschreibung",
            text => text,
        };
        let index = *known.entry((entry.day, description)).or_insert_with(|| {
            rows.push(KostenkontrolleRow {
                dev_ops: String::new(),
                description: description.to_owned(),
                date: entry.day,
                by_initials: BTreeMap::new(),
            });
            rows.len() - 1
        });
        *rows[index].by_initials.entry(initials.to_owned()).or_default() +=
            f64::from(entry.duration_sec) / 3600.0;
    }
    let collator = collator()?;
    rows.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| collator.compare(&a.description, &b.description)));
    Ok(rows)
}

/// The initials of everybody with hours in the rows, a column each.
pub fn collect_person_columns(rows: &[KostenkontrolleRow]) -> Result<Vec<String>> {
    let mut initials: Vec<String> = rows.iter().flat_map(|r| r.by_initials.keys()).cloned().collect();
    initials.sort_unstable();
    initials.dedup();
    let collator = collator()?;
    initials.sort_by(|a, b| collator.compare(a, b));
    Ok(initials)
}

pub fn build_kostenkontrolle_workbook(rows: &[KostenkontrolleRow], project_title: &str) -> Result<Vec<u8>> {
    let people = collect_person_columns(rows)?;
    let hours: Vec<Vec<Option<f64>>> = rows
        .iter()
        .map(|row| people.iter().map(|p| row.by_initials.get(p).map(|h| round2(*h))).collect())
        .collect();
    // Rounded hours are summed, as the formula does.
    let sums = (0..people.len()).map(|p| Some(round2(hours.iter().filter_map(|row| row[p]).sum())));
    let totals =
        (!rows.is_empty()).then(|| [None; FIXED_COLUMNS.len()].into_iter().chain(sums).collect::<Vec<_>>());

    let fixed =
        FIXED_COLUMNS.map(|(name, width, look)| Column { name: name.to_owned(), width, look, summed: false });
    let person = |initials: &String| Column {
        name: format!("{initials} (h)"),
        width: PERSON_COLUMN_WIDTH,
        look: Look::Plain,
        summed: true,
    };
    let cells = |((row, hours), number): ((&KostenkontrolleRow, &Vec<Option<f64>>), u32)| {
        let mut cells = vec![
            Cell::Number(number.into()),
            Cell::Text(row.dev_ops.clone()),
            Cell::Text(row.description.clone()),
            Cell::Number(excel_date_serial(row.date)),
        ];
        cells.extend(hours.iter().map(|h| h.map_or(Cell::Text(String::new()), Cell::Number)));
        cells
    };

    let title = plain(cut(project_title, 31)).replace(['\\', '/', '*', '?', ':', '[', ']'], "_");
    Sheet {
        name: if title.is_empty() { "Kostenkontrolle" } else { &title },
        table: TABLE_NAME,
        columns: fixed.into_iter().chain(people.iter().map(person)).collect(),
        rows: rows.iter().zip(&hours).zip(1..).map(cells).collect(),
        header: None,
        totals,
    }
    .into_xlsx()
}

/// Letters of ASCII and German, digits, `_`, dot and hyphen; anything between
/// them is one `_`.
fn sanitize_filename_part(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || "äöüÄÖÜß.-".contains(c) {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    cut(&out, 40).to_owned()
}

pub fn kostenkontrolle_filename(
    customer_name: Option<&str>,
    project_title: &str,
    from: &str,
    to: &str,
) -> String {
    let customer = sanitize_filename_part(customer_name.unwrap_or("Intern"));
    format!("Kostenkontrolle_{customer}_{}_{from}_{to}.xlsx", sanitize_filename_part(project_title))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn rows_by_day_and_in_the_order_of_a_dictionary() {
        let entry = |user: &str, day, duration_sec, description: &str| ExportEntry {
            user_id: user.to_owned(),
            project_id: String::new(),
            day: date(2026, 1, day),
            duration_sec,
            description: description.to_owned(),
            transferred: false,
        };
        let users = [("a", "ZO "), ("b", "ÄN"), ("c", " "), ("d", "ak")]
            .map(|(id, initials)| PersonInitials { id: id.to_owned(), initials: initials.to_owned() });
        let entries = [
            entry("a", 2, 3600, "früh"),
            entry("a", 1, 3600, "Zebra"),
            entry("b", 1, 1800, " Zebra "),
            entry("a", 1, 900, "Zebra"),
            entry("b", 1, 60, "Öl"),
            entry("b", 1, 60, "ol"),
            entry("d", 1, 60, "Apfel"),
            entry("b", 1, 60, "apfel"),
            entry("b", 1, 60, "ähnlich"),
            entry("b", 1, 60, "Oma 10"),
            entry("b", 1, 60, "Oma 9"),
            entry("b", 1, 60, ""),
            entry("c", 1, 60, "ohne Kürzel"),
            entry("b", 1, -60, "zurück"),
        ];
        let rows = build_kostenkontrolle_rows(&entries, &users).unwrap();
        let order: Vec<&str> = rows.iter().map(|r| r.description.as_str()).collect();
        assert_eq!(
            order,
            [
                "ähnlich",
                "apfel",
                "Apfel",
                "Ohne Beschreibung",
                "ol",
                "Öl",
                "Oma 10",
                "Oma 9",
                "Zebra",
                "früh"
            ]
        );
        assert_eq!(rows[8].by_initials, BTreeMap::from([("ZO".to_owned(), 1.25), ("ÄN".to_owned(), 0.5)]));
        assert_eq!(collect_person_columns(&rows).unwrap(), ["ak", "ÄN", "ZO"]);
    }

    #[test]
    fn file_names() {
        assert_eq!(
            kostenkontrolle_filename(None, " Drei ", "a", "b"),
            "Kostenkontrolle_Intern__Drei__a_b.xlsx"
        );
        assert_eq!(sanitize_filename_part("Kundin <AG> & Co: Ä-1.0"), "Kundin_AG_Co_Ä-1.0");
        assert_eq!(sanitize_filename_part(&"x".repeat(50)).len(), 40);
    }
}
