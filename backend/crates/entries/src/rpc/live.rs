//! Live updates for all open tabs and devices of a person. A stream ends when
//! the server stops or the session does; the client then opens a new one and
//! reloads the page's data.

use std::time::Duration;

use acta_platform::events::{UserEvent, UserEvents};
use acta_platform::rpc::{actor, session};
use acta_platform::session::session_exists;
use acta_platform::{Actor, App, Error, Result, now_ms};
use acta_rules::i18n::Text;
use connectrpc::{ConnectError, RequestContext, Response, ServiceRequest, ServiceResult, ServiceStream};
use futures::stream;
use tokio::sync::watch;
use tokio::time::{Instant, Interval, MissedTickBehavior, interval_at};

use super::timer::state;
use super::{Area, instant};
use crate::{pb, timer};

/// Proxies close a stream that is silent for a minute.
const KEEP_ALIVE: Duration = Duration::from_secs(25);

pub(crate) struct Live {
    app: App,
    me: Actor,
    session_id: String,
    events: UserEvents,
    shutdown: watch::Receiver<bool>,
    beat: Interval,
    opened: bool,
    ended: bool,
}

impl Live {
    /// Listens from now on, so nothing between the first message and the next
    /// is lost.
    pub(crate) fn new(app: &App, me: &Actor, session_id: &str) -> Self {
        let mut beat = interval_at(Instant::now() + KEEP_ALIVE, KEEP_ALIVE);
        beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Self {
            events: app.events.subscribe(&me.id),
            shutdown: app.shutdown.clone(),
            app: app.clone(),
            me: me.clone(),
            session_id: session_id.to_owned(),
            beat,
            opened: false,
            ended: false,
        }
    }

    /// The next message; `None` is the end of the stream, also after an error.
    pub(crate) async fn next(&mut self) -> Option<Result<pb::LiveServiceEventsResponse>> {
        while !self.ended {
            let told = if !self.opened {
                // At once: whoever opens a stream sees that it is open.
                self.opened = true;
                self.tell(UserEvent::Timer).await
            } else {
                tokio::select! {
                    biased;
                    // A sender that is gone is a server that ends, too.
                    () = async { drop(self.shutdown.wait_for(|stop| *stop).await) } => return None,
                    event = self.events.next() => self.tell(event?).await,
                    _ = self.beat.tick() => self.keep_alive().await,
                }
            };
            self.ended = told.is_err();
            if let Some(told) = told.transpose() {
                return Some(told);
            }
        }
        None
    }

    async fn tell(&self, event: UserEvent) -> Result<Option<pb::LiveServiceEventsResponse>> {
        let r#type = match event {
            UserEvent::Timer => {
                let row = timer::get(&self.app, &self.me).await?;
                return Ok(Some(pb::LiveServiceEventsResponse {
                    r#type: pb::LiveEventType::LIVE_EVENT_TYPE_TIMER.into(),
                    timer: row.map(state).into(),
                    server_now: instant(now_ms()),
                    ..Default::default()
                }));
            }
            // Signed out, locked, or a new password: this stream ends with its session.
            UserEvent::Session => return self.assert_session().await.map(|()| None),
            // Between an agent and a program, nothing to show.
            UserEvent::Computer => return Ok(None),
            UserEvent::Attendance => pb::LiveEventType::LIVE_EVENT_TYPE_ATTENDANCE,
            UserEvent::Notification => pb::LiveEventType::LIVE_EVENT_TYPE_NOTIFICATION,
            UserEvent::Org => pb::LiveEventType::LIVE_EVENT_TYPE_ORG,
            UserEvent::Entries => pb::LiveEventType::LIVE_EVENT_TYPE_ENTRIES,
            UserEvent::Masterdata => pb::LiveEventType::LIVE_EVENT_TYPE_MASTERDATA,
        };
        Ok(Some(pb::LiveServiceEventsResponse { r#type: r#type.into(), ..Default::default() }))
    }

    /// Also notices a session that ran out, or whose event got lost.
    async fn keep_alive(&self) -> Result<Option<pb::LiveServiceEventsResponse>> {
        match self.assert_session().await {
            // The database is away for a moment: no reason to end the stream.
            Err(Error::Fault(e)) => tracing::warn!(error = %e, "live: session not checked"),
            checked => checked?,
        }
        Ok(Some(pb::LiveServiceEventsResponse {
            r#type: pb::LiveEventType::LIVE_EVENT_TYPE_KEEP_ALIVE.into(),
            ..Default::default()
        }))
    }

    async fn assert_session(&self) -> Result<()> {
        if session_exists(&self.app.db, &self.session_id).await? {
            return Ok(());
        }
        Err(Error::unauthenticated(Text::same("Unauthorized")))
    }
}

impl pb::LiveService for Area {
    async fn events(
        &self,
        ctx: RequestContext,
        _: ServiceRequest<'_, pb::LiveServiceEventsRequest>,
    ) -> ServiceResult<ServiceStream<pb::LiveServiceEventsResponse>> {
        let live = Live::new(&self.0, actor(&ctx)?, &session(&ctx)?.id);
        let events = stream::unfold(live, async |mut live| {
            let told = live.next().await?;
            Some((told.map_err(ConnectError::from), live))
        });
        // No proxy may hold a message back.
        Ok(Response::stream(events).with_header("x-accel-buffering", "no"))
    }
}
