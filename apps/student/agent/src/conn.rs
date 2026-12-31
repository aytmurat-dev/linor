//! Accepting connections (D.6).

use crate::app::{lock, App};
use crate::audio;
use crate::commands::{check_caller, dispatch, hello_data, CmdError};
use crate::demo;
use crate::desktop;
use crate::events;
use crate::files;
use crate::input;
use crate::lists;
use crate::ops::Via;
use crate::relay;
use crate::screen;
use crate::soft;
use crate::update;
use linor_core::consts::{
    ALPN_ADMIN, ALPN_PEER, ALPN_SESSION, CONNECTIONS_FOR_ADMIN, HELLO_BLOCK_MS, HELLO_FAIL_LIMIT,
    HELLO_FAIL_WINDOW_MS, HELLO_TIMEOUT_MS, MAX_CONNECTIONS, MAX_CONNECTIONS_NET,
    MAX_CONNECTIONS_PER_KEY, MAX_WAITING,
};
use linor_core::crypto::Pk;
use linor_core::doc::{RevocationsDoc, Role, SignedDoc};
use linor_core::permit::{ended, outlived, verify_permit, PermitError};
use linor_core::proto::{ErrCode, HelloArgs, Request};
use linor_net::endpoint::{open_window, peer_pk};
use linor_net::frame::FrameError;
use linor_net::iroh::endpoint::{Connection, RecvStream, SendStream};
use linor_net::iroh::TransportAddr;
use linor_net::rpc::{finish_and_flush, next_request, read_request, reply_err_extra, reply_ok};
use std::collections::{hash_map, HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use uuid::Uuid;

/// Identity of a verified caller.
#[derive(Debug, Clone)]
pub struct ConnCtx {
    pub peer_pk: Pk,
    pub holder_name: String,
    pub roles: Vec<Role>,
    pub serial: Uuid,
    pub via: Via,
    pub alpn: &'static [u8],
    /// End of the permit or of the grant.
    pub not_after_ms: i64,
    /// A distributor may show only this demonstration (V01S-06).
    pub demo_id: Option<Uuid>,
    /// The newest `screen.thumb` of this connection.
    pub thumbs: Arc<watch::Sender<Uuid>>,
    /// The log says who has read it, once for a connection.
    pub log_told: Arc<AtomicBool>,
}

#[derive(Default)]
struct Failures {
    times: VecDeque<Instant>,
    blocked_until: Option<Instant>,
}

/// Remembers peers that keep sending invalid permits.
#[derive(Default)]
pub struct FailureLog(HashMap<Pk, Failures>);

impl FailureLog {
    const MAX_PEERS: usize = 1024;

    fn stale(f: &Failures, now: Instant) -> bool {
        let window = Duration::from_millis(HELLO_FAIL_WINDOW_MS);
        f.blocked_until.is_none_or(|t| now >= t)
            && f.times
                .back()
                .is_none_or(|t| now.duration_since(*t) >= window)
    }

    pub fn blocked(&self, pk: &Pk, now: Instant) -> bool {
        self.0
            .get(pk)
            .and_then(|f| f.blocked_until)
            .is_some_and(|t| now < t)
    }

    pub fn record(&mut self, pk: &Pk, now: Instant) {
        if self.0.len() >= Self::MAX_PEERS {
            self.0.retain(|_, f| !Self::stale(f, now));
        }
        // shortcut: a flood of new keys is not remembered. A new key costs nothing, so only the
        // number of waiting connections stops such a flood.
        if self.0.len() >= Self::MAX_PEERS && !self.0.contains_key(pk) {
            return;
        }
        let window = Duration::from_millis(HELLO_FAIL_WINDOW_MS);
        let f = self.0.entry(pk.clone()).or_default();
        while f
            .times
            .front()
            .is_some_and(|t| now.duration_since(*t) >= window)
        {
            f.times.pop_front();
        }
        f.times.push_back(now);
        if f.times.len() >= HELLO_FAIL_LIMIT {
            f.blocked_until = Some(now + Duration::from_millis(HELLO_BLOCK_MS));
            f.times.clear();
        }
    }
}

/// Where a connection comes from. All connections through the relay would have one address.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Origin {
    Lan(IpAddr),
    Relay(Pk),
}

