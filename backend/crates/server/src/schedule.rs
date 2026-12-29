//! What runs by the clock. Every replica runs all of it: each job claims its
//! slot in the database or can be done twice without harm.

use std::time::Duration;

use acta_platform::{App, counters, daily_mail, tickets};
use tokio::time::{Instant, MissedTickBehavior, interval_at};
use tokio::{select, spawn};

use crate::backup;

const MINUTE: Duration = Duration::from_secs(60);

pub fn start(app: &App) {
    every_minute(app, Duration::ZERO, |app| async move { acta_leave::holidays::tick(&app).await });
    // The first runs of several replicas spread over a minute.
    every_minute(app, spread(30, 90), |app| async move { acta_worktime::reminders::tick(&app).await });
    every_minute(app, spread(10, 50), |app| async move { daily_mail::tick(&app).await });
    every_minute(
        app,
        spread(20, 50),
        |app| async move { acta_agents::agent_reports_postgate::tick(&app).await },
    );
    every_minute(app, spread(10, 70), |app| async move {
        if let Err(e) = counters::prune(&app.db).await {
            tracing::warn!(error = %e, "expired counters not removed");
        }
        if let Err(e) = acta_accounts::mail_codes::prune(&app).await {
            tracing::warn!(error = %e, "expired codes not removed");
        }
        if let Err(e) = tickets::prune(&app.db).await {
            tracing::warn!(error = %e, "expired tickets not removed");
        }
        if let Err(e) = acta_mcp::prune(&app).await {
            tracing::warn!(error = %e, "old questions to computers not removed");
        }
    });
    if app.db.is_sqlite() {
        every_minute(app, Duration::ZERO, |app| async move { backup::tick(&app).await });
    }
    acta_agents::agent_reports_postgate::start(app.clone());
}

fn spread(from: u64, to: u64) -> Duration {
    Duration::from_secs(rand::random_range(from..to))
}

/// Runs `job` once a minute until the program stops; a run that takes longer
/// delays the next one instead of overlapping it.
fn every_minute<F, R>(app: &App, first: Duration, job: F)
where
    F: Fn(App) -> R + Send + Sync + 'static,
    R: Future<Output = ()> + Send,
{
    let app = app.clone();
    spawn(async move {
        let mut stop = app.shutdown.clone();
        let mut ticks = interval_at(Instant::now() + first, MINUTE);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            select! {
                _ = ticks.tick() => {}
                () = async { let _ = stop.wait_for(|stop| *stop).await; } => return,
            }
            job(app.clone()).await;
        }
    });
}
