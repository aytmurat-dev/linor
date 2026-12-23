//! Connections to the computers of the selected room (1.9.4, 1.9.7).

use crate::app::App;
use crate::engine::{active_rows, Lesson, Link};
use crate::error::{AppError, Result};
use crate::lesson::{apply_desired, claim, release, Claimed};
use crate::{demo, journal, layer, rooms, screens};
use linor_core::consts::ALPN_SESSION;
use linor_core::crypto::Pk;
use linor_core::proto::{
    AgentEvent, ErrCode, GuardNowData, HelloArgs, HelloData, LessonIdArgs, LessonRenewData,
    StatusData,
};
use linor_core::time::now_ms;
use linor_net::endpoint::lan_addr;
use linor_net::frame::read_json;
use linor_net::iroh::endpoint::RecvStream;
use linor_net::rpc::{RpcClient, RpcError};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::task::JoinSet;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

const MANAGE_EVERY: Duration = Duration::from_millis(500);
/// The lesson is renewed when it is due, checked this often.
const CHECK_EVERY: Duration = Duration::from_secs(5);
/// An open stream brings a status at least every five seconds.
const EVENTS_SILENT: Duration = Duration::from_secs(20);
const CLOCK_LIMIT_MS: u64 = 10 * 60 * 1000;

/// Connects and proves who we are.
pub async fn open(
    app: &App,
    pk: &Pk,
    addr: SocketAddr,
    alpn: &[u8],
) -> Result<(RpcClient, HelloData)> {
    let permit = app
        .db
        .my_permit()?
        .ok_or_else(|| AppError::new("not_configured"))?;
    let addr = lan_addr(pk, addr).map_err(AppError::internal)?;
    let rpc = RpcClient::connect(app.engine.endpoint()?, addr, alpn).await?;
    let args = HelloArgs {
        permit,
        app_ver: env!("CARGO_PKG_VERSION").into(),
        lang: app.db.meta(crate::db::M_LANG)?.unwrap_or_default(),
    };
    match rpc.call("hello", &args).await {
        Ok(hello) => Ok((rpc, hello)),
        Err(e) => {
            rpc.close();
            Err(e.into())
        }
    }
}

pub async fn guard_now(app: &App, pk: &Pk) -> Result<GuardNowData> {
    let rpc = {
        let state = app.engine.state();
        state.links.get(pk).and_then(|l| l.rpc.clone())
    };
    let rpc = rpc.ok_or_else(|| AppError::new("offline"))?;
    Ok(rpc.call("guard.now", &json!({})).await?)
}

/// Selects the room whose computers stay connected.
pub async fn select_room(app: &App, room_id: Option<Uuid>) -> Result<()> {
    let _gate = app.engine.lesson_gate.lock().await;
    if let Some(id) = room_id {
        app.db.room(id)?;
    }
    let mut state = app.engine.state();
    if state.selected == room_id {
        return Ok(());
    }
    if state.lesson.is_some() {
        return Err(AppError::new("lesson_active"));
    }
    state.drop_links();
    state.blocked.clear();
    state.selected = room_id;
    Ok(())
}

/// Deletes a room; only a deleted room stops being the selected one.
pub async fn delete_room(app: &App, room_id: Uuid) -> Result<()> {
    let _gate = app.engine.lesson_gate.lock().await;
    let selected = {
        let state = app.engine.state();
        let selected = state.selected == Some(room_id);
        if selected && state.lesson.is_some() {
            return Err(AppError::new("lesson_active"));
        }
        selected
    };
    rooms::delete(app, room_id)?;
    if selected {
        let mut state = app.engine.state();
        state.drop_links();
        state.selected = None;
    }
    Ok(())
}

/// Connects again with the new permit: now, or when the running lesson ends.
pub async fn reopen(app: &App) {
    let _gate = app.engine.lesson_gate.lock().await;
    let mut state = app.engine.state();
    if state.lesson.is_some() {
        state.reopen = true;
    } else {
        state.drop_links();
    }
}