/// Connections of one origin that have not finished `hello`. They do not count towards
/// `MAX_CONNECTIONS`, so silent ones cannot keep a teacher out.
const MAX_WAITING_PER_ORIGIN: usize = 4;

/// Open connections and the failure log.
#[derive(Default)]
pub struct Connections {
    waiting: Mutex<HashMap<Origin, usize>>,
    /// Connections with a verified permit.
    open: Mutex<HashMap<usize, Entry>>,
    failures: Mutex<FailureLog>,
}

struct Entry {
    conn: Connection,
    /// Key of the other computer, also of a distributor.
    pk: Pk,
    since: Instant,
    serial: Uuid,
    not_after_ms: i64,
    via: Via,
}

/// One connection before the end of `hello`.
struct Waiting<'a>(&'a Connections, Origin);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let mut waiting = lock(&self.0.waiting);
        if let hash_map::Entry::Occupied(mut count) = waiting.entry(self.1.clone()) {
            *count.get_mut() -= 1;
            if *count.get() == 0 {
                count.remove();
            }
        }
    }
}

/// Frees the slot when the connection task ends in any way.
struct Slot<'a>(&'a Connections, usize);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        lock(&self.0.open).remove(&self.1);
    }
}

impl Connections {
    fn wait_for_hello(&self, from: Origin) -> Option<Waiting<'_>> {
        let mut waiting = lock(&self.waiting);
        let relay = |o: &Origin| matches!(o, Origin::Relay(_));
        // The relay may be open to everybody: it gets only half of the places.
        let (taken, most) = match relay(&from) {
            true => (
                waiting
                    .iter()
                    .filter(|(o, _)| relay(o))
                    .map(|(_, n)| n)
                    .sum(),
                MAX_WAITING / 2,
            ),
            false => (waiting.values().sum::<usize>(), MAX_WAITING),
        };
        let own = waiting.get(&from).copied().unwrap_or(0);
        if taken >= most || own >= MAX_WAITING_PER_ORIGIN {
            return None;
        }
        waiting.insert(from.clone(), own + 1);
        Some(Waiting(self, from))
    }

    fn register(&self, conn: &Connection, ctx: &ConnCtx) -> Option<Slot<'_>> {
        let mut open = lock(&self.open);
        let id = conn.stable_id();
        let entry = Entry {
            conn: conn.clone(),
            pk: peer_pk(conn),
            since: Instant::now(),
            serial: ctx.serial,
            not_after_ms: ctx.not_after_ms,
            via: ctx.via,
        };
        // The oldest one of the same key is perhaps already dead; it gives its place.
        let own = open.iter().filter(|(_, e)| e.pk == entry.pk);
        if own.clone().count() >= MAX_CONNECTIONS_PER_KEY {
            if let Some(oldest) = own.min_by_key(|(_, e)| e.since).map(|(id, _)| *id) {
                if let Some(old) = open.remove(&oldest) {
                    tracing::info!(peer = %old.pk, "too many connections of one key");
                    close(&old.conn, "replaced");
                }
            }
        }
        let most = match ctx.roles.contains(&Role::Admin) {
            true => MAX_CONNECTIONS,
            false => MAX_CONNECTIONS - CONNECTIONS_FOR_ADMIN,
        };
        let net = open.values().filter(|e| e.via == Via::Net).count();
        if open.len() >= most || (ctx.via == Via::Net && net >= MAX_CONNECTIONS_NET) {
            return None;
        }
        open.insert(id, entry);
        Some(Slot(self, id))
    }

    /// Closes connections whose permit has been revoked or is over.
    pub fn close_ended(&self, revoked: &[Uuid], now_ms: i64) {
        for e in lock(&self.open).values() {
            let reason = if revoked.contains(&e.serial) {
                "revoked"
            } else if ended(e.not_after_ms, now_ms) {
                "expired"
            } else {
                continue;
            };
            tracing::info!(peer = %e.pk, reason, "closing a connection");
            close(&e.conn, reason);
        }
    }
}

