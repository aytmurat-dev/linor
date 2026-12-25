//! Connections to the computers of the selected room (1.9.4, 1.9.7, 6.3).

use crate::app::App;
use crate::engine::{active_rows, Attempt, Lesson, Link, Seen, MAINTENANCE};
use crate::error::{AppError, Result};
use crate::internet::relay_of;
use crate::lesson::{
    apply_desired, apply_mute, assign_seat, claim, release, release_owed, taken_over, Claimed,
};
use crate::rotation;
use crate::way::{Action, Event, Path};
use crate::{attendance, audio, demo, exam, journal, known, layer, quiz, rooms, screens, way};
use linor_core::consts::{ALPN_ADMIN, ALPN_SESSION};
use linor_core::crypto::Pk;
use linor_core::doc::SignedDoc;
use linor_core::proto::{
    AgentEvent, ErrCode, GuardNowData, HelloArgs, HelloData, LessonIdArgs, LessonRenewData,
    LessonState, StatusData,
};
use linor_core::time::now_ms;
use linor_net::endpoint::{lan_addr, peer_pk};
use linor_net::frame::read_json;
use linor_net::iroh::endpoint::RecvStream;
use linor_net::iroh::{Endpoint, EndpointAddr};
use linor_net::rpc::{RpcClient, RpcError};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::convert::Infallible;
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
/// The computer has refused the permit.
const PERMIT_RETRY: Duration = Duration::from_secs(60);
/// For one attempt over the internet (6.3.2).
const NET_LIMIT: Duration = Duration::from_secs(10);
pub const CLOCK_LIMIT_MS: u64 = 10 * 60 * 1000;

/// Connects over the local network and proves who we are.
pub async fn open(
    app: &App,
    pk: &Pk,
    addr: SocketAddr,
    alpn: &[u8],
) -> Result<(RpcClient, HelloData)> {
    let addr = lan_addr(pk, addr).map_err(AppError::internal)?;
    if alpn == ALPN_ADMIN {
        let pass = app.admin.pass()?;
        let endpoint = pass.endpoint().await?.clone();
        return greet(app, (endpoint, addr), alpn, pass.permit.clone()).await;
    }
    let endpoint = app.engine.endpoint()?.clone();
    open_at(app, (endpoint, addr), alpn).await
}

/// The same over any network.
async fn open_at(
    app: &App,
    to: (Endpoint, EndpointAddr),
    alpn: &[u8],
) -> Result<(RpcClient, HelloData)> {
    let permit = rotation::permit_for(app, &Pk::from_bytes(to.1.id.as_bytes()))?
        .ok_or_else(|| AppError::new("not_configured"))?;
    greet(app, to, alpn, permit).await
}

