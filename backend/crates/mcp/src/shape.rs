//! How entries and refusals look to an agent (specs/013 contracts/mcp.md):
//! instants in ISO 8601 with the server's offset, durations in seconds and
//! `HH:MM`, a structured answer plus the same as compact JSON text.

use std::fmt::Display;

use acta_entries::entry_store::EntryRow;
use acta_platform::db::{self, Executor, FromRow};
use acta_platform::zone::Zone;
use acta_platform::{Result, now_ms};
use acta_rules::agent::text::utf16_len;
use acta_rules::agent::time_input::{day_key_of, format_duration, format_instant};
use acta_rules::agent::window::{DayRange, is_writable_day, window_range};
use acta_rules::agent::{AgentReason, AgentRuleError};
use acta_rules::i18n::{AppLocale, t};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jiff::civil::Date;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::principal::Principal;

pub const PAGE_SIZE: usize = 100;
/// About this many characters of text per answer (R8).
const TEXT_CAP: usize = 25_000;

pub fn today(zone: &Zone, now: i64) -> Date {
    day_key_of(now, zone.tz())
}

pub fn write_window(zone: &Zone, p: &Principal, now: i64) -> DayRange {
    window_range(today(zone, now), p.window_days)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry<'a> {
    id: &'a str,
    version: i32,
    day: Date,
    start: String,
    end: String,
    duration_sec: i32,
    duration: String,
    project_id: &'a str,
    project: String,
    customer: Option<String>,
    activity_id: Option<&'a str>,
    activity: Option<String>,
    description: &'a str,
    billable: bool,
    transferred: bool,
    agent: Option<Agent<'a>>,
    writable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    not_writable_reason: Option<&'static str>,
}

#[derive(Serialize)]
struct Agent<'a> {
    via: &'a str,
    /// The key of the last change an agent made.
    key: Option<String>,
}

#[derive(FromRow)]
struct Names {
    project: Option<String>,
    customer: Option<String>,
    activity: Option<String>,
    key: Option<String>,
}

/// Names of project, customer and activity, and of the key of the last agent
/// change, for each row.
async fn load_names(org_id: &str, rows: &[EntryRow], db: impl Executor<'_>) -> Result<Vec<Names>> {
    let projects: Vec<&str> = rows.iter().map(|r| r.project_id.as_str()).collect();
    let activities: Vec<Option<&str>> = rows.iter().map(|r| r.activity_id.as_deref()).collect();
    let by_agent: Vec<Option<&str>> =
        rows.iter().map(|r| r.agent_via.is_some().then_some(r.id.as_str())).collect();
    Ok(db::query_as(
        "select p.title as project, c.name as customer, a.name as activity, k.name as key
         from unnest($2::text[], $3::text[], $4::text[]) with ordinality as e(project_id, activity_id, id, n)
         left join projects p on p.id = e.project_id and p.org_id = $1
         left join customers c on c.id = p.customer_id
         left join activities a on a.id = e.activity_id
         left join api_keys k on k.id = (
           select key_id from entry_changes
           where entry_id = e.id and via like 'mcp/%' order by seq desc limit 1)
         order by e.n",
    )
    .bind(org_id)
    .bind(projects)
    .bind(activities)
    .bind(by_agent)
    .fetch_all(db)
    .await?)
}

/// `db`: the write's transaction, so an answer sees its own change rows.
pub async fn shape_entries(
    zone: &Zone,
    p: &Principal,
    rows: &[EntryRow],
    db: impl Executor<'_>,
) -> Result<Vec<Value>> {
    if rows.is_empty() {
        return Ok(vec![]);
    }
    let names = load_names(p.org_id(), rows, db).await?;
    let range = write_window(zone, p, now_ms());
    let tz = zone.tz();
    let shaped = rows.iter().zip(names).map(|(row, names)| {
        let day = day_key_of(row.started_at, tz);
        let not_writable_reason = match row.transferred {
            true => Some("transferred"),
            false => (!is_writable_day(day, range)).then_some("window"),
        };
        serde_json::to_value(Entry {
            id: &row.id,
            version: row.version,
            day,
            start: format_instant(row.started_at, tz),
            end: format_instant(row.started_at + i64::from(row.duration_sec) * 1000, tz),
            duration_sec: row.duration_sec,
            duration: format_duration(row.duration_sec.into()),
            project_id: &row.project_id,
            project: names.project.unwrap_or_default(),
            customer: names.customer,
            activity_id: row.activity_id.as_deref(),
            activity: names.activity,
            description: &row.description,
            billable: row.billable,
            transferred: row.transferred,
            agent: row
                .agent_via
                .as_deref()
                .filter(|via| !via.is_empty())
                .map(|via| Agent { via, key: names.key }),
            writable: p.can_write() && not_writable_reason.is_none(),
            not_writable_reason,
        })
    });
    Ok(shaped.collect::<Result<_, _>>()?)
}

pub async fn shape_entry(zone: &Zone, p: &Principal, row: &EntryRow, db: impl Executor<'_>) -> Result<Value> {
    Ok(shape_entries(zone, p, std::slice::from_ref(row), db).await?.pop().unwrap_or_default())
}

