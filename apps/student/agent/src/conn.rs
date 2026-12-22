//! Accepting connections (D.6).

use crate::app::{lock, App};
use crate::commands::{dispatch, hello_data, CmdError};
use crate::ops::Via;
use linor_core::consts::{
    ALPN_ADMIN, ALPN_SESSION, HELLO_BLOCK_MS, HELLO_FAIL_LIMIT, HELLO_FAIL_WINDOW_MS,
    HELLO_TIMEOUT_MS, MAX_CONNECTIONS, REVOKED_CHECK_MS,
};
use linor_core::crypto::Pk;
use linor_core::doc::Role;
use linor_core::permit::verify_permit;
use linor_core::proto::{ErrCode, HelloArgs, Request};
use linor_net::endpoint::peer_pk;
use linor_net::iroh::endpoint::{Connection, SendStream};
use linor_net::rpc::{finish_and_flush, next_request, reply_err_extra, reply_ok};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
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

/// Open connections and the failure log.
#[derive(Default)]
pub struct Connections {
    open: Mutex<HashMap<usize, Entry>>,
    failures: Mutex<FailureLog>,
}

struct Entry {
    conn: Connection,
    /// Set after a successful `hello`.
    serial: Option<Uuid>,
}

/// Frees the slot when the connection task ends in any way.
struct Slot<'a>(&'a Connections, usize);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        lock(&self.0.open).remove(&self.1);
    }
}

impl Connections {
    fn register(&self, conn: &Connection) -> Option<Slot<'_>> {
        let mut open = lock(&self.open);
        if open.len() >= MAX_CONNECTIONS {
            return None;
        }
        let id = conn.stable_id();
        let entry = Entry {
            conn: conn.clone(),
            serial: None,
        };
        open.insert(id, entry);
        Some(Slot(self, id))
    }

    fn set_serial(&self, id: usize, serial: Uuid) {
        if let Some(e) = lock(&self.open).get_mut(&id) {
            e.serial = Some(serial);
        }
    }

    /// Closes connections whose permit has been revoked.
    pub fn close_revoked(&self, revoked: &[Uuid]) {
        for e in lock(&self.open).values() {
            if e.serial.is_some_and(|s| revoked.contains(&s)) {
                tracing::info!("closing a connection with a revoked permit");
                close(&e.conn, "revoked");
            }
        }
    }
}

pub async fn revoked_loop(app: Arc<App>, conns: Arc<Connections>) {
    loop {
        tokio::time::sleep(Duration::from_millis(REVOKED_CHECK_MS)).await;
        let revoked = lock(&app.revoked).clone();
        conns.close_revoked(&revoked);
    }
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
        _ => return close(&conn, "alpn"),
    };
    let slot = conns.register(&conn);

    let first = next_request(&conn);
    let limit = Duration::from_millis(HELLO_TIMEOUT_MS);
    let Ok(Ok((req, mut send, _recv))) = tokio::time::timeout(limit, first).await else {
        return close(&conn, "no hello");
    };
    let id = req.id;
    let result = if slot.is_none() {
        Err(CmdError::new(ErrCode::Busy, "too many connections"))
    } else {
        hello(&app, &conns, req, peer, via, alpn)
    };
    let ctx = match result {
        Ok(ctx) => ctx,
        Err(e) => {
            tracing::info!(code = e.code.as_str(), "hello rejected: {}", e.msg);
            send_error(&mut send, id, e).await;
            finish_and_flush(&mut send).await;
            return close(&conn, "rejected");
        }
    };
    conns.set_serial(conn.stable_id(), ctx.serial);
    if reply_ok(&mut send, id, &hello_data(&app)).await.is_err() {
        return close(&conn, "reply");
    }
    let _ = send.finish();
    tracing::info!(peer = %ctx.peer_pk, name = ctx.holder_name, "connected");

    let ctx = Arc::new(ctx);
    // Anything but a clean request ends the connection.
    while let Ok((req, send, _recv)) = next_request(&conn).await {
        tokio::spawn(answer(app.clone(), ctx.clone(), req, send));
    }
    close(&conn, "end");
    tracing::info!(peer = %ctx.peer_pk, "disconnected");
}

async fn answer(app: Arc<App>, ctx: Arc<ConnCtx>, req: Request, mut send: SendStream) {
    match dispatch(&app, &ctx, &req.op, req.args).await {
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
    let room = app.room.as_ref().ok_or_else(|| unauthorized("no room"))?;
    let args: HelloArgs = serde_json::from_value(req.args)
        .map_err(|e| CmdError::new(ErrCode::BadRequest, e.to_string()))?;
    let revoked = lock(&app.revoked).clone();
    let permit = verify_permit(
        &args.permit,
        &room.org_pk,
        &peer,
        room.room_id,
        app.clock.now_ms(),
        &revoked,
    )
    .map_err(|e| {
        lock(&conns.failures).record(&peer, Instant::now());
        unauthorized(e.code())
    })?;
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
