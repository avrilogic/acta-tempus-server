//! The pure rules of the forward to postgate (specs/016): how a report and a
//! repeat are written into postgate's contract (`postgate/v1/report.proto`,
//! JSON as protojson writes it), how its answers map back, and the frames of a
//! Connect stream.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Serialize;
use serde_json::Value;
use url::Url;

use super::report::{ReportContent, ReportKind, ReportSource, filled, format_report_time};
use super::text::{cut, trim, utf16_len};

/// Characters.
#[derive(Clone, Copy, Debug)]
pub struct PostgateLimits {
    pub text: usize,
    pub reporter: usize,
    pub context: usize,
    pub client: usize,
    pub app_version: usize,
    pub page: usize,
    pub browser: usize,
}

/// postgate's limits (report.proto): what ActaTempus sends stays inside them.
pub const POSTGATE_LIMITS: PostgateLimits = PostgateLimits {
    text: 20_000,
    reporter: 200,
    context: 16_000,
    client: 100,
    app_version: 100,
    page: 1000,
    browser: 500,
};

pub fn postgate_kind(kind: ReportKind) -> &'static str {
    match kind {
        ReportKind::Bug => "KIND_BUG",
        ReportKind::Idea => "KIND_IDEA",
        ReportKind::Note => "KIND_NOTE",
    }
}

pub fn postgate_source(source: ReportSource) -> &'static str {
    match source {
        ReportSource::Agent => "SOURCE_AGENT",
        ReportSource::Person => "SOURCE_PERSON",
    }
}

named! {
    pub enum LocalStatus {
        Open = "open",
        Done = "done",
        Discarded = "discarded",
    }
}

named! {
    pub enum UpdateKind {
        Reply = "reply",
        Status = "status",
        Forwarded = "forwarded",
        Deleted = "deleted",
    }
}

/// An enum as protojson writes it: its name, or its number from a client that
/// sends numbers. The position in `values` is the number.
fn enum_value<T: Copy>(value: &Value, values: &[(&str, Option<T>)]) -> Option<T> {
    match value {
        Value::Number(n) => values.get(usize::try_from(n.as_u64()?).ok()?),
        Value::String(name) => values.iter().find(|(n, _)| n == name),
        _ => None,
    }?
    .1
}

/// postgate's status in ActaTempus' three (integration.md): NEW/OPEN → open,
/// DONE → done, DECLINED → discarded.
pub fn local_status(value: &Value) -> Option<LocalStatus> {
    enum_value(
        value,
        &[
            ("STATUS_UNSPECIFIED", None),
            ("STATUS_NEW", Some(LocalStatus::Open)),
            ("STATUS_OPEN", Some(LocalStatus::Open)),
            ("STATUS_DONE", Some(LocalStatus::Done)),
            ("STATUS_DECLINED", Some(LocalStatus::Discarded)),
        ],
    )
}

pub fn update_kind(value: &Value) -> Option<UpdateKind> {
    enum_value(
        value,
        &[
            ("UPDATE_KIND_UNSPECIFIED", None),
            ("UPDATE_KIND_REPLY", Some(UpdateKind::Reply)),
            ("UPDATE_KIND_STATUS", Some(UpdateKind::Status)),
            ("UPDATE_KIND_FORWARDED", Some(UpdateKind::Forwarded)),
            ("UPDATE_KIND_DELETED", Some(UpdateKind::Deleted)),
        ],
    )
}

/// An int64 as protojson writes it (a string), or a number; 0 when missing or
/// not a positive whole number.
pub fn int64(value: &Value) -> i64 {
    let n = match value {
        Value::String(s) => trim(s).parse().ok(),
        other => other.as_i64(),
    };
    n.filter(|n| *n > 0).unwrap_or(0)
}

/// A protojson timestamp (RFC 3339) as epoch milliseconds.
pub fn timestamp_ms(value: &Value) -> Option<i64> {
    Some(value.as_str()?.parse::<Timestamp>().ok()?.as_millisecond())
}

/// The number of an issue URL (`…/issues/42`).
pub fn issue_number(url: &str) -> Option<i32> {
    let mut rest = url;
    loop {
        // One slash may end a match and start the next: `/issues/issues/5`.
        rest = &rest[rest.find("/issues/")? + "/issues".len()..];
        let (digits, after) = rest[1..].split_at(rest[1..].bytes().take_while(u8::is_ascii_digit).count());
        if !digits.is_empty() && (after.is_empty() || after.starts_with(['/', '?', '#'])) {
            return digits.parse().ok().filter(|n| *n > 0);
        }
    }
}

/// A plain http(s) link, for the issue a member forwarded to.
pub fn safe_link(url: &str) -> Option<String> {
    let url = Url::parse(trim(url)).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.into())
}

