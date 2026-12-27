//! The rules of customers, projects and activities
//! for the app's forms and for agents alike (specs/015 R7). A broken rule is an
//! `invalid` naming the field; the app shows its message, an agent gets it as a
//! refusal.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::agent::text::{cut, is_space, trim, utf16_len};
use crate::agent::{AgentReason, AgentRuleError, named};
use crate::i18n::Text;
use crate::text;

/// Characters, but for `budget_hours`.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub name: usize,
    pub title: usize,
    pub activity_name: usize,
    pub short_name: usize,
    pub city: usize,
    pub description: usize,
    pub budget_hours: f64,
}

pub const LIMITS: Limits = Limits {
    name: 200,
    title: 200,
    activity_name: 100,
    short_name: 10,
    city: 100,
    description: 5_000,
    budget_hours: 1_000_000.0,
};

named! {
    pub enum ProjectStatus {
        Active = "active",
        Paused = "paused",
        Internal = "internal",
        Done = "done",
    }
}

named! {
    pub enum MasterDataEntity {
        Customer = "customer",
        Project = "project",
        Activity = "activity",
    }
}

pub const DEFAULT_CUSTOMER_COLOR: &str = "#3D5A73";
pub const DEFAULT_ACTIVITY_COLOR: &str = "#2B6CB0";

type Checked<T> = Result<T, AgentRuleError>;

fn invalid(field: &str, message: Text) -> AgentRuleError {
    AgentRuleError::new(AgentReason::Invalid, message).with("field", field)
}

/// Trimmed text within its limits.
pub fn clean_text(value: &str, field: &str, label: &Text, min: usize, max: usize) -> Checked<String> {
    let text = trim(value);
    let length = utf16_len(text);
    if length < min {
        return Err(invalid(field, label.within(|l| format!("{l} fehlt."), |l| format!("{l} is missing."))));
    }
    if length > max {
        let message = label.within(
            |label| format!("{label} darf höchstens {max} Zeichen haben."),
            |label| format!("{label} can have {max} characters at most."),
        );
        return Err(invalid(field, message));
    }
    Ok(text.to_owned())
}

