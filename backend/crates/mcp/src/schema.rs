//! Checks JSON against the small part of JSON Schema that the tools and the
//! protocol use, and words what is wrong as zod 4 does: agents read these texts.

use serde_json::{Map, Value, json};

/// The whole numbers a JSON reader in JavaScript keeps exactly.
const MAX_SAFE: i64 = 9_007_199_254_740_991;

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// Keys and positions from the outside in.
    pub path: Vec<Value>,
    pub message: String,
    /// The rest of the issue as zod prints it (`expected`, `code`, …).
    detail: Map<String, Value>,
}

impl Issue {
    pub fn path(&self) -> String {
        let parts: Vec<String> =
            self.path.iter().map(|p| p.as_str().map_or_else(|| p.to_string(), str::to_owned)).collect();
        parts.join(".")
    }
}

/// `path: message`, separated by commas.
pub fn in_a_line(issues: &[Issue]) -> String {
    let one = |i: &Issue| match i.path.is_empty() {
        true => i.message.clone(),
        false => format!("{}: {}", i.path(), i.message),
    };
    issues.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// `ZodError.message`: the issues as indented JSON.
pub fn as_json(issues: &[Issue]) -> String {
    let all: Vec<Value> = issues
        .iter()
        .map(|i| {
            let mut issue = i.detail.clone();
            issue.insert("path".to_owned(), Value::Array(i.path.clone()));
            issue.insert("message".to_owned(), Value::from(i.message.as_str()));
            Value::Object(issue)
        })
        .collect();
    serde_json::to_string_pretty(&all).unwrap_or_default()
}

/// A whole number, also when it is written `1.0`.
pub fn whole(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| {
            value.as_f64().filter(|n| n.fract() == 0.0 && n.abs() <= MAX_SAFE as f64).map(|n| n as i64)
        })
        .filter(|n| n.abs() <= MAX_SAFE)
}

/// Everything wrong with `value` (`None`: the field is missing), in the order
/// of the fields. Whole numbers written `1.0` become `1`.
pub fn check(schema: &Value, value: Option<&mut Value>, path: &[Value]) -> Vec<Issue> {
    let mut found = Check { path: path.to_vec(), issues: vec![] };
    found.value(schema, value);
    found.issues
}

struct Check {
    path: Vec<Value>,
    issues: Vec<Issue>,
}