/// Starts missing connections and stops the ones that are not needed any more.
pub fn manage(app: &Arc<App>) -> Result<()> {
    let Some(room_id) = app.engine.state().selected else {
        return Ok(());
    };
    let wanted: HashSet<Pk> = active_rows(app, room_id)?
        .into_iter()
        .map(|r| r.agent_pk)
        .collect();
    let mut guard = app.engine.state();
    let state = &mut *guard;
    // The room may have changed while the database was read.
    if state.selected != Some(room_id) {
        return Ok(());
    }
    let lesson_id = state.lesson.as_ref().map(|l| l.lesson_id);
    state.links.retain(|pk, link| {
        let keep = wanted.contains(pk);
        if !keep {
            // Taken out of the room during a lesson: it must not stay locked.
            if let Some((id, rpc)) = lesson_id.zip(link.rpc.take()) {
                tokio::spawn(async move {
                    release(&rpc, id).await;
                    rpc.close();
                });
            }
            link.stop();
            app.screens.forget(pk);
        }
        keep
    });
    let now = Instant::now();
    for pk in wanted {
        let Some(seen) = state.seen.get(&pk).filter(|s| s.online()) else {
            // Switched off: nothing to report when it comes back.
            if let Some(link) = state.links.get_mut(&pk) {
                link.unreachable = None;
            }
            continue;
        };
        let addr = seen.addr;
        let link = state.links.entry(pk.clone()).or_default();
        if link.task.is_some() || link.retry_at.is_some_and(|t| now < t) {
            continue;
        }
        let task = LinkTask {
            app: app.clone(),
            pk,
            wake: link.wake.clone(),
        };
        // The task needs the state mutex first, so it cannot finish before this line stores it.
        link.task = Some(tokio::spawn(task.run(addr)).abort_handle());
    }
    Ok(())
}

pub async fn manage_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(MANAGE_EVERY);
    loop {
        every.tick().await;
        if let Err(e) = manage(&app) {
            tracing::error!("connections: {e}");
        }
    }
}

struct LinkTask {
    app: Arc<App>,
    pk: Pk,
    /// Also identifies the link: a stopped task must not touch its successor.
    wake: Arc<Notify>,
}

impl LinkTask {
    /// Runs `f` on our link; `None` when it was replaced or removed.
    fn with<T>(&self, f: impl FnOnce(&mut Link) -> T) -> Option<T> {
        let mut state = self.app.engine.state();
        let link = state.links.get_mut(&self.pk)?;
        Arc::ptr_eq(&link.wake, &self.wake).then(|| f(link))
    }

    async fn run(self, addr: SocketAddr) {
        let started = Instant::now();
        let error = match self.session(addr).await {
            Ok(()) => return,
            Err(e) => e,
        };
        tracing::info!(agent = %self.pk, "connection ended: {error}");
        let retry = self.app.engine.timing.retry;
        self.with(|link| {
            if !["offline", "timeout"].contains(&error.code.as_str()) {
                link.error = Some(error.code);
            } else if link.rpc.is_none() {
                // The first failure counts; a lost connection is judged by the next attempt.
                link.unreachable.get_or_insert((started, error.code));
            }
            link.disconnect();
            link.retry_at = Some(Instant::now() + retry);
            link.task = None;
        });
    }

    /// Returns `Ok` only when the link does not belong to this task any more.
    async fn session(&self, addr: SocketAddr) -> Result<()> {
        let (rpc, hello) = open(&self.app, &self.pk, addr, ALPN_SESSION).await?;
        let me = self.app.teacher.public();
        let clock_bad = hello.time_ms.abs_diff(now_ms()) > CLOCK_LIMIT_MS;
        let stored = self.with(|link| {
            link.rpc = Some(rpc.clone());
            link.error = None;
            link.unreachable = None;
            link.clock_bad = clock_bad;
            link.busy = hello.lesson.clone().filter(|l| l.owner_pk != me);
        });
        if stored.is_none() {
            rpc.close();
            return Ok(());
        }
        // Tasks of their own, because they wait for the gate that this one also takes. They
        // end with the connection.
        let mut pictures = JoinSet::new();
        if hello.caps.iter().any(|c| c == "screen") {
            let (app, pk) = (&self.app, &self.pk);
            pictures.spawn(screens::run(app.clone(), pk.clone(), rpc.clone()));
            pictures.spawn(demo::run(app.clone(), pk.clone(), rpc.clone()));
        }
        // These two run beside the lesson; their frames must not be cut by another branch.
        let mut live = pin!(self.follow(&rpc));
        let mut logs = pin!(self.pull_logs(&rpc));
        let mut check = tokio::time::interval(self.app.engine.timing.renew.min(CHECK_EVERY));
        loop {
            tokio::select! {
                error = &mut live => return Err(error),
                () = &mut logs => {}
                _ = check.tick() => {}
                () = self.wake.notified() => {}
                reason = rpc.connection().closed() => {
                    tracing::debug!("closed: {reason}");
                    return Err(AppError::new("offline"));
                }
            }
            self.keep_lesson(&rpc).await?;
        }
    }

    fn status(&self, status: StatusData) {
        let me = self.app.teacher.public();
        self.with(|link| link.status(status, &me));
        self.wake.notify_one();
    }

