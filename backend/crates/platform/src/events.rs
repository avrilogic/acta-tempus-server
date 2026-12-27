//! "Something about person X changed", between all replicas. Hints, never data:
//! who listens reloads from the tables, so a lost event costs a refresh, not
//! correctness. PostgreSQL carries them (`LISTEN`/`NOTIFY`); on SQLite there is
//! one process, and they stay inside of it.

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::db::{self, Pool};

const CHANNEL: &str = "acta_ev";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UserEvent {
    Timer,
    Attendance,
    /// A new notification.
    Notification,
    /// The active organisation changed.
    Org,
    /// Entries changed outside this tab, e.g. by an agent.
    Entries,
    /// A customer, project or activity of an organisation of the person changed.
    Masterdata,
    /// Sessions of the person ended; each live stream checks its own.
    Session,
    /// An agent asked a computer of the person, or that answered (specs/025).
    Computer,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    user_id: String,
    r#type: UserEvent,
}

#[derive(Clone)]
pub struct Events {
    db: Pool,
    bus: broadcast::Sender<Envelope>,
}

impl Events {
    /// Starts the one listener of this process, where others can send.
    pub fn start(db: Pool) -> Self {
        let (bus, _) = broadcast::channel(1024);
        if !db.is_sqlite() {
            let (db, bus) = (db.clone(), bus.clone());
            tokio::spawn(async move {
                db.listen(CHANNEL, |payload| {
                    if let Ok(event) = serde_json::from_str(payload) {
                        let _ = bus.send(event);
                    }
                })
                .await;
            });
        }
        Self { db, bus }
    }

    /// Call it after the commit. A failure is logged and swallowed: the write
    /// has happened, the other devices see it with their next reload.
    pub async fn publish(&self, user_id: &str, r#type: UserEvent) {
        self.publish_all(&[user_id.to_owned()], r#type).await;
    }

    /// One statement for many people, e.g. the members of an organisation.
    pub async fn publish_all(&self, user_ids: &[String], r#type: UserEvent) {
        let events = user_ids.iter().map(|id| Envelope { user_id: id.clone(), r#type });
        if self.db.is_sqlite() {
            events.for_each(|event| {
                // An error only says that nobody listens.
                let _ = self.bus.send(event);
            });
            return;
        }
        let payloads: Vec<String> = events.filter_map(|event| serde_json::to_string(&event).ok()).collect();
        let sent = db::query("select pg_notify($1, p) from unnest($2::text[]) p")
            .bind(CHANNEL)
            .bind(&payloads)
            .execute(&self.db)
            .await;
        if let Err(e) = sent {
            tracing::warn!(error = %e, "event not sent");
        }
    }

    pub fn subscribe(&self, user_id: &str) -> UserEvents {
        UserEvents { user_id: user_id.to_owned(), bus: self.bus.subscribe() }
    }
}

pub struct UserEvents {
    user_id: String,
    bus: broadcast::Receiver<Envelope>,
}

impl UserEvents {
    /// The person's next event; `None` when the process ends. Whoever was too
    /// slow has missed some and gets `Entries`, which reloads the page's data.
    pub async fn next(&mut self) -> Option<UserEvent> {
        loop {
            match self.bus.recv().await {
                Ok(e) if e.user_id == self.user_id => return Some(e.r#type),
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(_)) => return Some(UserEvent::Entries),
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }
}
