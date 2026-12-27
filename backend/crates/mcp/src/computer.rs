//! What an agent asks a computer of the person (specs/025). ActaTempus Desktop
//! keeps a request open (`POST /mcp/computer/wait`) that ends with the question
//! of an agent, and brings the answer with another (`…/answer`). The two may
//! reach different replicas, so question and answer lie in the database for
//! the seconds in between, and nowhere after that.

use std::time::Duration;

use acta_agents::programs::DESKTOP_NAME;
use acta_platform::events::{UserEvent, UserEvents};
use acta_platform::ids::new_id;
use acta_platform::{App, Result, db, now_ms};
use acta_rules::agent::text::{collapse_spaces, cut};
use axum::Json;
use axum::body::to_bytes;
use axum::extract::{Request, State};
use axum::response::{IntoResponse, Response};
use http::StatusCode;
use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::watch::Receiver;
use tokio::time::{Instant, sleep_until, timeout_at};

use crate::handler::{enter, failed};
use crate::principal::Principal;

/// Proxies close a request that is silent for a minute.
const OPEN: Duration = Duration::from_secs(45);
/// A computer that did not ask again for this long is gone.
const GONE_MS: i64 = 75_000;
/// ActaTempus Desktop calls every minute, whether it gives its day out or not.
const CONNECTED_MS: i64 = 5 * 60_000;
/// How long an agent waits.
const PATIENCE: Duration = Duration::from_secs(12);

const MAX_BODY: usize = 256 * 1024;
const MAX_BLOCKS: usize = 200;
const MAX_WINDOWS: usize = 12;
const MAX_TITLE: usize = 300;
const MAX_NAME: usize = 120;

/// A stretch of work at the computer.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub start: Timestamp,
    pub end: Timestamp,
    /// With a window in front, without the pauses.
    pub minutes: u32,
    #[serde(default)]
    pub topic: String,
    /// These four when a rule of the person fits.
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub activity_id: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub windows: Vec<Window>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Window {
    pub program: String,
    #[serde(default)]
    pub title: String,
    pub minutes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trouble {
    /// Nothing was recorded that day.
    Nothing,
    Failed,
    /// The computer did not answer. It cannot say so itself.
    #[serde(skip_deserializing)]
    Silent,
    /// The program there is connected, but the person did not release the day.
    #[serde(skip_deserializing)]
    Closed,
}

pub type Told = Result<Vec<Block>, Trouble>;

/// A computer and what it said.
pub struct Computer {
    pub name: String,
    pub told: Told,
}

#[derive(Deserialize)]
struct Answer {
    id: String,
    #[serde(default)]
    blocks: Vec<Block>,
    error: Option<Trouble>,
}

fn line(text: &str, max: usize) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    cut(&collapse_spaces(&clean), max).trim().to_owned()
}

/// What a computer sends is as foreign as any other text.
fn tidy(mut blocks: Vec<Block>) -> Vec<Block> {
    blocks.retain(|b| b.end > b.start);
    blocks.truncate(MAX_BLOCKS);
    for b in &mut blocks {
        for name in [&mut b.topic, &mut b.project_id, &mut b.project, &mut b.activity_id] {
            *name = line(name, MAX_NAME);
        }
        b.description = line(&b.description, MAX_TITLE);
        b.windows.truncate(MAX_WINDOWS);
        for w in &mut b.windows {
            (w.program, w.title) = (line(&w.program, MAX_NAME), line(&w.title, MAX_TITLE));
        }
    }
    blocks
}

pub async fn wait(State(app): State<App>, request: Request) -> Response {
    let (head, _) = request.into_parts();
    let asked = async {
        match enter(&app, &head, MAX_BODY).await? {
            Ok(caller) => next_question(&app, &caller.principal).await,
            Err(answer) => Ok(answer),
        }
    };
    asked.await.unwrap_or_else(failed)
}

/// The question of an agent as soon as there is one; `204` says to ask again.
async fn next_question(app: &App, p: &Principal) -> Result<Response> {
    // Listens before it looks, so nothing in between is lost.
    let mut events = app.events.subscribe(p.user_id());
    let mut stop = app.shutdown.clone();
    let mut here = Here { app: app.clone(), key_id: p.key.id.clone(), since: now_ms(), left: true };
    db::query(
        "insert into computers (key_id, seen_at) values ($1, $2)
         on conflict (key_id) do update set seen_at = excluded.seen_at",
    )
    .bind(&here.key_id)
    .bind(here.since)
    .execute(&app.db)
    .await?;
    let asked = until_asked(app, p, &mut events, &mut stop).await;
    here.left = false;
    asked
}