pub async fn revoked_loop(app: Arc<App>, conns: Arc<Connections>) {
    let mut changes = app.revocations.subscribe();
    loop {
        // The sender lives in `app`, so `changed` cannot fail.
        tokio::select! {
            _ = changes.changed() => {}
            () = tokio::time::sleep(app.cfg.revoked_check) => {}
        }
        conns.close_ended(&app.revoked().revoked, app.clock.now_ms());
    }
}

fn origin(conn: &Connection) -> Origin {
    let ip = conn.paths().iter().find_map(|p| match p.remote_addr() {
        TransportAddr::Ip(addr) => Some(addr.ip()),
        _ => None,
    });
    ip.map_or_else(|| Origin::Relay(peer_pk(conn)), Origin::Lan)
}

fn close(conn: &Connection, reason: &str) {
    conn.close(1u32.into(), reason.as_bytes());
}

async fn send_error(send: &mut SendStream, id: Uuid, e: CmdError) {
    if let Err(e) = reply_err_extra(send, id, e.code, &e.msg, e.extra).await {
        tracing::debug!("reply: {e}");
    }
}

/// Runs one connection from `hello` to its end.
pub async fn handle(app: Arc<App>, conns: Arc<Connections>, conn: Connection, via: Via) {
    let peer = peer_pk(&conn);
    let alpn = match conn.alpn() {
        a if a == ALPN_SESSION => ALPN_SESSION,
        a if a == ALPN_ADMIN => ALPN_ADMIN,
        a if a == ALPN_PEER => ALPN_PEER,
        _ => return close(&conn, "alpn"),
    };
    let Some(waiting) = conns.wait_for_hello(origin(&conn)) else {
        return close(&conn, "too many connections without hello");
    };

    let first = next_request(&conn);
    let limit = Duration::from_millis(HELLO_TIMEOUT_MS);
    let Ok(Ok((req, mut send, _recv))) = tokio::time::timeout(limit, first).await else {
        return close(&conn, "no hello");
    };
    let id = req.id;
    let caller = match alpn {
        ALPN_PEER => relay::hello(&app, req, peer, via),
        _ => hello(&app, &conns, req, peer, via, alpn),
    };
    let result = caller.and_then(|ctx| {
        let slot = conns.register(&conn, &ctx);
        slot.map(|slot| (ctx, slot))
            .ok_or_else(|| CmdError::new(ErrCode::Busy, "too many connections"))
    });
    let (ctx, _slot) = match result {
        Ok(accepted) => accepted,
        Err(e) => {
            tracing::info!(code = e.code.as_str(), "hello rejected: {}", e.msg);
            send_error(&mut send, id, e).await;
            finish_and_flush(&mut send).await;
            return close(&conn, "rejected");
        }
    };
    drop(waiting);
    open_window(&conn);
    if reply_ok(&mut send, id, &hello_data(&app)).await.is_err() {
        return close(&conn, "reply");
    }
    let _ = send.finish();
    tracing::info!(peer = %ctx.peer_pk, "connected");

    if alpn == ALPN_PEER {
        app.relay.accept(&conn);
    }
    let ctx = Arc::new(ctx);
    // A request that comes slowly must not hold the ones after it.
    while let Ok((send, mut recv)) = conn.accept_bi().await {
        let (app, ctx, conn) = (app.clone(), ctx.clone(), conn.clone());
        tokio::spawn(async move {
            match read_request(&mut recv).await {
                Ok(req) => answer(app, ctx, req, send, recv).await,
                // The other side does not follow the protocol.
                Err(FrameError::TooLarge | FrameError::Json(_)) => close(&conn, "request"),
                Err(e) => tracing::debug!("request: {e}"),
            }
        });
    }
    close(&conn, "end");
    tracing::info!(peer = %ctx.peer_pk, "disconnected");
}