async fn greet(
    app: &App,
    (endpoint, addr): (Endpoint, EndpointAddr),
    alpn: &[u8],
    permit: SignedDoc,
) -> Result<(RpcClient, HelloData)> {
    let rpc = RpcClient::connect(&endpoint, addr, alpn).await?;
    let args = HelloArgs {
        permit,
        app_ver: env!("CARGO_PKG_VERSION").into(),
        lang: app.db.meta(crate::db::M_LANG)?.unwrap_or_default(),
    };
    match rpc.call::<HelloData>("hello", &args).await {
        Ok(hello) => {
            let pk = peer_pk(rpc.connection());
            app.db
                .set_agent_ver(&pk, &linor_core::logging::short_text(&hello.agent_ver))?;
            Ok((rpc, hello))
        }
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
    app.revocations.ask_again();
    // Signed with, or shown to them by, the new permit the documents may be accepted.
    app.policy_refused.clear();
    app.roster_refused.clear();
    app.list_refused.clear();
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
    let relay = relay_of(app, room_id)?.filter(|url| app.internet.is_up(url));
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
        let seen = state.seen.get(&pk);
        let answers = seen.is_some_and(Seen::online);
        if let Some(link) = state.links.get_mut(&pk).filter(|l| l.answers != answers) {
            link.answers = answers;
            if answers {
                // Just switched on: the old failures say nothing.
                link.failed = 0;
                (link.lan_at, link.net_at) = (None, None);
            }
        }
        if relay.is_none() && !seen.is_some_and(Seen::online) {
            // Switched off: nothing to report when it comes back.
            if let Some(link) = state.links.get_mut(&pk) {
                link.unreachable = None;
            }
            if !state.links.get(&pk).is_some_and(|l| l.way.on == Path::Net) {
                continue;
            }
        }
        let link = state.links.entry(pk.clone()).or_insert_with(|| {
            let mut link = Link::default();
            link.net_at = Some(now + app.engine.timing.net_wait);
            link
        });
        let due = |at: Option<Instant>| at.is_none_or(|t| now >= t);
        let event = Event::Tick {
            sight: link.sight(seen),
            relay: relay.is_some(),
            lan_due: due(link.lan_at),
            net_due: due(link.net_at),
        };
        let Some(path) = step(app, link, event) else {
            continue;
        };
        let to = match (path, &relay) {
            (Path::Net, Some(relay)) => To::Net(relay.clone()),
            // The last address also when it does not answer now.
            _ => match seen {
                Some(seen) => To::Lan(seen.addr),
                None => To::Nowhere,
            },
        };
        let task = LinkTask {
            app: app.clone(),
            pk,
            wake: Arc::default(),
            path,
        };
        let wake = task.wake.clone();
        // The task needs the state mutex first, so it cannot finish before this line stores it.
        let task = tokio::spawn(task.run(to)).abort_handle();
        link.attempt = Some(Attempt { wake, task });
    }
    Ok(())
}

/// Applies the rules of the way to one link. Returns the network of the attempt to start.
fn step(app: &App, link: &mut Link, event: Event) -> Option<Path> {
    let before = link.way;
    let (way, actions) = way::next(before, event, app.engine.timing.retry);
    link.way = way;
    let mut open = None;
    for action in actions {
        match action {
            Action::Open(path) => open = Some(path),
            Action::Close(path) if before.on == path => {
                if let Some(task) = link.task.take() {
                    task.abort();
                }
                link.disconnect();
                app.engine.changed.send_replace(());
            }
            Action::Close(_) => link.stop_attempt(),
            Action::Wait(path, mut pause) => {
                if event == Event::Failed(path) {
                    link.failed = link.failed.saturating_add(1);
                    pause = way::grown(pause, path, link.failed, Uuid::new_v4().as_bytes()[0]);
                }
                let at = Some(Instant::now() + pause);
                if path == Path::Net {
                    link.net_at = at;
                } else {
                    link.lan_at = at;
                }
            }
        }
    }
    open
}

pub async fn manage_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(MANAGE_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if let Err(e) = manage(&app) {
            tracing::error!("connections: {e}");
        }
    }
}

enum To {
    Lan(SocketAddr),
    /// Over this relay.
    Net(String),
    Nowhere,
}

struct LinkTask {
    app: Arc<App>,
    pk: Pk,
    /// Also identifies the attempt and then the link: a stopped task must not touch its
    /// successor.
    wake: Arc<Notify>,
    path: Path,
}

impl LinkTask {
    /// Runs `f` on our link; `None` when it was replaced or removed.
    fn with<T>(&self, f: impl FnOnce(&mut Link) -> T) -> Option<T> {
        let mut state = self.app.engine.state();
        let link = state.links.get_mut(&self.pk)?;
        Arc::ptr_eq(&link.wake, &self.wake).then(|| f(link))
    }

    /// The same while the connection is being opened.
    fn attempt<T>(&self, f: impl FnOnce(&mut Link) -> T) -> Option<T> {
        let mut state = self.app.engine.state();
        let link = state.links.get_mut(&self.pk)?;
        let own = |a: &Attempt| Arc::ptr_eq(&a.wake, &self.wake);
        link.attempt.as_ref().is_some_and(own).then(|| f(link))
    }

