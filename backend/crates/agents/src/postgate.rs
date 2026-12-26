//! A client of postgate's `ReportService` (specs/016 plan R1): the Connect
//! protocol with JSON by hand, unary calls and the server stream of
//! `WatchUpdates`. The key goes only into the `Authorization` header; no error
//! message contains it.

use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

use acta_platform::App;
use acta_rules::agent::postgate::{END_STREAM, Frame, FrameReader, SubmitReportRequest, frame};
use acta_rules::agent::text::cut;
use http::StatusCode;
use http::header::{ACCEPT, CONTENT_TYPE};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::timeout;

const SERVICE: &str = "postgate.v1.ReportService";
const TIMEOUT: Duration = Duration::from_secs(10);
/// A screenshot of up to 5 MB travels inside the submission.
const SUBMIT_TIMEOUT: Duration = Duration::from_secs(60);
/// postgate sends a heartbeat every 25 seconds; silence beyond this means a dead stream.
const IDLE: Duration = Duration::from_secs(60);

/// A failed call with its Connect code (`unavailable`, `invalid_argument`, …).
#[derive(Clone, Debug)]
pub struct PostgateError {
    pub code: String,
    message: String,
}

impl PostgateError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.to_owned(), message: message.into() }
    }
}

impl fmt::Display for PostgateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PostgateError {}

type Result<T> = std::result::Result<T, PostgateError>;

/// Update of the feed as protojson writes it (report.proto `Update`): an enum
/// or an int64 comes as a string or as a number, `rules::agent::postgate`
/// reads both.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Update {
    pub seq: Value,
    pub kind: Value,
    pub ticket_id: Option<String>,
    pub number: Option<i32>,
    pub external_id: Option<String>,
    pub text: Option<String>,
    pub status: Value,
    pub issue_url: Option<String>,
    pub author: Option<String>,
    pub created_at: Value,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SubmitReportResponse {
    pub ticket_id: Option<String>,
    pub number: Option<i32>,
}

/// postgate knows a retry by the request id and the same content.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppendToReportRequest<'a> {
    pub request_id: String,
    pub ticket_id: &'a str,
    pub text: &'a str,
    pub repeat: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct PullUpdatesResponse {
    pub updates: Vec<Update>,
    pub cursor: Value,
}

/// The Connect code of an HTTP status without a Connect error body (connect
/// protocol spec).
fn code_of_status(status: StatusCode) -> &'static str {
    match status.as_u16() {
        400 => "internal",
        401 => "unauthenticated",
        403 => "permission_denied",
        404 => "unimplemented",
        429 | 502 | 503 | 504 => "unavailable",
        _ => "unknown",
    }
}

/// One method of the service, for its address, its key and the texts of its errors.
struct Call<'a> {
    app: &'a App,
    method: &'static str,
}

impl Call<'_> {
    fn request(&self) -> Result<reqwest::RequestBuilder> {
        let Some(postgate) = &self.app.config.postgate else {
            return Err(PostgateError::new("failed_precondition", "postgate is not configured"));
        };
        let url = format!("{}/{SERVICE}/{}", postgate.url, self.method);
        // `bearer_auth` marks the header as sensitive, so the client's own logs hide it.
        Ok(self.app.http.post(url).bearer_auth(&postgate.key).header("connect-protocol-version", "1"))
    }

    fn error(&self, code: &str, detail: &str) -> PostgateError {
        let detail = if detail.is_empty() { String::new() } else { format!(" – {detail}") };
        let mut message = format!("postgate {}: {code}{detail}", self.method);
        // A proxy in between may answer with what it was sent.
        if let Some(postgate) = &self.app.config.postgate {
            message = message.replace(&postgate.key, "***");
        }
        PostgateError::new(code, cut(&message, 500))
    }

    /// The error of an answer: `{ code, message }`.
    fn refused(&self, error: &Value, fallback: &str) -> PostgateError {
        let code = error["code"].as_str().filter(|c| !c.is_empty()).unwrap_or(fallback);
        self.error(code, cut(error["message"].as_str().unwrap_or(""), 300))
    }

    fn network(&self, e: &reqwest::Error) -> PostgateError {
        // The outer texts say only "error sending request"; the first cause says why.
        let mut cause: &dyn std::error::Error = e;
        while let Some(inner) = cause.source() {
            cause = inner;
        }
        let code = if e.is_timeout() { "deadline_exceeded" } else { "unavailable" };
        self.error(code, &cause.to_string())
    }

    async fn status_error(&self, response: reqwest::Response) -> PostgateError {
        let fallback = code_of_status(response.status());
        let body = response.text().await.unwrap_or_default();
        self.refused(&serde_json::from_str(&body).unwrap_or_default(), fallback)
    }

    async fn unary<T: DeserializeOwned + Default>(
        &self,
        body: &impl Serialize,
        limit: Duration,
    ) -> Result<T> {
        let sent = self.request()?.header(ACCEPT, "application/json").json(body).timeout(limit).send().await;
        let response = sent.map_err(|e| self.network(&e))?;
        if !response.status().is_success() {
            return Err(self.status_error(response).await);
        }
        let text = response.text().await.map_err(|e| self.network(&e))?;
        // Who needs a field finds it missing.
        Ok(serde_json::from_str(&text).unwrap_or_default())
    }
}

