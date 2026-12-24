//! Listeners of the DNS server.

use super::handler::{Handler, Rules};
use super::upstream::{read_frame, write_frame, Resolver};
use std::io::{ErrorKind, Result};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::timeout;

const TCP_IDLE: Duration = Duration::from_secs(10);
/// Queries and connections at the same time on one listener; more are dropped.
const MAX_ACTIVE: usize = 512;

/// The open server; dropping it closes the ports.
pub struct Listeners {
    pub addrs: Vec<SocketAddr>,
    _tasks: JoinSet<()>,
}

impl Listeners {
    /// Opens UDP and TCP on every address, or nothing at all.
    pub async fn open<R: Rules, U: Resolver>(
        addrs: &[SocketAddr],
        handler: Arc<Handler<R, U>>,
    ) -> Result<Self> {
        let mut sockets = Vec::new();
        for addr in addrs {
            match bind(*addr).await {
                Ok(pair) => sockets.push(pair),
                // Windows without IPv6 has no `::1`; nothing can ask us there.
                Err(e) if addr.is_ipv6() && !sockets.is_empty() && no_address(&e) => {
                    tracing::warn!("{addr} is not available: {e}");
                }
                Err(e) => return Err(std::io::Error::new(e.kind(), format!("{addr}: {e}"))),
            }
        }
        let mut open = Vec::new();
        let mut tasks = JoinSet::new();
        for (udp, tcp) in sockets {
            open.push(udp.local_addr()?);
            tasks.spawn(serve_udp(Arc::new(udp), handler.clone()));
            tasks.spawn(serve_tcp(tcp, handler.clone()));
        }
        Ok(Self {
            addrs: open,
            _tasks: tasks,
        })
    }
}

/// `WSAEAFNOSUPPORT`: the driver of IPv6 is turned off.
const NO_FAMILY: i32 = 10047;

fn no_address(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::AddrNotAvailable | ErrorKind::Unsupported
    ) || e.raw_os_error() == Some(NO_FAMILY)
}

/// Both protocols on the same port, also when the port is chosen by the system.
async fn bind(addr: SocketAddr) -> Result<(UdpSocket, TcpListener)> {
    loop {
        let tcp = TcpListener::bind(addr).await?;
        match UdpSocket::bind(tcp.local_addr()?).await {
            // Windows may keep the chosen port from UDP; the next one is different.
            Err(_) if addr.port() == 0 => {}
            udp => return Ok((udp?, tcp)),
        }
    }
}

async fn serve_udp<R: Rules, U: Resolver>(socket: Arc<UdpSocket>, handler: Arc<Handler<R, U>>) {
    let active = Arc::new(Semaphore::new(MAX_ACTIVE));
    let mut tasks = JoinSet::new();
    let mut buf = vec![0; usize::from(u16::MAX)];
    loop {
        while tasks.try_join_next().is_some() {}
        let (len, from) = match socket.recv_from(&mut buf).await {
            Ok(received) => received,
            Err(e) => {
                // Windows reports a client that closed its port here; the socket still works.
                if e.kind() != ErrorKind::ConnectionReset {
                    tracing::warn!("DNS socket: {e}");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                continue;
            }
        };
        let Ok(slot) = active.clone().try_acquire_owned() else {
            continue;
        };
        let (packet, socket, handler) = (buf[..len].to_vec(), socket.clone(), handler.clone());
        tasks.spawn(async move {
            let _slot = slot;
            if let Some(response) = handler.handle(&packet, false).await {
                if let Err(e) = socket.send_to(&response, from).await {
                    tracing::debug!("DNS answer to {from}: {e}");
                }
            }
        });
    }
}

async fn serve_tcp<R: Rules, U: Resolver>(listener: TcpListener, handler: Arc<Handler<R, U>>) {
    let active = Arc::new(Semaphore::new(MAX_ACTIVE));
    let mut tasks = JoinSet::new();
    loop {
        while tasks.try_join_next().is_some() {}
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(e) => {
                tracing::warn!("DNS listener: {e}");
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        let Ok(slot) = active.clone().try_acquire_owned() else {
            continue;
        };
        let handler = handler.clone();
        tasks.spawn(async move {
            let _slot = slot;
            serve_stream(stream, &handler).await;
        });
    }
}

/// Answers queries until the client closes, stops asking or sends something else.
async fn serve_stream<R: Rules, U: Resolver>(mut stream: TcpStream, handler: &Handler<R, U>) {
    while let Ok(Ok(packet)) = timeout(TCP_IDLE, read_frame(&mut stream)).await {
        let Some(response) = handler.handle(&packet, true).await else {
            return;
        };
        let sent = timeout(TCP_IDLE, write_frame(&mut stream, &response)).await;
        if !matches!(sent, Ok(Ok(()))) {
            return;
        }
    }
}