/// `#RRGGBB`, also for the colours of organisations and people.
pub fn is_color(value: &str) -> bool {
    value.strip_prefix('#').is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub fn check_color(value: &str, field: &str) -> Checked<String> {
    let color = trim(value);
    if !is_color(color) {
        return Err(invalid(
            field,
            Text::new("Die Farbe muss die Form #RRGGBB haben.", "The colour must have the form #RRGGBB."),
        ));
    }
    Ok(color.to_owned())
}

pub fn check_status(value: &str) -> Checked<ProjectStatus> {
    ProjectStatus::parse(value)
        .ok_or_else(|| invalid("status", text!("Unbekannter Status „{value}“.", "Unknown status “{value}”.")))
}

pub fn check_budget(value: f64) -> Checked<f64> {
    if !value.is_finite() || value < 0.0 {
        return Err(invalid(
            "budgetHours",
            Text::new("Das Budget muss eine Zahl ab 0 sein.", "The budget must be a number from 0."),
        ));
    }
    if value > LIMITS.budget_hours {
        let message = text!(
            "Das Budget darf höchstens {} Stunden sein.",
            "The budget can be {} hours at most.",
            LIMITS.budget_hours
        );
        return Err(invalid("budgetHours", message));
    }
    Ok(value)
}

/// A customer's short name from its name: the words' initials (up to 3), else
/// its first letters.
pub fn derive_short_name(name: &str) -> String {
    let words: Vec<&str> = name.split(is_space).filter(|w| !w.is_empty()).collect();
    if words.len() >= 2 {
        let initials: String = words.iter().take(3).filter_map(|w| w.chars().next()).collect();
        return initials.to_uppercase();
    }
    cut(&words.concat(), 3).to_uppercase()
}

/// The two letters on a customer's badge.
pub fn initials_of(short_name: &str, name: &str) -> String {
    let short_name = trim(short_name);
    cut(if short_name.is_empty() { trim(name) } else { short_name }, 2).to_uppercase()
}

/// How names are compared for an agent's duplicate check (R6).
pub fn name_key(name: &str) -> String {
    trim(name).to_lowercase()
}

/// A given colour checked; blank counts as not given.
fn color_or(input: Option<&str>, current: Option<&str>, default: &str) -> Checked<String> {
    match input.filter(|c| !trim(c).is_empty()) {
        Some(color) => check_color(color, "color"),
        None => Ok(current.unwrap_or(default).to_owned()),
    }
}

/// An id as given; blank counts as none.
fn id_or_none(id: Option<&str>) -> Option<String> {
    id.map(trim).filter(|id| !id.is_empty()).map(str::to_owned)
}

/// `None` leaves a field as it is.
#[derive(Clone, Copy, Debug, Default)]
pub struct CustomerInput<'a> {
    pub name: Option<&'a str>,
    pub short_name: Option<&'a str>,
    pub city: Option<&'a str>,
    pub color: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomerFields {
    pub name: String,
    pub short_name: String,
    pub city: String,
    pub color: String,
    pub initials: String,
}

/// A customer's fields after a change: `current` (`None` for a new one) with
/// the given fields checked and laid over it; short name and initials derived.
pub fn customer_fields(
    current: Option<&CustomerFields>,
    input: &CustomerInput<'_>,
) -> Checked<CustomerFields> {
    let name = match (input.name, current) {
        (Some(name), _) => clean_text(name, "name", &Text::new("Der Name", "The name"), 1, LIMITS.name)?,
        (None, Some(current)) => current.name.clone(),
        (None, None) => return Err(invalid("name", Text::new("Der Name fehlt.", "The name is missing."))),
    };
    let mut short_name = match input.short_name {
        Some(short) => {
            clean_text(short, "shortName", &Text::new("Das Kürzel", "The short name"), 0, LIMITS.short_name)?
        }
        None => current.map(|c| c.short_name.clone()).unwrap_or_default(),
    };
    if short_name.is_empty() {
        short_name = derive_short_name(&name);
    }
    let city = match input.city {
        Some(city) => clean_text(city, "city", &Text::new("Der Ort", "The city"), 0, LIMITS.city)?,
        None => current.map(|c| c.city.clone()).unwrap_or_default(),
    };
    let color = color_or(input.color, current.map(|c| c.color.as_str()), DEFAULT_CUSTOMER_COLOR)?;
    let initials = match current {
        Some(current) if input.short_name.is_none() && input.name.is_none() => current.initials.clone(),
        _ => initials_of(&short_name, &name),
    };
    Ok(CustomerFields { name, short_name, city, color, initials })
}

/// `None` leaves a field as it is; `Some(None)` clears customer or lead.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProjectInput<'a> {
    pub title: Option<&'a str>,
    pub customer_id: Option<Option<&'a str>>,
    pub status: Option<&'a str>,
    pub budget_hours: Option<f64>,
    pub billable: Option<bool>,
    pub lead: Option<Option<&'a str>>,
    pub description: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFields {
    pub title: String,
    pub customer_id: Option<String>,
    pub status: ProjectStatus,
    pub budget_hours: f64,
    pub billable: bool,
    pub lead: Option<String>,
    pub description: String,
}

/// A project's fields after a change (customer and lead are checked against
/// the organisation elsewhere).
pub fn project_fields(current: Option<&ProjectFields>, input: &ProjectInput<'_>) -> Checked<ProjectFields> {
    let title = match (input.title, current) {
        (Some(title), _) => {
            clean_text(title, "title", &Text::new("Der Titel", "The title"), 1, LIMITS.title)?
        }
        (None, Some(current)) => current.title.clone(),
        (None, None) => return Err(invalid("title", Text::new("Der Titel fehlt.", "The title is missing."))),
    };
    Ok(ProjectFields {
        title,
        customer_id: match input.customer_id {
            Some(id) => id_or_none(id),
            None => current.and_then(|c| c.customer_id.clone()),
        },
        status: match input.status {
            Some(status) => check_status(status)?,
            None => current.map_or(ProjectStatus::Active, |c| c.status),
        },
        budget_hours: match input.budget_hours {
            Some(hours) => check_budget(hours)?,
            None => current.map_or(0.0, |c| c.budget_hours),
        },
        billable: input.billable.or(current.map(|c| c.billable)).unwrap_or(true),
        lead: match input.lead {
            Some(id) => id_or_none(id),
            None => current.and_then(|c| c.lead.clone()),
        },
        description: match input.description {
            Some(text) => clean_text(
                text,
                "description",
                &Text::new("Die Beschreibung", "The description"),
                0,
                LIMITS.description,
            )?,
            None => current.map(|c| c.description.clone()).unwrap_or_default(),
        },
    })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ActivityInput<'a> {
    pub name: Option<&'a str>,
    pub color: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityFields {
    pub name: String,
    pub color: String,
    pub icon: Option<String>,
}

pub fn activity_fields(
    current: Option<&ActivityFields>,
    input: &ActivityInput<'_>,
) -> Checked<ActivityFields> {
    let name = match (input.name, current) {
        (Some(name), _) => {
            clean_text(name, "name", &Text::new("Der Name", "The name"), 1, LIMITS.activity_name)?
        }
        (None, Some(current)) => current.name.clone(),
        (None, None) => return Err(invalid("name", Text::new("Der Name fehlt.", "The name is missing."))),
    };
    let color = color_or(input.color, current.map(|c| c.color.as_str()), DEFAULT_ACTIVITY_COLOR)?;
    Ok(ActivityFields { name, color, icon: current.and_then(|c| c.icon.clone()) })
}

/// A row in the history: the compared fields plus `agentVia`, with the names
/// of the JSON the tables hold.
pub type Snapshot = Map<String, Value>;

const AGENT_VIA: &str = "agentVia";

impl MasterDataEntity {
    /// The compared fields; `agentVia` is restored but never compared (R4).
    pub fn snapshot_fields(self) -> &'static [&'static str] {
        match self {
            MasterDataEntity::Customer => &["name", "shortName", "city", "color", "initials"],
            MasterDataEntity::Project => {
                &["title", "customerId", "status", "budgetHours", "billable", "lead", "description"]
            }
            MasterDataEntity::Activity => &["name", "color", "icon"],
        }
    }
}

/// The snapshot of a row; what the row does not have is `null`.
pub fn snapshot_of(entity: MasterDataEntity, row: &Snapshot) -> Snapshot {
    let fields = entity.snapshot_fields().iter().chain([&AGENT_VIA]);
    fields.map(|f| ((*f).to_owned(), row.get(*f).cloned().unwrap_or(Value::Null))).collect()
}

/// `120` and `120.0` are one budget: the two backends write it differently.
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => a == b,
    }
}