fn type_name(value: Option<&Value>) -> &'static str {
    match value {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

/// The patterns of the tools.
fn matches(pattern: &str, text: &str) -> bool {
    let bytes = text.as_bytes();
    match pattern {
        r"^\d{4}-\d{2}-\d{2}$" => {
            bytes.len() == 10
                && bytes.iter().enumerate().all(|(i, b)| match i {
                    4 | 7 => *b == b'-',
                    _ => b.is_ascii_digit(),
                })
        }
        r"^#[0-9A-Fa-f]{6}$" => {
            bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
        }
        _ => false,
    }
}

impl Check {
    fn issue(&mut self, message: impl Into<String>, detail: Value) {
        let detail = match detail {
            Value::Object(detail) => detail,
            _ => Map::new(),
        };
        self.issues.push(Issue { path: self.path.clone(), message: message.into(), detail });
    }

    fn wrong_type(&mut self, expected: &str, value: Option<&Value>) {
        let message = format!("Invalid input: expected {expected}, received {}", type_name(value));
        self.issue(message, json!({ "expected": expected, "code": "invalid_type" }));
    }

    /// A length or a number against its bounds; `unit` for lengths.
    fn bounds(&mut self, schema: &Value, keys: (&str, &str), origin: &str, value: f64, unit: Option<&str>) {
        let limit = |key: &str| schema[key].as_f64().map(|n| (n, &schema[key]));
        let (verb, unit) = unit.map_or(("to be", String::new()), |unit| ("to have", format!(" {unit}")));
        if let Some((_, min)) = limit(keys.0).filter(|(n, _)| value < *n) {
            self.issue(format!("Too small: expected {origin} {verb} >={min}{unit}"), Value::Null);
        }
        if let Some((_, max)) = limit(keys.1).filter(|(n, _)| value > *n) {
            self.issue(format!("Too big: expected {origin} {verb} <={max}{unit}"), Value::Null);
        }
    }

    fn within(&mut self, key: Value, schema: &Value, value: Option<&mut Value>) {
        self.path.push(key);
        self.value(schema, value);
        self.path.pop();
    }

    fn value(&mut self, schema: &Value, value: Option<&mut Value>) {
        // `anyOf` only ever means "this or null".
        if let Some(either) = schema["anyOf"].as_array() {
            if !matches!(value, Some(Value::Null)) {
                self.value(&either[0], value);
            }
            return;
        }
        if let Some(options) = schema["enum"].as_array() {
            if !value.is_some_and(|v| options.contains(v)) {
                let names: Vec<String> = options.iter().map(Value::to_string).collect();
                let message = match names.as_slice() {
                    [one] => format!("Invalid input: expected {one}"),
                    all => format!("Invalid option: expected one of {}", all.join("|")),
                };
                self.issue(message, json!({ "code": "invalid_value", "values": options }));
            }
            return;
        }
        match (schema["type"].as_str().unwrap_or_default(), value) {
            ("string", Some(Value::String(text))) => {
                // Code points, not UTF-16 units.
                let length = text.chars().count() as f64;
                self.bounds(schema, ("minLength", "maxLength"), "string", length, Some("characters"));
                if let Some(pattern) = schema["pattern"].as_str().filter(|p| !matches(p, text)) {
                    self.issue(format!("Invalid string: must match pattern /{pattern}/"), Value::Null);
                }
            }
            ("boolean", Some(Value::Bool(_))) | ("", _) => {}
            ("number", Some(Value::Number(n))) => {
                self.bounds(schema, ("minimum", "maximum"), "number", n.as_f64().unwrap_or_default(), None);
            }
            ("integer", Some(value @ Value::Number(_))) => self.integer(schema, value),
            ("array", Some(Value::Array(items))) => {
                let length = items.len() as f64;
                // Too long a list is not read at all, too short a one is.
                let too_long = schema["maxItems"].as_f64().is_some_and(|max| length > max);
                if !too_long {
                    for (i, item) in items.iter_mut().enumerate() {
                        self.within(Value::from(i), &schema["items"], Some(item));
                    }
                }
                self.bounds(schema, ("minItems", "maxItems"), "array", length, Some("items"));
            }
            ("object", Some(Value::Object(fields))) => {
                let required = schema["required"].as_array();
                for (key, field) in schema["properties"].as_object().into_iter().flatten() {
                    let value = fields.get_mut(key);
                    if value.is_some() || required.is_some_and(|r| r.iter().any(|name| name == key)) {
                        self.within(Value::from(key.as_str()), field, value);
                    }
                }
            }
            // Any keys, all with the same kind of value.
            ("record", Some(Value::Object(fields))) => {
                for (key, value) in fields {
                    self.within(Value::from(key.as_str()), &schema["values"], Some(value));
                }
            }
            ("integer", value) => self.wrong_type("number", value.as_deref()),
            (expected, value) => self.wrong_type(expected, value.as_deref()),
        }
    }

    fn integer(&mut self, schema: &Value, value: &mut Value) {
        let number = value.as_f64().unwrap_or_default();
        if number.fract() != 0.0 {
            return self.issue(
                "Invalid input: expected int, received number",
                json!({ "expected": "int", "format": "safeint", "code": "invalid_type" }),
            );
        }
        match whole(value) {
            Some(n) => {
                *value = Value::from(n);
                self.bounds(schema, ("minimum", "maximum"), "number", number, None);
            }
            None if number > 0.0 => {
                self.issue(format!("Too big: expected int to be <={MAX_SAFE}"), Value::Null);
            }
            None => self.issue(format!("Too small: expected int to be >=-{MAX_SAFE}"), Value::Null),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(schema: Value, mut value: Value) -> String {
        in_a_line(&check(&schema, Some(&mut value), &[]))
    }

    #[test]
    fn words_what_is_wrong_like_zod() {
        let schema = json!({ "type": "object", "required": ["id", "items", "color"], "properties": {
            "id": { "type": "string", "minLength": 1, "maxLength": 3 },
            "items": { "type": "array", "minItems": 1, "items": {
                "type": "object", "required": ["n"], "properties": { "n": { "type": "integer", "minimum": 1 } } } },
            "color": { "type": "string", "pattern": "^#[0-9A-Fa-f]{6}$" },
            "kind": { "type": "string", "enum": ["a", "b"] },
            "lead": { "anyOf": [{ "type": "string", "enum": ["me"] }, { "type": "null" }] },
            "hours": { "type": "number", "minimum": 0 } } });
        assert_eq!(
            line(
                schema.clone(),
                json!({ "id": "", "items": [{ "n": 1.5 }, {}, { "n": "x" }, { "n": 0 }], "kind": 1, "lead": "you" })
            ),
            "id: Too small: expected string to have >=1 characters, \
             items.0.n: Invalid input: expected int, received number, \
             items.1.n: Invalid input: expected number, received undefined, \
             items.2.n: Invalid input: expected number, received string, \
             items.3.n: Too small: expected number to be >=1, \
             color: Invalid input: expected string, received undefined, \
             kind: Invalid option: expected one of \"a\"|\"b\", \
             lead: Invalid input: expected \"me\""
        );
        assert_eq!(
            line(
                schema.clone(),
                json!({ "id": "😀😀😀", "items": [], "color": "#12345G", "lead": null, "hours": -0.5, "other": 1 })
            ),
            "items: Too small: expected array to have >=1 items, \
             color: Invalid string: must match pattern /^#[0-9A-Fa-f]{6}$/, \
             hours: Too small: expected number to be >=0"
        );
        assert_eq!(line(schema, json!([])), "Invalid input: expected object, received array");
        let list = json!({ "type": "array", "maxItems": 1, "items": { "type": "string" } });
        assert_eq!(line(list, json!([1, 2])), "Too big: expected array to have <=1 items");
    }

    #[test]
    fn a_whole_number_with_a_fraction_of_zero_is_one() {
        let mut value = json!({ "version": 2.0 });
        let schema = json!({ "type": "object", "properties": { "version": { "type": "integer" } } });
        assert!(check(&schema, Some(&mut value), &[]).is_empty());
        assert_eq!(value.to_string(), r#"{"version":2}"#);
    }
}