/// Cut to `max` characters with a visible mark; unchanged when it fits.
pub fn clip(value: &str, max: usize) -> String {
    const MARK: &str = " … (gekürzt)";
    if utf16_len(value) <= max {
        return value.to_owned();
    }
    format!("{}{MARK}", cut(value, max.saturating_sub(utf16_len(MARK))))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContextEntry {
    pub name: &'static str,
    pub value: String,
}

#[derive(Clone, Copy, Debug)]
pub struct SubmittedReport<'a> {
    pub id: &'a str,
    pub number: i32,
    pub source: ReportSource,
    pub kind: ReportKind,
    pub title: &'a str,
    pub content: ReportContent<'a>,
    pub user_id: Option<&'a str>,
    pub person_name: &'a str,
    pub org_name: Option<&'a str>,
    pub key_name: Option<&'a str>,
    pub key_prefix: Option<&'a str>,
    pub client: &'a str,
    pub app_version: &'a str,
    pub page: Option<&'a str>,
    pub browser: Option<&'a str>,
}

/// The context of a submission: the number, who sent it, the call
/// (contracts/postgate.md).
pub fn submit_context(r: &SubmittedReport<'_>) -> Vec<ContextEntry> {
    let number = format!("#{}", r.number);
    let key = filled(r.key_name).map(|name| format!("{name} ({}…)", r.key_prefix.unwrap_or("")));
    [
        ("report", Some(number.as_str())),
        ("organisation", r.org_name),
        ("key", key.as_deref()),
        ("tool", r.content.tool),
        ("arguments", r.content.arguments),
        ("result", r.content.result),
    ]
    .into_iter()
    .filter_map(|(name, value)| Some((name, value.filter(|v| !trim(v).is_empty())?)))
    .map(|(name, value)| ContextEntry { name, value: clip(value, POSTGATE_LIMITS.context) })
    .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reporter {
    pub r#ref: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitReportRequest {
    pub request_id: String,
    pub external_id: String,
    pub kind: &'static str,
    pub source: &'static str,
    pub title: String,
    pub text: String,
    pub reporter: Reporter,
    pub client: String,
    pub app_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser: Option<String>,
    pub context: Vec<ContextEntry>,
    /// Base64.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<String>,
}

/// `SubmitReport` for a stored report (contracts/postgate.md). Built only from
/// what never changes on the report, so a retry sends the same request
/// (postgate compares a hash of it, plan R2). `screenshot` is base64.
pub fn submit_request(r: &SubmittedReport<'_>, screenshot: Option<String>) -> SubmitReportRequest {
    let within = |value: &str, max: usize| cut(value, max).to_owned();
    let limits = POSTGATE_LIMITS;
    SubmitReportRequest {
        request_id: r.id.to_owned(),
        external_id: r.id.to_owned(),
        kind: postgate_kind(r.kind),
        source: postgate_source(r.source),
        title: r.title.to_owned(),
        text: r.content.text.to_owned(),
        reporter: Reporter {
            r#ref: within(r.user_id.unwrap_or(""), limits.reporter),
            name: within(r.person_name, limits.reporter),
        },
        client: within(r.client, limits.client),
        app_version: within(r.app_version, limits.app_version),
        page: filled(r.page).map(|page| within(page, limits.page)),
        browser: filled(r.browser).map(|browser| within(browser, limits.browser)),
        context: submit_context(r),
        screenshot: screenshot.filter(|s| !s.is_empty()),
    }
}

/// A repeat as the plain text of `AppendToReport` (FR-004): the count and
/// time, the new text, then the call and the answer, cut so the whole stays
/// inside postgate's 20,000 characters.
pub fn repeat_text(count: i32, at: i64, send: ReportContent<'_>, zone: &TimeZone) -> String {
    let head = format!("Erneut gemeldet ({count}×) · {}\n\n{}", format_report_time(at, zone), send.text);
    let call = match (filled(send.tool), filled(send.arguments)) {
        (None, None) => None,
        (tool, arguments) => {
            let tool = tool.map(|t| format!(": {t}")).unwrap_or_default();
            Some(format!("Aufruf{tool}{}", arguments.map(|a| format!("\n{a}")).unwrap_or_default()))
        }
    };
    let answer = filled(send.result).map(|result| format!("Antwort:\n{result}"));

    // The call first, the answer gets what is left, at least half when it needs it.
    let room = (POSTGATE_LIMITS.text - 4).saturating_sub(utf16_len(&head));
    let answer_len = answer.as_deref().map_or(0, utf16_len);
    let call = call.map(|call| clip(&call, room - answer_len.min(room.div_ceil(2))));
    let left = room.saturating_sub(call.as_deref().map_or(0, utf16_len));
    let answer = answer.map(|answer| clip(&answer, left));
    let parts: Vec<String> = [Some(head), call, answer].into_iter().flatten().collect();
    clip(&parts.join("\n\n"), POSTGATE_LIMITS.text)
}

// ── Connect frames (plan R1) ────────────────────────────────────────────────

/// Flag of the last frame of a stream: it carries `{ error?, metadata? }`.
pub const END_STREAM: u8 = 0x02;

/// One message of a Connect stream: a flag byte, the length (4 bytes,
/// big-endian), the JSON.
pub fn frame(json: &str, flags: u8) -> Vec<u8> {
    let length = u32::try_from(json.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(5 + json.len());
    out.push(flags);
    out.extend(length.to_be_bytes());
    out.extend(json.as_bytes());
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub flags: u8,
    pub json: String,
}

/// Splits the bytes of a Connect stream into frames, however the chunks fall.
#[derive(Debug, Default)]
pub struct FrameReader {
    buffer: Vec<u8>,
}

impl FrameReader {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Frame> {
        self.buffer.extend(chunk);
        let mut frames = Vec::new();
        let mut rest = self.buffer.as_slice();
        while let Some((&[flags, a, b, c, d], body)) = rest.split_first_chunk() {
            let length = usize::try_from(u32::from_be_bytes([a, b, c, d])).unwrap_or(usize::MAX);
            let Some((json, after)) = body.split_at_checked(length) else { break };
            frames.push(Frame { flags, json: String::from_utf8_lossy(json).into_owned() });
            rest = after;
        }
        self.buffer = rest.to_vec();
        frames
    }

    /// Bytes of an unfinished frame.
    pub fn pending(&self) -> usize {
        self.buffer.len()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const REPORT: SubmittedReport<'_> = SubmittedReport {
        id: "rep-00000000-0000-4000-8000-000000000001",
        number: 42,
        source: ReportSource::Agent,
        kind: ReportKind::Idea,
        title: "Mehr Filter",
        content: ReportContent {
            text: "Bitte nach Kunde filtern.",
            tool: Some("list_entries"),
            arguments: Some("{\n  \"customer\": \"x\"\n}"),
            result: None,
        },
        user_id: Some("u-kai"),
        person_name: "Kai Beispiel",
        org_name: Some("Demo GmbH"),
        key_name: Some("Laptop"),
        key_prefix: Some("atk_0123456789abcdef"),
        client: "mcp/claude-code",
        app_version: "0.2.0",
        page: None,
        browser: None,
    };

    #[test]
    fn a_submission_ids_enums_reporter_only_non_empty_context() {
        let sent = submit_request(&REPORT, None);
        assert_eq!(
            serde_json::to_value(&sent).unwrap(),
            json!({
                "requestId": REPORT.id,
                "externalId": REPORT.id,
                "kind": "KIND_IDEA",
                "source": "SOURCE_AGENT",
                "title": "Mehr Filter",
                "text": "Bitte nach Kunde filtern.",
                "reporter": { "ref": "u-kai", "name": "Kai Beispiel" },
                "client": "mcp/claude-code",
                "appVersion": "0.2.0",
                "context": [
                    { "name": "report", "value": "#42" },
                    { "name": "organisation", "value": "Demo GmbH" },
                    { "name": "key", "value": "Laptop (atk_0123456789abcdef…)" },
                    { "name": "tool", "value": "list_entries" },
                    { "name": "arguments", "value": "{\n  \"customer\": \"x\"\n}" }
                ]
            })
        );
        let long = "x".repeat(300);
        let person = SubmittedReport {
            source: ReportSource::Person,
            kind: ReportKind::Bug,
            content: ReportContent { tool: None, arguments: None, ..REPORT.content },
            key_name: None,
            key_prefix: None,
            org_name: None,
            user_id: None,
            person_name: &long,
            page: Some("/time"),
            browser: Some("Mozilla/5.0"),
            ..REPORT
        };
        let person = submit_request(&person, Some("iVBORw0K".into()));
        assert_eq!((person.kind, person.source), ("KIND_BUG", "SOURCE_PERSON"));
        assert_eq!((person.page.as_deref(), person.browser.as_deref()), (Some("/time"), Some("Mozilla/5.0")));
        assert_eq!(person.screenshot.as_deref(), Some("iVBORw0K"));
        assert_eq!(person.context, [ContextEntry { name: "report", value: "#42".into() }]);
        assert_eq!(person.reporter, Reporter { r#ref: String::new(), name: "x".repeat(200) });
        // The same report gives the same request: a retry is the same to postgate (R2).
        assert_eq!(sent, submit_request(&REPORT, None));
    }

    #[test]
    fn a_repeat_as_plain_text_inside_20000_characters() {
        let zone = TimeZone::get("Europe/Berlin").unwrap();
        // 09.12.2026 15:00 UTC
        let repeat = |count, send| repeat_text(count, 1_796_828_400_000, send, &zone);
        assert_eq!(
            repeat(3, ReportContent { text: "wieder", result: Some("[]"), ..Default::default() }),
            "Erneut gemeldet (3×) · 09.12.2026 16:00\n\nwieder\n\nAntwort:\n[]"
        );
        let send = ReportContent { text: "t", tool: Some("get_day"), arguments: Some("{}"), result: None };
        assert_eq!(repeat(2, send), "Erneut gemeldet (2×) · 09.12.2026 16:00\n\nt\n\nAufruf: get_day\n{}");
        let (x, b, c) = ("x".repeat(4000), "b".repeat(16_000), "c".repeat(16_000));
        let send = ReportContent { text: &x, tool: Some("a"), arguments: Some(&b), result: Some(&c) };
        let long = repeat(9, send);
        assert!(utf16_len(&long) <= 20_000);
        for part in [x.as_str(), "Antwort:\nccc", " … (gekürzt)"] {
            assert!(long.contains(part));
        }
        assert_eq!(clip("abc", 5), "abc");
    }

    #[test]
    fn answers_status_map_update_kinds_int64_time_issue_number_links() {
        let status = |v: Value| local_status(&v).map(LocalStatus::as_str);
        assert_eq!(status(json!("STATUS_NEW")), Some("open"));
        assert_eq!(status(json!("STATUS_OPEN")), Some("open"));
        assert_eq!(status(json!("STATUS_DONE")), Some("done"));
        assert_eq!(status(json!("STATUS_DECLINED")), Some("discarded"));
        assert_eq!(status(json!(4)), Some("discarded"));
        assert_eq!(status(json!("STATUS_UNSPECIFIED")), None);
        assert_eq!(status(Value::Null), None);
        for (sent, kind) in [
            (json!("UPDATE_KIND_REPLY"), Some(UpdateKind::Reply)),
            (json!("UPDATE_KIND_STATUS"), Some(UpdateKind::Status)),
            (json!("UPDATE_KIND_FORWARDED"), Some(UpdateKind::Forwarded)),
            (json!("UPDATE_KIND_DELETED"), Some(UpdateKind::Deleted)),
            (json!(3), Some(UpdateKind::Forwarded)),
            (json!("x"), None),
        ] {
            assert_eq!(update_kind(&sent), kind);
        }
        assert_eq!(int64(&json!("17")), 17);
        assert_eq!(int64(&json!(17)), 17);
        assert_eq!(int64(&json!("x")), 0);
        assert_eq!(int64(&Value::Null), 0);
        // 2026-12-11T10:00:00Z
        assert_eq!(timestamp_ms(&json!("2026-12-11T10:00:00Z")), Some(1_796_983_200_000));
        assert_eq!(timestamp_ms(&json!("nope")), None);
        assert_eq!(issue_number("https://gitea.example/demo/acta-tempus/issues/77"), Some(77));
        assert_eq!(issue_number("https://gitea.example/demo/acta-tempus/issues/77#c"), Some(77));
        assert_eq!(issue_number("https://gitea.example/demo/acta-tempus/pulls/7"), None);
        assert_eq!(safe_link("https://gitea.example/x").as_deref(), Some("https://gitea.example/x"));
        assert_eq!(safe_link("javascript:alert(1)"), None);
        assert_eq!(safe_link("nope"), None);
    }

    #[test]
    fn connect_frames_written_and_read_back_however_the_chunks_fall() {
        let sent = [
            Frame { flags: 0, json: r#"{"update":{"seq":"1"}}"#.into() },
            Frame { flags: 0, json: "{}".into() },
            Frame { flags: END_STREAM, json: r#"{"error":{"code":"unavailable"}}"#.into() },
        ];
        let all: Vec<u8> = sent.iter().flat_map(|f| frame(&f.json, f.flags)).collect();
        assert_eq!(all[..5], [0, 0, 0, 0, 22]);
        for size in [1, 3, 7, all.len()] {
            let mut reader = FrameReader::default();
            let read: Vec<Frame> = all.chunks(size).flat_map(|chunk| reader.push(chunk)).collect();
            assert_eq!(read, sent);
            assert_eq!(reader.pending(), 0);
        }
        let umlauts = r#"{"text":"Grüße"}"#;
        assert_eq!(
            FrameReader::default().push(&frame(umlauts, 0)),
            [Frame { flags: 0, json: umlauts.into() }]
        );
    }
}