async fn answer(
    app: Arc<App>,
    ctx: Arc<ConnCtx>,
    req: Request,
    mut send: SendStream,
    mut recv: RecvStream,
) {
    let (id, op) = (req.id, req.op.as_str());
    if req.op == "update.put" {
        return receive_update(&app, &ctx, req, send, recv).await;
    }
    if req.op == "events.sub" {
        return subscribe(&app, &ctx, req.id, send).await;
    }
    let stream = match op {
        "screen.thumb" => {
            Some(screen::thumb_stream(&app, &ctx, id, req.args.clone(), &mut send).await)
        }
        "screen.view" => {
            let args = req.args.clone();
            Some(screen::view_stream(&app, &ctx, id, args, &mut send, &mut recv).await)
        }
        "input.events" => Some(input::events(&app, &ctx, id, &mut send, &mut recv).await),
        "files.collect" => Some(files::collect(&app, &ctx, id, req.args.clone(), &mut send).await),
        "wallpaper.get" => Some(desktop::get(&app, &ctx, id, &mut send).await),
        _ => None,
    };
    let result = match stream {
        // The stream has sent its own answer.
        Some(Ok(())) => {
            let _ = send.finish();
            return;
        }
        Some(Err(e)) => Err(e),
        None if op == "lists.put" => {
            let result = lists::put(&app, &ctx, req.args, &mut recv).await;
            let _ = recv.stop(0u32.into());
            result
        }
        None if op == "soft.put" => {
            let result = soft::put(&app, &ctx, req.args, &mut recv).await;
            let _ = recv.stop(0u32.into());
            result
        }
        None if op == "wallpaper.set" => {
            let result = desktop::set(&app, &ctx, req.args, &mut recv).await;
            let _ = recv.stop(0u32.into());
            result
        }
        None if op == "files.push" => {
            let result = files::push(&app, &ctx, req.args, &mut recv).await;
            let _ = recv.stop(0u32.into());
            result
        }
        None if op == "demo.frames" => {
            let result = demo::frames(&app, &ctx, req.args, &mut recv).await;
            let _ = recv.stop(0u32.into());
            result
        }
        None if op == "audio.frames" => {
            let result = audio::frames(&app, &ctx, req.args, &mut recv).await;
            let _ = recv.stop(0u32.into());
            result
        }
        None => dispatch(&app, &ctx, op, req.args).await,
    };
    match result {
        Ok(data) => {
            if let Err(e) = reply_ok(&mut send, req.id, &data).await {
                tracing::debug!("reply: {e}");
            }
        }
        Err(e) => {
            tracing::info!(op = req.op, code = e.code.as_str(), "rejected: {}", e.msg);
            send_error(&mut send, req.id, e).await;
        }
    }
    let _ = send.finish();
}

async fn receive_update(
    app: &Arc<App>,
    ctx: &ConnCtx,
    req: Request,
    mut send: SendStream,
    mut recv: RecvStream,
) {
    let result = update::put(app, ctx, req.args, &mut recv).await;
    // After an early answer the rest of the package is not wanted.
    let _ = recv.stop(0u32.into());
    match result {
        Ok(data) => {
            if let Err(e) = reply_ok(&mut send, req.id, &data).await {
                tracing::debug!("reply: {e}");
            }
            finish_and_flush(&mut send).await;
            app.update.wake.notify_one();
        }
        Err(e) => {
            tracing::info!(code = e.code.as_str(), "update rejected: {}", e.msg);
            send_error(&mut send, req.id, e).await;
            let _ = send.finish();
        }
    }
}

async fn subscribe(app: &Arc<App>, ctx: &ConnCtx, id: Uuid, mut send: SendStream) {
    let slot = check_caller(app, ctx, "events.sub").and_then(|()| events::slot(app, ctx));
    match slot {
        Ok(slot) => {
            if let Err(e) = events::stream(app, id, &mut send, slot).await {
                tracing::debug!("events: {e}");
            }
        }
        Err(e) => send_error(&mut send, id, e).await,
    }
    let _ = send.finish();
}