/// Dropped while it waits, the computer hung up: switched off, or no longer
/// allowed. No agent has to wait for it then.
struct Here {
    app: App,
    key_id: String,
    since: i64,
    left: bool,
}

impl Drop for Here {
    fn drop(&mut self) {
        if !self.left {
            return;
        }
        let (app, key_id, since) = (self.app.clone(), std::mem::take(&mut self.key_id), self.since);
        tokio::spawn(async move {
            // It may be back already, with another request.
            let gone = db::query("delete from computers where key_id = $1 and seen_at = $2")
                .bind(key_id)
                .bind(since)
                .execute(&app.db);
            if let Err(error) = gone.await {
                tracing::warn!(%error, "a computer that hung up");
            }
        });
    }
}

async fn until_asked(
    app: &App,
    p: &Principal,
    events: &mut UserEvents,
    stop: &mut Receiver<bool>,
) -> Result<Response> {
    let end = Instant::now() + OPEN;
    loop {
        let question: Option<(String, String, String)> = db::query_as(
            "update computer_questions set taken_at = $2
             where taken_at is null and id = (
               select id from computer_questions
               where key_id = $1 and taken_at is null and expires_at > $2 order by id limit 1)
             returning id, day, asked_by",
        )
        .bind(&p.key.id)
        .bind(now_ms())
        .fetch_optional(&app.db)
        .await?;
        if let Some((id, day, by)) = question {
            return Ok(Json(json!({ "id": id, "day": day, "by": by })).into_response());
        }
        tokio::select! {
            biased;
            // Another replica has the next one.
            _ = stop.wait_for(|stop| *stop) => return Ok(StatusCode::NO_CONTENT.into_response()),
            () = sleep_until(end) => return Ok(StatusCode::NO_CONTENT.into_response()),
            event = events.next() => {
                if event.is_none() {
                    return Ok(StatusCode::NO_CONTENT.into_response());
                }
            }
        }
    }
}

pub async fn answer(State(app): State<App>, request: Request) -> Response {
    let (head, body) = request.into_parts();
    let brought = async {
        let caller = match enter(&app, &head, MAX_BODY).await? {
            Ok(caller) => caller,
            Err(answer) => return Ok(answer),
        };
        let Ok(body) = to_bytes(body, MAX_BODY).await else {
            return Ok(StatusCode::PAYLOAD_TOO_LARGE.into_response());
        };
        let Ok(answer) = serde_json::from_slice::<Answer>(&body) else {
            return Ok(StatusCode::BAD_REQUEST.into_response());
        };
        take(&app, &caller.principal, answer).await
    };
    brought.await.unwrap_or_else(failed)
}

