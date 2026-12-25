//! Accepting connections (D.6).

use crate::app::{lock, App};
use crate::audio;
use crate::commands::{check_caller, dispatch, hello_data, CmdError};
use crate::demo;
use crate::events;
use crate::files;
use crate::input;
use crate::lists;
use crate::ops::Via;
use crate::relay;
use crate::screen;
use crate::update;
use linor_core::consts::{
    ALPN_ADMIN, ALPN_PEER, ALPN_SESSION, HELLO_BLOCK_MS, HELLO_FAIL_LIMIT, HELLO_FAIL_WINDOW_MS,
    HELLO_TIMEOUT_MS, MAX_CONNECTIONS,
};
use linor_core::crypto::Pk;
use linor_core::doc::{RevocationsDoc, Role, SignedDoc};
use linor_core::permit::{outlived, verify_permit};
use linor_core::proto::{ErrCode, HelloArgs, Request};
use linor_net::endpoint::peer_pk;
use linor_net::iroh::endpoint::{Connection, RecvStream, SendStream};
use linor_net::iroh::TransportAddr;
use linor_net::rpc::{finish_and_flush, next_request, reply_err_extra, reply_ok};
use std::collections::{hash_map, HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr};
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
    /// A distributor may show only this demonstration (V01S-06).
    pub demo_id: Option<Uuid>,
    /// The newest `screen.thumb` of this connection.
    pub thumbs: Arc<watch::Sender<Uuid>>,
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

/// Connections of one address that have not finished `hello`. They do not count towards
/// `MAX_CONNECTIONS`, so silent ones cannot keep a teacher out.
const MAX_WAITING_PER_IP: usize = 4;

/// Open connections and the failure log.
#[derive(Default)]
pub struct Connections {
    waiting: Mutex<HashMap<IpAddr, usize>>,
    /// Connections with a verified permit.
    open: Mutex<HashMap<usize, Entry>>,
    failures: Mutex<FailureLog>,
}

struct Entry {
    conn: Connection,
    serial: Uuid,
}

/// One connection before the end of `hello`.
struct Waiting<'a>(&'a Connections, IpAddr);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let mut waiting = lock(&self.0.waiting);
        if let hash_map::Entry::Occupied(mut count) = waiting.entry(self.1) {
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
    fn wait_for_hello(&self, ip: IpAddr) -> Option<Waiting<'_>> {
        let mut waiting = lock(&self.waiting);
        let count = waiting.entry(ip).or_default();
        if *count >= MAX_WAITING_PER_IP {
            return None;
        }
        *count += 1;
        Some(Waiting(self, ip))
    }

    fn register(&self, conn: &Connection, serial: Uuid) -> Option<Slot<'_>> {
        let mut open = lock(&self.open);
        if open.len() >= MAX_CONNECTIONS {
            return None;
        }
        let id = conn.stable_id();
        let entry = Entry {
            conn: conn.clone(),
            serial,
        };
        open.insert(id, entry);
        Some(Slot(self, id))
    }

    /// Closes connections whose permit has been revoked.
    pub fn close_revoked(&self, revoked: &[Uuid]) {
        for e in lock(&self.open).values() {
            if revoked.contains(&e.serial) {
                tracing::info!("closing a connection with a revoked permit");
                close(&e.conn, "revoked");
            }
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
        conns.close_revoked(&app.revoked().revoked);
    }
}

/// Address of the peer. Connections whose address is not known share one entry.
fn remote_ip(conn: &Connection) -> IpAddr {
    let ip = conn.paths().iter().find_map(|p| match p.remote_addr() {
        TransportAddr::Ip(addr) => Some(addr.ip()),
        _ => None,
    });
    ip.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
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
    if lock(&conns.failures).blocked(&peer, Instant::now()) {
        close(&conn, "blocked");
        return;
    }
    let alpn = match conn.alpn() {
        a if a == ALPN_SESSION => ALPN_SESSION,
        a if a == ALPN_ADMIN => ALPN_ADMIN,
        a if a == ALPN_PEER => ALPN_PEER,
        _ => return close(&conn, "alpn"),
    };
    let Some(waiting) = conns.wait_for_hello(remote_ip(&conn)) else {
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
        let slot = conns.register(&conn, ctx.serial);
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
    if reply_ok(&mut send, id, &hello_data(&app)).await.is_err() {
        return close(&conn, "reply");
    }
    let _ = send.finish();
    tracing::info!(peer = %ctx.peer_pk, name = ctx.holder_name, "connected");

    if alpn == ALPN_PEER {
        app.relay.accept(&conn);
    }
    let ctx = Arc::new(ctx);
    // Anything but a clean request ends the connection.
    while let Ok((req, send, recv)) = next_request(&conn).await {
        tokio::spawn(answer(app.clone(), ctx.clone(), req, send, recv));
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
    let slot = check_caller(app, ctx, "events.sub").and_then(|()| events::slot(app));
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
        lock(&conns.failures).record(&peer, Instant::now());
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
        demo_id: None,
        thumbs: Arc::new(watch::Sender::new(Uuid::nil())),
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
        let (a, b) = (IpAddr::from([10, 0, 0, 1]), IpAddr::from([10, 0, 0, 2]));
        let mut held: Vec<_> = (0..MAX_WAITING_PER_IP)
            .map(|_| conns.wait_for_hello(a).unwrap())
            .collect();
        assert!(conns.wait_for_hello(a).is_none());
        assert!(conns.wait_for_hello(b).is_some());
        held.pop();
        assert!(conns.wait_for_hello(a).is_some());
        held.clear();
        assert!(lock(&conns.waiting).is_empty());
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