pub async fn submit_report(app: &App, request: &SubmitReportRequest) -> Result<SubmitReportResponse> {
    Call { app, method: "SubmitReport" }.unary(request, SUBMIT_TIMEOUT).await
}

pub async fn append_to_report(app: &App, request: &AppendToReportRequest<'_>) -> Result<()> {
    let _: Value = Call { app, method: "AppendToReport" }.unary(request, TIMEOUT).await?;
    Ok(())
}

pub async fn pull_updates(app: &App, after: i64, limit: usize) -> Result<PullUpdatesResponse> {
    let body = json!({ "after": after.to_string(), "limit": limit });
    Call { app, method: "PullUpdates" }.unary(&body, TIMEOUT).await
}

#[derive(Debug)]
pub enum Message {
    Update(Box<Update>),
    Heartbeat,
}

/// The open stream of `WatchUpdates`; dropping it ends the call.
pub struct Updates<'a> {
    call: Call<'a>,
    response: reqwest::Response,
    reader: FrameReader,
    frames: VecDeque<Frame>,
}

/// `WatchUpdates` from `after`.
pub async fn watch_updates(app: &App, after: i64) -> Result<Updates<'_>> {
    let call = Call { app, method: "WatchUpdates" };
    let request = call
        .request()?
        .header(CONTENT_TYPE, "application/connect+json")
        .body(frame(&json!({ "after": after.to_string() }).to_string(), 0));
    // No time limit on the request: it would end the stream as well.
    let response = match timeout(IDLE, request.send()).await {
        Ok(sent) => sent.map_err(|e| call.network(&e))?,
        Err(_) => return Err(silent(&call)),
    };
    if !response.status().is_success() {
        return Err(call.status_error(response).await);
    }
    Ok(Updates { call, response, reader: FrameReader::default(), frames: VecDeque::new() })
}

fn silent(call: &Call<'_>) -> PostgateError {
    call.error("unavailable", &format!("no message for {} s", IDLE.as_secs()))
}

impl Updates<'_> {
    /// The next message; `None` when the server ended the stream. Fails when
    /// the stream does, and when nothing, not even a heartbeat, came for a
    /// minute.
    pub async fn next(&mut self) -> Result<Option<Message>> {
        loop {
            if let Some(f) = self.frames.pop_front() {
                let value: Value = serde_json::from_str(&f.json).unwrap_or_default();
                if f.flags & END_STREAM != 0 {
                    return match &value["error"] {
                        Value::Null => Ok(None),
                        error => Err(self.call.refused(error, "unknown")),
                    };
                }
                return Ok(Some(match Update::deserialize(&value["update"]) {
                    Ok(update) => Message::Update(Box::new(update)),
                    Err(_) => Message::Heartbeat,
                }));
            }
            match timeout(IDLE, self.response.chunk()).await {
                Ok(Ok(Some(chunk))) => self.frames.extend(self.reader.push(&chunk)),
                Ok(Ok(None)) => {
                    return Err(self.call.error("unavailable", "the stream ended without its last frame"));
                }
                Ok(Err(e)) => return Err(self.call.network(&e)),
                Err(_) => return Err(silent(&self.call)),
            }
        }
    }
}