/// The compared fields that differ between two snapshots.
pub fn changed_fields(
    entity: MasterDataEntity,
    before: Option<&Snapshot>,
    after: Option<&Snapshot>,
) -> Vec<&'static str> {
    let field =
        |snap: Option<&Snapshot>, f: &str| snap.and_then(|s| s.get(f)).cloned().unwrap_or(Value::Null);
    let fields = entity.snapshot_fields().iter().copied();
    fields.filter(|f| !same_value(&field(before, f), &field(after, f))).collect()
}

pub fn same_snapshot(entity: MasterDataEntity, row: Option<&Snapshot>, snap: Option<&Snapshot>) -> bool {
    row.is_some() && snap.is_some() && changed_fields(entity, row, snap).is_empty()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn customer(input: CustomerInput<'_>) -> Checked<CustomerFields> {
        customer_fields(None, &input)
    }

    fn project(input: ProjectInput<'_>) -> Checked<ProjectFields> {
        project_fields(None, &input)
    }

    /// The field a refusal names.
    fn refused<T>(result: Checked<T>) -> String {
        let e = result.err().unwrap();
        assert_eq!(e.reason, AgentReason::Invalid);
        e.detail["field"].as_str().unwrap().to_owned()
    }

    #[test]
    fn short_name_and_initials_are_derived_one_way() {
        assert_eq!(derive_short_name("Müller & Söhne GmbH"), "M&S");
        assert_eq!(derive_short_name("Acme"), "ACM");
        assert_eq!(derive_short_name("  nordlicht   werke "), "NW");
        assert_eq!(initials_of("NW", "Nordlicht Werke"), "NW");
        assert_eq!(initials_of("", "acme"), "AC");

        let created =
            customer(CustomerInput { name: Some(" Nordlicht Werke "), ..Default::default() }).unwrap();
        assert_eq!(
            serde_json::to_value(&created).unwrap(),
            json!({
                "name": "Nordlicht Werke",
                "shortName": "NW",
                "city": "",
                "color": "#3D5A73",
                "initials": "NW"
            })
        );
        // A partial change keeps what it does not name, derives again what it does.
        let change = |input| customer_fields(Some(&created), &input).unwrap();
        let moved = change(CustomerInput { city: Some("Kiel"), ..Default::default() });
        assert_eq!(moved, CustomerFields { city: "Kiel".into(), ..created.clone() });
        let short = change(CustomerInput { short_name: Some("nwk"), ..Default::default() });
        assert_eq!((short.short_name.as_str(), short.initials.as_str()), ("nwk", "NW"));
        assert_eq!(change(CustomerInput { short_name: Some(""), ..Default::default() }).short_name, "NW");
    }

    #[test]
    fn limits_colour_status_and_budget_are_refused_with_the_field() {
        let long = "x".repeat(5001);
        let a = CustomerInput { name: Some("A"), ..Default::default() };
        assert_eq!(refused(customer(CustomerInput { name: Some("   "), ..a })), "name");
        assert_eq!(refused(customer(CustomerInput { name: Some(&long[..LIMITS.name + 1]), ..a })), "name");
        assert_eq!(refused(customer(CustomerInput { short_name: Some(&long[..11]), ..a })), "shortName");
        assert_eq!(refused(customer(CustomerInput { city: Some(&long[..101]), ..a })), "city");
        assert_eq!(refused(customer(CustomerInput { color: Some("red"), ..a })), "color");
        assert_eq!(customer(CustomerInput { color: Some("#aBc123"), ..a }).unwrap().color, "#aBc123");

        let p = ProjectInput { title: Some("P"), ..Default::default() };
        assert_eq!(refused(project(ProjectInput { title: Some(""), ..p })), "title");
        assert_eq!(refused(project(ProjectInput { status: Some("archived"), ..p })), "status");
        assert_eq!(refused(project(ProjectInput { budget_hours: Some(-1.0), ..p })), "budgetHours");
        assert_eq!(refused(project(ProjectInput { budget_hours: Some(f64::INFINITY), ..p })), "budgetHours");
        assert_eq!(
            check_budget(1_000_000.5).unwrap_err().message.de,
            "Das Budget darf höchstens 1000000 Stunden sein."
        );
        assert_eq!(refused(project(ProjectInput { description: Some(&long), ..p })), "description");
        assert_eq!(
            project(ProjectInput { title: Some(" P "), ..p }).unwrap(),
            ProjectFields {
                title: "P".into(),
                customer_id: None,
                status: ProjectStatus::Active,
                budget_hours: 0.0,
                billable: true,
                lead: None,
                description: String::new(),
            }
        );
        let activity = |name| activity_fields(None, &ActivityInput { name: Some(name), color: None });
        assert_eq!(refused(activity(&long[..101])), "name");
        assert_eq!(
            activity("Workshop").unwrap(),
            ActivityFields { name: "Workshop".into(), color: "#2B6CB0".into(), icon: None }
        );
    }

    #[test]
    fn a_partial_project_change_keeps_the_other_fields() {
        let current = project(ProjectInput {
            title: Some("Relaunch"),
            customer_id: Some(Some("c1")),
            budget_hours: Some(120.0),
            lead: Some(Some("u1")),
            description: Some("Alt"),
            ..Default::default()
        })
        .unwrap();
        let change = |input| project_fields(Some(&current), &input).unwrap();
        assert_eq!(
            change(ProjectInput { budget_hours: Some(80.0), ..Default::default() }),
            ProjectFields { budget_hours: 80.0, ..current.clone() }
        );
        assert_eq!(
            change(ProjectInput { customer_id: Some(None), lead: Some(None), ..Default::default() }),
            ProjectFields { customer_id: None, lead: None, ..current.clone() }
        );
    }

    #[test]
    fn duplicates_compare_trimmed_and_case_insensitive() {
        assert_eq!(name_key("  Acme GmbH "), name_key("acme gmbh"));
        assert_ne!(name_key("Acme"), name_key("Acme2"));
    }

    #[test]
    fn snapshots_compare_without_the_marker() {
        use MasterDataEntity::Project;
        let snap = |budget: Value, via: Value| {
            let row = json!({
                "title": "P", "customerId": null, "status": "active", "budgetHours": budget,
                "billable": true, "lead": null, "description": "", "agentVia": via, "orgId": "o1"
            });
            snapshot_of(Project, row.as_object().unwrap())
        };
        let a = snap(json!(1), json!("mcp/x"));
        assert!(same_snapshot(Project, Some(&a), Some(&snap(json!(1), Value::Null))));
        assert!(same_snapshot(Project, Some(&a), Some(&snap(json!(1.0), Value::Null))));
        let c = snap(json!(2), Value::Null);
        assert!(!same_snapshot(Project, Some(&a), Some(&c)));
        assert_eq!(changed_fields(Project, Some(&a), Some(&c)), ["budgetHours"]);
        assert!(!same_snapshot(Project, None, Some(&a)));
        assert!(!a.contains_key("orgId") && a["agentVia"] == "mcp/x");
    }
}