    async fn run(self, to: To) {
        let started = Instant::now();
        let opened = match self.open(to).await {
            Ok((rpc, hello)) => self.take_over(rpc, hello).await,
            Err(e) => Err(e),
        };
        let error = match opened {
            Ok(Some(rpc)) => self.session(&rpc).await,
            // The link does not belong to this task any more.
            Ok(None) => return,
            Err(e) => {
                tracing::info!(agent = %self.pk, path = ?self.path, "no connection: {e}");
                self.attempt(|link| self.failed(link, started, e));
                return;
            }
        };
        tracing::info!(agent = %self.pk, path = ?self.path, "connection ended: {error}");
        self.with(|link| {
            if !error.is_network() {
                link.error = Some(error.code);
            }
            step(&self.app, link, Event::Lost);
            if self.path == Path::Lan {
                link.lan_failed = Some(Instant::now());
            }
            link.disconnect();
            link.task = None;
        });
        // A demonstration may need another distributor.
        self.app.engine.changed.send_replace(());
    }

    fn failed(&self, link: &mut Link, started: Instant, error: AppError) {
        step(&self.app, link, Event::Failed(self.path));
        link.attempt = None;
        if error.code.starts_with("permit_") {
            // Only a new permit helps, and it opens the connections again by itself.
            let at = Some(Instant::now() + PERMIT_RETRY);
            (link.lan_at, link.net_at) = (at, at);
        }
        if self.path == Path::Lan {
            link.lan_failed = Some(Instant::now());
        }
        if link.rpc.is_some() {
            // The other network still works.
        } else if !error.is_network() {
            link.error = Some(error.code);
        } else if self.path == Path::Lan {
            // The first failure counts; a lost connection is judged by the next attempt.
            link.unreachable.get_or_insert((started, error.code));
        }
    }

    async fn open(&self, to: To) -> Result<(RpcClient, HelloData)> {
        match to {
            To::Lan(addr) => open(&self.app, &self.pk, addr, ALPN_SESSION).await,
            To::Net(relay) => {
                let route = self.app.internet.route(&self.pk, &relay)?;
                let opening = open_at(&self.app, route, ALPN_SESSION);
                let opened = tokio::time::timeout(NET_LIMIT, opening).await;
                opened.unwrap_or_else(|_| Err(AppError::new("timeout")))
            }
            To::Nowhere => Err(AppError::new("offline")),
        }
    }

    /// Makes the new connection the one of the link. The computer accepts the running lesson
    /// here before the old connection ends, so the lesson does not stop (6.3.3).
    async fn take_over(&self, rpc: RpcClient, hello: HelloData) -> Result<Option<RpcClient>> {
        let me = self.app.teacher.public();
        let old = self.attempt(|link| (link.claimed, link.lock_gate.clone()));
        let Some((lesson, gate)) = old else {
            rpc.close();
            return Ok(None);
        };
        let mut claimed = None;
        let running = lesson.and_then(|(id, _)| {
            let state = self.app.engine.state();
            let lesson = state.lesson.as_ref().filter(|l| l.lesson_id == id);
            lesson
                .filter(|l| !l.asks)
                .map(|l| (id, l.desired.class.clone()))
        });
        if let Some((id, class)) = running {
            if let Claimed::Yes = claim(&rpc, id, class.as_deref(), None).await? {
                claimed = Some((id, Instant::now()));
            }
        }
        // Commands sent now wait for the state that goes over the new connection.
        let _sending = gate.lock().await;
        let clock_bad = hello.time_ms.abs_diff(now_ms()) > CLOCK_LIMIT_MS;
        let previous = self.attempt(|link| {
            let previous = link.rpc.replace(rpc.clone());
            if let Some(task) = link.task.take() {
                task.abort();
            }
            // Its `Close` is done here: the state of the computer stays on the page.
            link.way = way::next(link.way, Event::Opened(self.path), Duration::ZERO).0;
            link.task = link.attempt.take().map(|a| a.task);
            link.wake = self.wake.clone();
            link.failed = 0;
            // The lesson may have ended meanwhile.
            link.claimed = claimed.filter(|_| link.claimed.is_some());
            link.demo = false;
            link.error = None;
            link.unreachable = None;
            link.clock_bad = clock_bad;
            link.screen = hello.caps.iter().any(|c| c == "screen");
            link.busy = hello.lesson.clone().filter(|l| l.owner_pk != me);
            previous
        });
        let Some(previous) = previous else {
            rpc.close();
            return Ok(None);
        };
        tracing::info!(agent = %self.pk, path = ?self.path, "connected");
        self.app.engine.changed.send_replace(());
        if let Some((id, _)) = self.with(|link| link.claimed).flatten() {
            let sent = apply_desired(&self.app, &self.pk, &rpc, id).await;
            if let Err(e) = sent {
                tracing::info!(agent = %self.pk, "state of the lesson: {e}");
                self.with(|link| link.claimed = None);
            }
        }
        if let Some(previous) = previous {
            previous.close();
        }
        Ok(Some(rpc))
    }