fn hello(
    app: &App,
    conns: &Connections,
    req: Request,
    peer: Pk,
    via: Via,
    alpn: &'static [u8],
) -> Result<ConnCtx, CmdError> {
    let unauthorized = |msg: &str| CmdError::new(ErrCode::Unauthorized, msg);
    if req.op != "hello" {
        return Err(unauthorized("hello expected"));
    }
    if lock(&conns.failures).blocked(&peer, Instant::now()) {
        return Err(unauthorized("blocked"));
    }
    let room = app.room().ok_or_else(|| unauthorized("no room"))?;
    let args: HelloArgs = serde_json::from_value(req.args)
        .map_err(|e| CmdError::new(ErrCode::BadRequest, e.to_string()))?;
    let permit = verify_permit(
        &args.permit,
        &room.org_pk,
        &peer,
        room.room_id,
        app.clock.now_ms(),
        &app.revoked().revoked,
    )
    .map_err(|e| {
        // Signed by the school: a permit that is over is no attack, and a new one has to work
        // at once.
        if !matches!(e, PermitError::Expired) {
            lock(&conns.failures).record(&peer, Instant::now());
        }
        unauthorized(e.code())
    })?;
    let policy = app.guard.policy().map_or(0, |p| p.base.issued_ms);
    let revoked = app.revoked();
    let revoked = revoked
        .doc
        .as_ref()
        .map(SignedDoc::payload::<RevocationsDoc>);
    let seen_ms = revoked
        .and_then(Result::ok)
        .map_or(policy, |doc| policy.max(doc.issued_ms));
    if outlived(&permit, app.clock.now_ms(), seen_ms) {
        return Err(unauthorized("expired"));
    }
    if via == Via::Net && !permit.net {
        return Err(CmdError::new(
            ErrCode::LanOnly,
            "the permit is for the local network",
        ));
    }
    if alpn == ALPN_ADMIN && !permit.roles.contains(&Role::Admin) {
        return Err(CmdError::new(ErrCode::Forbidden, "admin role required"));
    }
    Ok(ConnCtx {
        peer_pk: peer,
        holder_name: permit.holder_name,
        roles: permit.roles,
        serial: permit.serial,
        via,
        alpn,
        not_after_ms: permit.not_after_ms,
        demo_id: None,
        thumbs: Arc::new(watch::Sender::new(Uuid::nil())),
        log_told: Arc::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use linor_core::crypto::KeyPair;

    #[test]
    fn ten_failures_block_for_five_minutes() {
        let pk = KeyPair::generate().unwrap().public();
        let mut log = FailureLog::default();
        let t0 = Instant::now();
        for _ in 0..HELLO_FAIL_LIMIT {
            assert!(!log.blocked(&pk, t0));
            log.record(&pk, t0);
        }
        assert!(log.blocked(&pk, t0));
        assert!(!log.blocked(&KeyPair::generate().unwrap().public(), t0));
        assert!(log.blocked(&pk, t0 + Duration::from_millis(HELLO_BLOCK_MS - 1)));
        assert!(!log.blocked(&pk, t0 + Duration::from_millis(HELLO_BLOCK_MS)));
    }

    #[test]
    fn waiting_connections_are_limited_per_address() {
        let conns = Connections::default();
        let lan = |n| Origin::Lan(IpAddr::from([10, 0, 0, n]));
        let mut held: Vec<_> = (0..MAX_WAITING_PER_ORIGIN)
            .map(|_| conns.wait_for_hello(lan(1)).unwrap())
            .collect();
        assert!(conns.wait_for_hello(lan(1)).is_none());
        assert!(conns.wait_for_hello(lan(2)).is_some());
        held.pop();
        assert!(conns.wait_for_hello(lan(1)).is_some());
        held.clear();
        assert!(lock(&conns.waiting).is_empty());
    }

    #[test]
    fn strangers_of_the_relay_leave_places_for_the_room() {
        let conns = Connections::default();
        let key = || Origin::Relay(KeyPair::generate().unwrap().public());
        let relay: Vec<_> = (0..MAX_WAITING / 2)
            .map(|_| conns.wait_for_hello(key()).unwrap())
            .collect();
        assert!(conns.wait_for_hello(key()).is_none());
        let lan = |n| Origin::Lan(IpAddr::from([10, 0, 0, n]));
        let own: Vec<_> = (0..100)
            .filter_map(|n| conns.wait_for_hello(lan(n)))
            .collect();
        assert_eq!(own.len() + relay.len(), MAX_WAITING);
    }

    #[test]
    fn slow_failures_do_not_block() {
        let pk = KeyPair::generate().unwrap().public();
        let mut log = FailureLog::default();
        let t0 = Instant::now();
        for i in 0..30 {
            log.record(&pk, t0 + Duration::from_secs(i * 7));
        }
        assert!(!log.blocked(&pk, t0 + Duration::from_secs(210)));
    }
}