async fn take(app: &App, p: &Principal, answer: Answer) -> Result<Response> {
    let told: Told = match answer.error {
        Some(trouble) => Err(trouble),
        None if answer.blocks.is_empty() => Err(Trouble::Nothing),
        None => Ok(tidy(answer.blocks)),
    };
    let taken = db::query(
        "update computer_questions set answer = $3
         where id = $1 and key_id = $2 and answer is null and expires_at > $4",
    )
    .bind(&answer.id)
    .bind(&p.key.id)
    .bind(serde_json::to_string(&told)?)
    .bind(now_ms())
    .execute(&app.db)
    .await?;
    if taken == 0 {
        // Nobody waits for it any more.
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    app.events.publish(p.user_id(), UserEvent::Computer).await;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Asks every computer that is there now for a day, and names those that are connected
/// without giving it out. Only those of the key's own
/// organisation: one agent sees no more than the organisation it was let into.
pub async fn ask(app: &App, p: &Principal, day: Date) -> Result<Vec<Computer>> {
    let now = now_ms();
    let there: Vec<(String, String)> = db::query_as(
        "select c.key_id, k.name from computers c join api_keys k on k.id = c.key_id
         where k.user_id = $1 and k.org_id = $2 and k.revoked_at is null and k.expires_at > $3 and c.seen_at > $4
         order by k.name, k.id",
    )
    .bind(p.user_id())
    .bind(p.org_id())
    .bind(now)
    .bind(now - GONE_MS)
    .fetch_all(&app.db)
    .await?;
    let closed = closed(app, p, now).await?;
    if there.is_empty() {
        return Ok(closed);
    }
    let mut events = app.events.subscribe(p.user_id());
    let until = Instant::now() + PATIENCE;
    let mut open = Vec::with_capacity(there.len());
    for (key_id, name) in there {
        let id = new_id("ask");
        db::query(
            "insert into computer_questions (id, key_id, day, asked_by, expires_at) values ($1, $2, $3, $4, $5)",
        )
        .bind(&id)
        .bind(key_id)
        .bind(day.to_string())
        .bind(&p.key.name)
        .bind(now + i64::try_from(PATIENCE.as_millis())?)
        .execute(&app.db)
        .await?;
        open.push((id, name, None::<Told>));
    }
    app.events.publish(p.user_id(), UserEvent::Computer).await;
    loop {
        for (id, _, told) in open.iter_mut().filter(|(_, _, told)| told.is_none()) {
            let answer: Option<String> = db::query_scalar(
                "delete from computer_questions where id = $1 and answer is not null returning answer",
            )
            .bind(&*id)
            .fetch_optional(&app.db)
            .await?;
            *told = answer.map(|text| serde_json::from_str(&text)).transpose()?;
        }
        let waiting = open.iter().any(|(_, _, told)| told.is_none());
        if !waiting || !matches!(timeout_at(until, events.next()).await, Ok(Some(_))) {
            break;
        }
    }
    let mut computers = Vec::with_capacity(open.len());
    for (id, name, told) in open {
        let told = match told {
            Some(told) => told,
            None => {
                db::query("delete from computer_questions where id = $1").bind(id).execute(&app.db).await?;
                Err(Trouble::Silent)
            }
        };
        computers.push(Computer { name, told });
    }
    computers.extend(closed);
    Ok(computers)
}

/// The computers that are connected and give nothing out. Without them neither the
/// agent nor the person learns that only a switch is missing. Goes by the name that
/// ActaTempus Desktop gets; one that the person renamed stays out.
async fn closed(app: &App, p: &Principal, now: i64) -> Result<Vec<Computer>> {
    let names: Vec<String> = db::query_scalar(
        "select k.name from api_keys k
         where k.user_id = $1 and k.org_id = $2 and k.revoked_at is null and k.expires_at > $3
           and k.program = '' and k.name like $4 and k.last_used_at > $5
           and not exists (select 1 from computers c where c.key_id = k.id and c.seen_at > $6)
         order by k.name, k.id",
    )
    .bind(p.user_id())
    .bind(p.org_id())
    .bind(now)
    .bind(format!("{DESKTOP_NAME}%"))
    .bind(now - CONNECTED_MS)
    .bind(now - GONE_MS)
    .fetch_all(&app.db)
    .await?;
    Ok(names.into_iter().map(|name| Computer { name, told: Err(Trouble::Closed) }).collect())
}

/// Removes what nobody came back for; the scheduler calls it.
pub async fn prune(app: &App) -> Result<()> {
    let now = now_ms();
    db::query("delete from computer_questions where expires_at <= $1").bind(now).execute(&app.db).await?;
    db::query("delete from computers where seen_at <= $1").bind(now - GONE_MS).execute(&app.db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_computer_sends_is_cut_and_cleaned() {
        let body = json!({ "id": "a", "blocks": [
            { "start": "2026-12-27T08:00:00+01:00", "end": "2026-12-27T09:00:00+01:00", "minutes": 50,
              "topic": " screen\n dvr ", "windows": [{ "program": "Code", "title": "x".repeat(500), "minutes": 50 }] },
            { "start": "2026-12-27T09:00:00Z", "end": "2026-12-27T09:00:00Z", "minutes": 0 },
        ]});
        let answer: Answer = serde_json::from_value(body).unwrap();
        let blocks = tidy(answer.blocks);
        assert_eq!(blocks.len(), 1);
        assert_eq!((blocks[0].topic.as_str(), blocks[0].windows[0].title.len()), ("screen dvr", MAX_TITLE));
        // A computer cannot say that it is silent.
        assert!(serde_json::from_value::<Answer>(json!({ "id": "a", "error": "silent" })).is_err());
        assert!(serde_json::from_value::<Answer>(json!({ "id": "a", "error": "closed" })).is_err());
    }
}