    /// Returns only with the error that ends the connection.
    async fn session(&self, rpc: &RpcClient) -> AppError {
        match self.work(rpc).await {
            Ok(never) => match never {},
            Err(e) => e,
        }
    }

    async fn work(&self, rpc: &RpcClient) -> Result<Infallible> {
        // Tasks of their own, because they wait for the gate that this one also takes. They
        // end with the connection.
        let mut pictures = JoinSet::new();
        pictures.spawn(audio::run(self.app.clone(), self.pk.clone(), rpc.clone()));
        if self.with(|link| link.screen) == Some(true) {
            let (app, pk) = (&self.app, &self.pk);
            pictures.spawn(screens::run(app.clone(), pk.clone(), rpc.clone()));
            pictures.spawn(demo::run(app.clone(), pk.clone(), rpc.clone()));
        }
        // These two run beside the lesson; their frames must not be cut by another branch.
        let mut live = pin!(self.follow(rpc));
        let mut logs = pin!(self.pull_logs(rpc));
        let mut learns = true;
        let mut check = tokio::time::interval(self.app.engine.timing.renew.min(CHECK_EVERY));
        check.set_missed_tick_behavior(MissedTickBehavior::Delay);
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
            self.keep_lesson(rpc).await?;
            if learns {
                learns = self.learn(rpc).await?;
            }
        }
    }

    /// False: this computer has nothing that can be used.
    async fn learn(&self, rpc: &RpcClient) -> Result<bool> {
        let serials = self.with(|link| (link.base_serial.unwrap_or(0), link.roster_serial));
        let room = self.app.engine.state().selected;
        let (Some((policy, roster)), Some(room)) = (serials, room) else {
            return Ok(true);
        };
        match known::learn(&self.app, room, rpc, policy, roster).await {
            Ok(()) => Ok(true),
            Err(e) if e.is_network() => Err(e),
            Err(e) => {
                tracing::warn!(agent = %self.pk, "policy or students: {e}");
                Ok(false)
            }
        }
    }

    fn status(&self, mut status: StatusData) {
        if let Some(student) = &mut status.student {
            // The name comes from the own list: a computer must not give one student the name
            // of another. The list may not know a new student yet.
            match self.app.db.student_name(student.id) {
                Ok(Some(name)) => student.name = name,
                Ok(None) => {}
                Err(e) => tracing::error!("students: {e}"),
            }
        }
        let me = self.app.teacher.public();
        let seen = self
            .app
            .db
            .revocations_seen(&self.pk, status.revocations_serial);
        if let Err(e) = seen {
            tracing::error!("revocations: {e}");
        }
        self.with(|link| link.status(status, &me));
        attendance::seen(&self.app, &self.pk);
        exam::watch(&self.app, &self.pk);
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
                Ok(AgentEvent::Hand(hand)) => {
                    self.with(|link| link.hand(hand.on));
                }
                Ok(AgentEvent::PollAnswer(answer)) => quiz::answer(&self.app, &self.pk, &answer),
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
        let (lost, lesson) = {
            let mut state = self.app.engine.state();
            let lost = state.lesson.as_mut().is_some_and(Lesson::check_lost);
            (lost, state.lesson.clone())
        };
        if lost {
            self.app.demo.end();
            self.app.engine.changed.send_replace(());
        }
        let Some(lesson) = lesson else {
            release_owed(&self.app, &self.pk, rpc).await;
            return Ok(());
        };
        if lesson.asks {
            return Ok(());
        }
        let id = lesson.lesson_id;
        let claimed = self.with(|link| link.claimed).flatten();
        if let Some((_, at)) = claimed.filter(|(claimed, _)| *claimed == id) {
            layer::keep(&self.app, &self.pk, rpc, id).await?;
            assign_seat(&self.app, &self.pk, rpc, id).await?;
            self.keep_mute(rpc, &lesson).await?;
            if at.elapsed() < self.app.engine.timing.renew {
                return Ok(());
            }
            match rpc
                .call::<LessonRenewData>("lesson.renew", &LessonIdArgs { lesson_id: id })
                .await
            {
                Ok(_) => {
                    self.with(|link| link.claimed = Some((id, Instant::now())));
                    if let Some(lesson) = &mut self.app.engine.state().lesson {
                        lesson.alive_ms = now_ms();
                    }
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
        } else if let Some(foreign) = self.with(|link| link.busy.clone()).flatten() {
            // Another teacher's computer is left alone until its lesson ends.
            if self.is_over(id) {
                self.give_up(id, foreign);
            }
            return Ok(());
        }
        self.join(rpc, &lesson).await
    }

    /// The computer says that its sound is not the wanted one: an order was lost.
    async fn keep_mute(&self, rpc: &RpcClient, lesson: &Lesson) -> Result<()> {
        let want = Some(lesson.desired.muted(&self.pk));
        let known = self.with(|link| (link.muted, link.lock_gate.clone()));
        let Some((_, gate)) = known.filter(|(muted, _)| muted.is_some() && *muted != want) else {
            return Ok(());
        };
        let _sending = gate.lock().await;
        // The next status tells how it is.
        self.with(|link| link.muted = want);
        match apply_mute(&self.app, &self.pk, rpc, lesson.lesson_id).await {
            Err(e) if e.is_network() => Err(e),
            Err(e) => {
                tracing::info!(agent = %self.pk, "sound.mute: {e}");
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    /// This computer was in the lesson and no other one is left in it, for example after the
    /// network was away.
    fn is_over(&self, lesson_id: Uuid) -> bool {
        let state = self.app.engine.state();
        let lesson = state.lesson.as_ref();
        lesson.is_some_and(|l| l.lesson_id == lesson_id && l.joined.contains(&self.pk))
            && state.links.values().all(|l| l.claimed.is_none())
    }

    fn give_up(&self, lesson_id: Uuid, foreign: LessonState) {
        if foreign.owner_name != MAINTENANCE {
            // On its own: the end of the lesson may stop this task.
            let app = self.app.clone();
            tokio::spawn(async move { taken_over(&app, lesson_id, foreign.owner_name).await });
        }
    }

    async fn join(&self, rpc: &RpcClient, lesson: &Lesson) -> Result<()> {
        let id = lesson.lesson_id;
        match claim(rpc, id, lesson.desired.class.as_deref(), None).await? {
            Claimed::Busy(foreign) => {
                // One computer alone cannot end the lesson of the others.
                if self.is_over(id) {
                    self.give_up(id, foreign.clone());
                }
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
                    if let Some(lesson) = &mut state.lesson {
                        lesson.joined.insert(self.pk.clone());
                        lesson.alive_ms = now_ms();
                    }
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