    /// Keeps the live state: a stream of events, or questions to an agent without them.
    /// Returns only with the error that ends the connection.
    async fn follow(&self, rpc: &RpcClient) -> AppError {
        let mut every = tokio::time::interval(self.app.engine.timing.status);
        every.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut streams = true;
        loop {
            every.tick().await;
            if streams {
                match rpc.open_stream::<Value>("events.sub", &json!({})).await {
                    Ok((_, _, recv)) => {
                        self.read_events(recv).await;
                        continue;
                    }
                    Err(RpcError::Remote {
                        code: ErrCode::Unsupported,
                        ..
                    }) => streams = false,
                    // All places are taken; asked again at the next tick.
                    Err(RpcError::Remote { code, .. }) => {
                        tracing::info!(agent = %self.pk, code = code.as_str(), "events.sub");
                    }
                    Err(e) => return e.into(),
                }
            }
            match rpc.call("status.get", &json!({})).await {
                Ok(status) => self.status(status),
                Err(e) => return e.into(),
            }
        }
    }

    /// Reads the stream to its end.
    async fn read_events(&self, mut recv: RecvStream) {
        loop {
            let frame = tokio::time::timeout(EVENTS_SILENT, read_json::<_, Value>(&mut recv));
            let value = match frame.await {
                Ok(Ok(value)) => value,
                Ok(Err(e)) => return tracing::debug!(agent = %self.pk, "events: {e}"),
                Err(_) => return tracing::info!(agent = %self.pk, "events are silent"),
            };
            match serde_json::from_value(value) {
                Ok(AgentEvent::Status(status)) => self.status(*status),
                Ok(AgentEvent::Overlay(event)) => {
                    self.with(|link| link.overlay_event(&event));
                }
                Ok(AgentEvent::Blocked(event)) => {
                    let mut state = self.app.engine.state();
                    let link = state.links.get(&self.pk);
                    if link.is_some_and(|l| Arc::ptr_eq(&l.wake, &self.wake)) {
                        state.add_blocked(&self.pk, event);
                    }
                }
                Ok(AgentEvent::AccessRequest(request)) => {
                    let mut state = self.app.engine.state();
                    state.add_request(&self.pk, &request.host);
                }
                // An event of a later version.
                Err(e) => tracing::debug!("unknown event: {e}"),
            }
        }
    }

    async fn pull_logs(&self, rpc: &RpcClient) {
        let mut every = tokio::time::interval(self.app.engine.timing.logs);
        every.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            if let Err(e) = journal::pull(&self.app, &self.pk, rpc).await {
                tracing::info!(agent = %self.pk, "log: {e}");
            }
        }
    }

    /// Claims this computer for the running lesson, or renews the claim.
    async fn keep_lesson(&self, rpc: &RpcClient) -> Result<()> {
        let Some(lesson) = self.app.engine.state().lesson.clone() else {
            return Ok(());
        };
        let id = lesson.lesson_id;
        let claimed = self.with(|link| link.claimed).flatten();
        if let Some((_, at)) = claimed.filter(|(claimed, _)| *claimed == id) {
            layer::keep(&self.app, &self.pk, rpc, id).await?;
            if at.elapsed() < self.app.engine.timing.renew {
                return Ok(());
            }
            match rpc
                .call::<LessonRenewData>("lesson.renew", &LessonIdArgs { lesson_id: id })
                .await
            {
                Ok(_) => {
                    self.with(|link| link.claimed = Some((id, Instant::now())));
                    return Ok(());
                }
                // Restarted, or taken over by an administrator: the claim below tells.
                Err(RpcError::Remote { code, .. }) => {
                    tracing::info!(agent = %self.pk, code = code.as_str(), "lesson lost");
                    self.with(|link| link.claimed = None);
                    self.app.engine.changed.send_replace(());
                }
                Err(e) => return Err(e.into()),
            }
        } else if self.with(|link| link.busy.is_some()) == Some(true) {
            // Another teacher's computer is left alone until its lesson ends.
            return Ok(());
        }
        self.join(rpc, &lesson).await
    }

    async fn join(&self, rpc: &RpcClient, lesson: &Lesson) -> Result<()> {
        let id = lesson.lesson_id;
        match claim(rpc, id).await? {
            Claimed::Busy(foreign) => {
                self.with(|link| link.refused_lesson(foreign));
                return Ok(());
            }
            Claimed::Yes => {}
        }
        let Some(gate) = self.with(|link| link.lock_gate.clone()) else {
            release(rpc, id).await;
            return Ok(());
        };
        // Taken before the computer counts as claimed: commands of the teacher come later.
        let _sending = gate.lock().await;
        let still_running = {
            let mut state = self.app.engine.state();
            let running = state.lesson.as_ref().is_some_and(|l| l.lesson_id == id);
            match state.links.get_mut(&self.pk) {
                Some(link) if running && Arc::ptr_eq(&link.wake, &self.wake) => {
                    link.claimed = Some((id, Instant::now()));
                    link.busy = None;
                    true
                }
                _ => false,
            }
        };
        if !still_running {
            // The lesson ended while the claim was on its way.
            release(rpc, id).await;
            return Ok(());
        }
        self.app.engine.changed.send_replace(());
        apply_desired(&self.app, &self.pk, rpc, id).await
    }
}
