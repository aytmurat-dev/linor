//! Live state for the teacher (2.6.6) and the log (2.6.7).

use crate::app::App;
use crate::commands::{blocking, data, parse, status_data, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::ops::Via;
use linor_core::consts::{
    LOG_PULL_MAX, LOG_PULL_NET_MAX, MAX_JSON_FRAME, STATUS_DEBOUNCE_MS, STATUS_EVERY_MS,
};
use linor_core::proto::{
    AccessRequest, AgentEvent, BlockedEvent, ErrCode, EventRow, HandEvent, LogPullArgs,
    LogPullData, OverlayEvent, PollAnswer,
};
use linor_net::frame::{write_json, FrameError};
use linor_net::iroh::endpoint::SendStream;
use linor_net::rpc::reply_ok;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::Instant;
use uuid::Uuid;

/// Told to every open `events.sub`.
#[derive(Debug, Clone)]
pub enum Event {
    /// Something that `status` shows is different now.
    Changed,
    Blocked(BlockedEvent),
    Overlay(OverlayEvent),
    Access(AccessRequest),
    PollAnswer(PollAnswer),
    Hand(HandEvent),
}

impl App {
    pub(crate) fn send_event(&self, event: Event) {
        // Without listeners there is nobody to tell.
        let _ = self.events.send(event);
    }

    pub(crate) fn changed(&self) {
        self.send_event(Event::Changed);
    }
}

/// `None`: the owner of the lesson, who needs no place. Other applications may hold all of them.
pub fn slot(app: &App, ctx: &ConnCtx) -> Result<Option<OwnedSemaphorePermit>, CmdError> {
    let owner = app
        .current_lesson(&mut app.inner())
        .map(|l| l.owner_pk.clone());
    if owner.as_ref() == Some(&ctx.peer_pk) {
        return Ok(None);
    }
    let slot = app.streams.clone().try_acquire_owned();
    slot.map(Some)
        .map_err(|_| CmdError::new(ErrCode::Busy, "too many event streams"))
}

async fn send_status(app: &Arc<App>, send: &mut SendStream) -> Result<(), FrameError> {
    match status_data(app).await {
        Ok(status) => write_json(send, &AgentEvent::Status(Box::new(status))).await,
        // Already logged; the next one may succeed.
        Err(_) => Ok(()),
    }
}

/// These events come only once, so a listener that missed them gets the ones that still hold.
async fn send_standing(app: &Arc<App>, send: &mut SendStream) -> Result<(), FrameError> {
    for overlay in app.overlay_now() {
        write_json(send, &AgentEvent::Overlay(overlay)).await?;
    }
    let on = app.inner().hand;
    write_json(send, &AgentEvent::Hand(HandEvent { on })).await?;
    if let Some(answer) = app.poll_answered() {
        write_json(send, &AgentEvent::PollAnswer(answer)).await?;
    }
    Ok(())
}

/// Runs until the other side leaves.
pub async fn stream(
    app: &Arc<App>,
    id: Uuid,
    send: &mut SendStream,
    _slot: Option<OwnedSemaphorePermit>,
) -> Result<(), FrameError> {
    let mut events = app.events.subscribe();
    reply_ok(send, id, &json!({})).await?;
    let debounce = Duration::from_millis(STATUS_DEBOUNCE_MS);
    let every = Duration::from_millis(STATUS_EVERY_MS);
    send_status(app, send).await?;
    send_standing(app, send).await?;
    let mut due = Instant::now() + every;
    loop {
        let stopped = send.stopped();
        tokio::select! {
            _ = stopped => return Ok(()),
            () = tokio::time::sleep_until(due) => {
                due = Instant::now() + every;
                send_status(app, send).await?;
            }
            event = events.recv() => match event {
                Ok(Event::Blocked(blocked)) => {
                    write_json(send, &AgentEvent::Blocked(blocked)).await?;
                }
                Ok(Event::Overlay(overlay)) => {
                    write_json(send, &AgentEvent::Overlay(overlay)).await?;
                }
                Ok(Event::Access(request)) => {
                    write_json(send, &AgentEvent::AccessRequest(request)).await?;
                }
                Ok(Event::PollAnswer(answer)) => {
                    write_json(send, &AgentEvent::PollAnswer(answer)).await?;
                }
                Ok(Event::Hand(hand)) => write_json(send, &AgentEvent::Hand(hand)).await?,
                Ok(Event::Changed) => due = due.min(Instant::now() + debounce),
                // A slow reader lost some events; the state is what matters.
                Err(RecvError::Lagged(_)) => {
                    due = due.min(Instant::now() + debounce);
                    send_standing(app, send).await?;
                }
                Err(RecvError::Closed) => return Ok(()),
            },
        }
    }
}

/// Rows that fit into one frame.
fn fitting(rows: Vec<EventRow>) -> Vec<EventRow> {
    const RESERVE: usize = 4096;
    let mut size = 0;
    rows.into_iter()
        .take_while(|row| {
            size += serde_json::to_vec(row).map_or(0, |v| v.len()) + 1;
            size <= MAX_JSON_FRAME - RESERVE
        })
        .collect()
}

pub async fn log_pull(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let LogPullArgs { after_id, limit } = parse(args)?;
    if !(1..=LOG_PULL_MAX).contains(&limit) {
        return Err(CmdError::new(ErrCode::BadRequest, "limit"));
    }
    let limit = match ctx.via {
        Via::Lan => limit,
        Via::Net => limit.min(LOG_PULL_NET_MAX),
    };
    let told = app.clone();
    let app = app.clone();
    let page = blocking(move || -> anyhow::Result<LogPullData> {
        let events = fitting(app.db.events_after(after_id, limit)?);
        Ok(LogPullData {
            last_id: events.last().map_or(after_id, |row| row.id),
            events,
            epoch: app.db.log_epoch()?,
            newest_id: app.db.last_event_id()?,
            now_ms: app.clock.now_ms(),
        })
    });
    let page = page.await?;
    // Once for a connection: every page would make a new row for the next one.
    if !ctx.log_told.swap(true, Ordering::Relaxed) {
        let by = json!({"by": ctx.holder_name, "permit": ctx.serial});
        told.db.log_event("log_pull", None, Some(&by));
    }
    data(&page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_fits_into_a_frame() {
        let row = |id| EventRow {
            id,
            ts_ms: 0,
            kind: "app".into(),
            host: None,
            detail: Some("\"".repeat(400)),
            student_id: None,
        };
        let page = fitting((0..5000).map(row).collect());
        assert!(page.len() > 1000 && page.len() < 5000);
        let last_id = page.last().unwrap().id;
        let size = serde_json::to_vec(&LogPullData {
            events: page,
            last_id,
            epoch: "0".repeat(16),
            newest_id: last_id,
            now_ms: i64::MAX,
        });
        assert!(size.unwrap().len() < MAX_JSON_FRAME - 1000);
    }
}
