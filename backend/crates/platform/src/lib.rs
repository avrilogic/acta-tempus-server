//! What every area shares: configuration, database, time, events, errors and
//! the signed-in person. See `specs/018-rust-backend/plan.md`.

pub mod access;
pub mod answer;
pub mod client;
pub mod config;
pub mod cookies;
pub mod counters;
pub mod daily_mail;
pub mod db;
pub mod error;
pub mod events;
pub mod holiday_regions;
pub mod host;
pub mod ids;
pub mod language;
pub mod mail;
pub mod notifications;
pub mod outbox;
pub mod platform_settings;
pub mod rpc;
pub mod seal;
pub mod session;
pub mod settings_file;
pub mod storage;
#[cfg(any(test, feature = "testdb"))]
pub mod testdb;
pub mod tickets;
pub mod zone;

use crate::db::Pool;
use std::sync::{Arc, LazyLock};

use tokio::sync::watch;

pub use error::{Error, Kind, Result};
pub use session::Actor;

/// Everything a use case needs from the outside; cheap to clone. Functions that
/// read or write for themselves take `&App`; those that take part in a caller's
/// transaction take `&mut Connection`.
#[derive(Clone)]
pub struct App {
    pub db: Pool,
    pub config: Arc<config::Config>,
    pub zone: zone::Zone,
    pub events: events::Events,
    /// Turns `true` on SIGTERM: readiness answers 503 and live streams end, so
    /// their clients reconnect to another replica.
    pub shutdown: watch::Receiver<bool>,
    /// For calls to other services (postgate, holiday sources).
    pub http: reqwest::Client,
    /// Uploaded files.
    pub storage: storage::Storage,
    /// Sends mail where a server for it is named.
    pub mail: mail::Mailer,
}

impl App {
    pub fn is_shutting_down(&self) -> bool {
        *self.shutdown.borrow()
    }
}

/// The release this program is: of the environment, else the one it was built as.
pub fn version() -> &'static str {
    static VERSION: LazyLock<String> = LazyLock::new(|| {
        let named = std::env::var("APP_VERSION").ok().filter(|v| !v.is_empty());
        let built = option_env!("APP_VERSION").filter(|v| !v.is_empty());
        named.unwrap_or_else(|| built.unwrap_or("dev").to_owned())
    });
    &VERSION
}

/// Now in epoch milliseconds, the unit of the tables.
pub fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}
