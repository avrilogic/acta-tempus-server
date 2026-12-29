//! The program: wiring, access, HTTP, what runs by the clock.

pub mod access;
pub mod backup;
pub mod commands;
mod console;
pub mod http;
pub mod move_to;
mod port;
pub mod schedule;
pub mod webui;
#[cfg(windows)]
mod windows;

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use acta_platform::{App, Error, Result, config::Config, db, events::Events, zone::Zone};
use acta_rules::i18n::Text;
use futures::future::try_join_all;
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::console::say;

/// How long open requests may take after SIGTERM.
const DRAIN: Duration = Duration::from_secs(20);

/// Limits of calls to other servers; ANSWER leaves time to send 100 MB first.
const CONNECT: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_secs(300);

/// The context of the program; tests build their own.
pub fn context(config: Config, shutdown: watch::Receiver<bool>) -> Result<App> {
    let db = db::pool(&config.database_url, config.database_pool_max)?;
    // Without limits a server that accepts and never answers would hold a
    // scheduled run, and its transaction, for good.
    let http = reqwest::Client::builder().connect_timeout(CONNECT).read_timeout(ANSWER).build()?;
    Ok(App {
        zone: Zone::new(&config.time_zone)?,
        events: Events::start(db.clone()),
        db,
        storage: acta_platform::storage::Storage::new(&config.storage, http.clone())?,
        mail: acta_platform::mail::Mailer::new(config.mail.as_ref())?,
        config: Arc::new(config),
        shutdown,
        http,
    })
}

/// Serves until `asked_to_stop` ends; `listening` is told when it can be reached.
pub async fn serve(
    config: Config,
    asked_to_stop: impl Future<Output = ()> + Send + 'static,
    listening: impl FnOnce(),
) -> Result<()> {
    // An installation that lost its DATABASE_URL would start empty: the log says why.
    tracing::info!(
        version = acta_platform::version(),
        database = commands::database_name(&config),
        "starting"
    );
    if config.migrate_on_start {
        backup::migrate(&config).await?;
    }
    let (stop, shutdown) = watch::channel(false);
    let listeners = listen(&config.host, config.port).await?;
    let app = context(config, shutdown.clone())?;
    tracing::info!(host = app.config.host, port = app.config.port, "listening");
    // The start must not depend on the database: readiness reports it instead.
    let seeding = app.clone();
    tokio::spawn(async move {
        if let Err(e) = acta_signup::demo::seed_if_empty(&seeding).await {
            tracing::error!(error = %e, "demo data not written");
        }
    });
    schedule::start(&app);
    let sender = acta_platform::outbox::start(&app);
    listening();

    tokio::spawn(async move {
        asked_to_stop.await;
        let _ = stop.send(true);
    });
    let service = http::router(&app).into_make_service_with_connect_info::<SocketAddr>();
    let servers = listeners.into_iter().map(|listener| {
        let mut stopping = shutdown.clone();
        axum::serve(listener, service.clone())
            .with_graceful_shutdown(async move {
                let _ = stopping.wait_for(|stop| *stop).await;
            })
            .into_future()
    });
    let mut stopping = shutdown.clone();
    tokio::select! {
        done = try_join_all(servers) => { done?; }
        () = async { let _ = stopping.wait_for(|stop| *stop).await; tokio::time::sleep(DRAIN).await } => {
            tracing::warn!("open requests cut off");
        }
    }
    let _ = sender.await;
    app.db.close().await;
    Ok(())
}

/// `localhost` is two addresses, and a browser tries either first. All addresses are
/// two as well on Windows, where a socket of IPv6 takes no IPv4.
async fn listen(host: &str, port: u16) -> Result<Vec<TcpListener>> {
    let taken = |e: std::io::Error| match e.kind() {
        ErrorKind::AddrInUse => Error::invalid(Text::fixed(port_taken(port))),
        _ => Error::from(e),
    };
    let (v4, v6) = match host {
        "localhost" => ("127.0.0.1", "::1"),
        "0.0.0.0" if cfg!(windows) => (host, "::"),
        one => return Ok(vec![TcpListener::bind((one, port)).await.map_err(taken)?]),
    };
    let mut listeners = vec![TcpListener::bind((v4, port)).await.map_err(taken)?];
    match TcpListener::bind((v6, port)).await {
        Ok(listener) => listeners.push(listener),
        Err(e) if e.kind() == ErrorKind::AddrInUse => return Err(taken(e)),
        // A computer without IPv6.
        Err(e) => tracing::debug!(error = %e, "only IPv4"),
    }
    Ok(listeners)
}

fn port_taken(port: u16) -> String {
    say(
        "Den Port PORT benutzt schon ein anderes Programm. Dieses beenden oder in config.env einen \
         anderen eintragen, zum Beispiel PORT=3100.",
        "Another program uses port PORT already. End it, or name another one in config.env, for \
         example PORT=3100.",
    )
    .replacen("PORT", &port.to_string(), 1)
}

/// Ctrl+C, SIGTERM; on Windows also closing the window and signing out.
pub async fn asked_to_stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
            return;
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_close, ctrl_logoff, ctrl_shutdown};
        if let (Ok(mut close), Ok(mut logoff), Ok(mut shutdown)) =
            (ctrl_close(), ctrl_logoff(), ctrl_shutdown())
        {
            tokio::select! {
                _ = close.recv() => {}
                _ = logoff.recv() => {}
                _ = shutdown.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
