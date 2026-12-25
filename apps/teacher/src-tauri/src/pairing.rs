//! Binding computers to a room with a code (8.4).

use crate::app::App;
use crate::error::{AppError, Result};
use linor_core::consts::PORT_DISCOVERY;
use linor_core::pair::{new_code, show_code, Responder, PAIR_MAX_BYTES};
use linor_core::time::now_ms;
use serde::Serialize;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use uuid::Uuid;

/// A code works this long.
const CODE_MS: u64 = 10 * 60 * 1000;

pub struct Pairing {
    /// Where the questions come to; tests use another port.
    pub addr: SocketAddr,
    /// The code has taken all its answers; the window is told once.
    pub full: Arc<AtomicBool>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl Default for Pairing {
    fn default() -> Self {
        Self {
            addr: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, PORT_DISCOVERY).into(),
            full: Arc::default(),
            task: Mutex::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairCode {
    /// `XXXX-XXXX`
    pub code: String,
    pub until_ms: i64,
}

/// Makes a new code; the earlier one stops working.
pub async fn start(app: &App, room_id: Uuid) -> Result<PairCode> {
    app.admin.touch()?;
    let room = app.db.room(room_id)?.doc;
    // Held to the end: two calls at once must not leave a task without an owner.
    let mut running = app.pairing.task.lock().await;
    end(running.take()).await;
    let code = new_code()?;
    let responder = Responder::new(&code, &room)?;
    let responder = responder.ok_or_else(|| AppError::new("pair_names_too_long"))?;
    let socket = UdpSocket::bind(app.pairing.addr).await.map_err(|e| {
        tracing::warn!("pairing: {e}");
        AppError::new("pair_port_busy")
    })?;
    let full = app.pairing.full.clone();
    full.store(false, Ordering::Relaxed);
    *running = Some(tokio::spawn(async move {
        let limit = Duration::from_millis(CODE_MS);
        let _ = tokio::time::timeout(limit, serve(&socket, responder, &full)).await;
    }));
    Ok(PairCode {
        code: show_code(&code),
        until_ms: now_ms() + CODE_MS as i64,
    })
}

/// The window was closed.
pub async fn stop(app: &App) {
    end(app.pairing.task.lock().await.take()).await;
}

/// Waits too: the port is free only when the task is gone.
async fn end(task: Option<JoinHandle<()>>) {
    if let Some(task) = task {
        task.abort();
        let _ = task.await;
    }
}

async fn serve(socket: &UdpSocket, mut responder: Responder, full: &AtomicBool) {
    let mut buf = [0u8; PAIR_MAX_BYTES + 1];
    let mut told = false;
    loop {
        match socket.recv_from(&mut buf).await {
            Ok((n, from)) => {
                let answer = responder.answer(&buf[..n], from.ip(), Instant::now());
                if responder.is_full() && !told {
                    tracing::warn!("pairing: the code has no answers left");
                    told = true;
                    full.store(true, Ordering::Relaxed);
                }
                if let Some(answer) = answer {
                    if let Err(e) = socket.send_to(&answer, from).await {
                        tracing::info!("pairing: {e}");
                    }
                }
            }
            // Windows reports here that an earlier answer did not arrive.
            Err(e) => {
                tracing::debug!("pairing: {e}");
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use crate::{org, rooms};
    use linor_core::crypto::KeyPair;
    use linor_core::doc::SignedDoc;
    use linor_core::pair::{parse_code, Asker};

    #[tokio::test]
    async fn one_code_at_a_time() {
        let dir = TempDir::new();
        let mut app = App::open(dir.path()).unwrap();
        // A free port of this computer.
        let addr = {
            let probe = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            probe.local_addr().unwrap()
        };
        app.pairing.addr = addr;
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        let room = rooms::create(&app, "R").unwrap();
        let pk = KeyPair::generate().unwrap().public();
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let ask = |code: String| {
            let asker = Asker::new(&parse_code(&code).unwrap(), &pk).unwrap();
            let client = &client;
            async move {
                client.send_to(&asker.request, addr).await.unwrap();
                let mut buf = [0u8; PAIR_MAX_BYTES];
                let got = tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut buf));
                let (n, _) = got.await.ok()?.ok()?;
                asker.open(&buf[..n])
            }
        };

        let first = start(&app, room).await.unwrap();
        assert!(first.until_ms > now_ms() + 590_000);
        let doc: SignedDoc =
            serde_json::from_slice(&ask(first.code.clone()).await.unwrap()).unwrap();
        assert_eq!(doc, app.db.room(room).unwrap().doc);

        // A new code takes the port from the earlier one.
        start(&app, room).await.unwrap();
        stop(&app).await;
        let busy = UdpSocket::bind(addr).await.unwrap();
        assert_eq!(start(&app, room).await.unwrap_err().code, "pair_port_busy");
        drop(busy);
        let second = start(&app, room).await.unwrap();
        assert_eq!(ask(first.code).await, None);
        tokio::time::sleep(Duration::from_millis(1_100)).await;
        assert!(ask(second.code).await.is_some());

        app.admin.lock();
        assert_eq!(start(&app, room).await.unwrap_err().code, "admin_locked");
    }
}