/// How many of the items make a page: it ends early when the text would grow
/// past the cap (long descriptions), but never empty.
pub fn fitting<'a>(items: impl IntoIterator<Item = &'a Value>) -> usize {
    let mut size = 0;
    let fits = |item: &&Value| {
        let first = size == 0;
        size += utf16_len(&item.to_string());
        first || size <= TEXT_CAP
    };
    items.into_iter().take_while(fits).count()
}

/// A whole number without a fraction, as JavaScript writes it.
pub fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 { Value::from(n as i64) } else { Value::from(n) }
}

/// A successful answer: the object as structured content and as compact JSON.
pub fn answer(structured: Value) -> Value {
    json!({ "content": [{ "type": "text", "text": structured.to_string() }], "structuredContent": structured })
}

/// A refusal of the whole call (bad input, missing right).
pub fn tool_error(message: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": message }], "isError": true })
}

/// [`tool_error`] with the same as an object.
pub fn refused(refusal: Value) -> Value {
    let mut result = tool_error(refusal["message"].as_str().unwrap_or_default());
    result["structuredContent"] = refusal;
    result
}

/// A broken rule as a refusal in the person's language: the rules word their
/// messages in German with the specifics; other languages get the reason's text
/// with the facts the rule passed along.
pub fn refusal(p: &Principal, broken: &AgentRuleError, id: Option<&str>) -> Value {
    let mut fields = Map::new();
    if let Some(id) = id {
        fields.insert("id".to_owned(), id.into());
    }
    fields.insert("ok".to_owned(), false.into());
    fields.insert("reason".to_owned(), broken.reason.as_str().into());
    fields.insert("message".to_owned(), message(p.locale, broken).into());
    fields.extend(broken.detail.clone());
    Value::Object(fields)
}

fn message(locale: AppLocale, broken: &AgentRuleError) -> String {
    if locale == AppLocale::De {
        return broken.message.clone();
    }
    let facts: Vec<(&str, String)> = broken
        .detail
        .iter()
        .filter_map(|(key, value)| match value {
            Value::String(text) => Some((key.as_str(), text.clone())),
            Value::Number(n) => Some((key.as_str(), n.to_string())),
            _ => None,
        })
        .collect();
    let mut params: Vec<(&str, &dyn Display)> = facts.iter().map(|(k, v)| (*k, v as &dyn Display)).collect();
    if !broken.detail.contains_key("detail") {
        params.push(("detail", &broken.message));
    }
    let key = format!("mcp.reason.{}", broken.reason.as_str());
    let text = t(locale, &key, &params);
    if text == key { broken.message.clone() } else { text }
}

pub fn invalid(message: impl Into<String>) -> AgentRuleError {
    AgentRuleError::new(AgentReason::Invalid, message)
}

fn encode(text: String) -> String {
    URL_SAFE_NO_PAD.encode(text)
}

fn decode(cursor: &str) -> Option<String> {
    String::from_utf8(URL_SAFE_NO_PAD.decode(cursor.trim_end_matches('=')).ok()?).ok()
}

/// `(startedAt, id)` of the last row of a page.
pub fn encode_cursor(started_at: i64, id: &str) -> String {
    encode(format!("{started_at}:{id}"))
}

pub fn decode_cursor(cursor: &str) -> Result<(i64, String), AgentRuleError> {
    let place = decode(cursor).and_then(|text| {
        let (started_at, id) = text.split_once(':')?;
        Some((started_at.parse().ok()?, id.to_owned()))
    });
    place.ok_or_else(|| invalid("Ungültiger Cursor."))
}

pub fn encode_offset(offset: i64) -> String {
    encode(format!("o:{offset}"))
}

pub fn decode_offset(cursor: &str) -> Result<i64, AgentRuleError> {
    let offset = decode(cursor).and_then(|text| {
        let digits = text.strip_prefix("o:").filter(|d| (1..=7).contains(&d.len()))?;
        digits.bytes().all(|b| b.is_ascii_digit()).then(|| digits.parse().ok())?
    });
    offset.ok_or_else(|| invalid("Ungültiger Cursor."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursors_come_back_and_foreign_ones_are_refused() {
        assert_eq!(
            decode_cursor(&encode_cursor(1_796_716_800_000, "te-1:2")).unwrap(),
            (1_796_716_800_000, "te-1:2".into())
        );
        assert_eq!(decode_offset(&encode_offset(200)).unwrap(), 200);
        for foreign in
            ["", "!!!", "abc", &encode("x:1".into()), &encode("o:12345678".into()), &encode("o:+1".into())]
        {
            assert!(decode_offset(foreign).is_err(), "{foreign}");
            assert_eq!(decode_cursor(foreign).unwrap_err().message, "Ungültiger Cursor.");
        }
    }

    #[test]
    fn a_page_ends_before_the_cap_but_is_never_empty() {
        let item = |n: usize| Value::from("x".repeat(n));
        assert_eq!(fitting(&[item(30_000), item(1)]), 1);
        assert_eq!(fitting(&[item(12_000), item(12_000), item(12_000)]), 2);
        assert_eq!(fitting(&[]), 0);
    }

    #[test]
    fn numbers_are_written_as_in_javascript() {
        assert_eq!(json!([number(40.0), number(0.25), number(0.0)]).to_string(), "[40,0.25,0]");
    }
}
