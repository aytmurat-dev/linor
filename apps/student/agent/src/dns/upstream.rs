//! Queries to the real DNS servers.

use crate::app::lock;
use hickory_proto::op::{Message, ResponseCode};
use linor_core::consts::{DNS_FALLBACK, DNS_PORT, DNS_SOURCE_PORTS, FW_DNS_TRICK_OK};
use rand::RngExt;
use std::future::Future;
use std::io::{Error, ErrorKind, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpSocket, UdpSocket};
use tokio::sync::Semaphore;
use tokio::time::timeout;

const UDP_TIMEOUT: Duration = Duration::from_secs(2);
const TCP_TIMEOUT: Duration = Duration::from_secs(3);
/// Queries at the same time; every one holds a source port.
const PARALLEL: usize = 16;
/// So long the server that has answered is asked before the better ones that were silent.
const KEEP_SERVER: Duration = Duration::from_secs(300);

/// Sends a query and returns the answer, or `None` when no server answered.
pub trait Resolver: Send + Sync + 'static {
    fn query(&self, packet: &[u8], tcp: bool) -> impl Future<Output = Option<Vec<u8>>> + Send;
}

pub struct Upstream {
    servers: RwLock<Arc<[SocketAddr]>>,
    /// The server that has answered instead of the first one, and since when.
    good: Mutex<Option<(SocketAddr, Instant)>>,
    udp: Semaphore,
    tcp: Semaphore,
}

impl Default for Upstream {
    fn default() -> Self {
        let fallback = DNS_FALLBACK.iter().filter_map(|ip| ip.parse().ok());
        Self::new(fallback.map(|ip: IpAddr| SocketAddr::new(ip, DNS_PORT)))
    }
}

impl Upstream {
    pub fn new(servers: impl IntoIterator<Item = SocketAddr>) -> Self {
        Self {
            servers: RwLock::new(servers.into_iter().collect()),
            good: Mutex::default(),
            udp: Semaphore::new(PARALLEL),
            tcp: Semaphore::new(PARALLEL),
        }
    }

    pub fn servers(&self) -> Arc<[SocketAddr]> {
        self.servers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn set_servers(&self, servers: Vec<SocketAddr>) {
        *self.servers.write().unwrap_or_else(PoisonError::into_inner) = servers.into();
        *lock(&self.good) = None;
    }

    /// The servers, the one that works now first.
    fn order(&self) -> Vec<SocketAddr> {
        let mut list = self.servers().to_vec();
        let mut good = lock(&self.good);
        good.take_if(|(_, since)| since.elapsed() >= KEEP_SERVER);
        if let Some(at) = good.and_then(|(server, _)| list.iter().position(|s| *s == server)) {
            list[..=at].rotate_right(1);
        }
        list
    }

    /// Asks the servers one after another. A server that cannot answer (`SERVFAIL`,
    /// `REFUSED`) counts only when no other one can.
    pub async fn ask(&self, packet: &[u8], tcp: bool) -> Option<Vec<u8>> {
        let (limit, slots) = if tcp {
            (TCP_TIMEOUT, &self.tcp)
        } else {
            (UDP_TIMEOUT, &self.udp)
        };
        // With dead servers a long queue would only delay the failure.
        let _slot = timeout(limit, slots.acquire()).await.ok()?.ok()?;
        let mut refusal = None;
        for (i, server) in self.order().iter().enumerate() {
            let answer = async {
                if tcp {
                    ask_tcp(*server, packet).await
                } else {
                    ask_udp(*server, packet).await
                }
            };
            match timeout(limit, answer).await {
                Ok(Ok(answer)) if refused(&answer) => refusal = refusal.or(Some(answer)),
                Ok(Ok(answer)) => {
                    if i > 0 {
                        *lock(&self.good) = Some((*server, Instant::now()));
                    }
                    return Some(answer);
                }
                Ok(Err(e)) => tracing::debug!("upstream {server}: {e}"),
                Err(_) => tracing::debug!("upstream {server}: no answer"),
            }
        }
        refusal
    }
}

fn refused(answer: &[u8]) -> bool {
    let code = ResponseCode::from_low(answer[3] & 0x0F);
    matches!(code, ResponseCode::ServFail | ResponseCode::Refused)
}

/// The rules of the firewall need the fixed source ports; without them any port is right and
/// harder to guess. Tries the fixed ports from a random one on until `bind` accepts one.
/// Windows may have taken all of them for its virtual networks.
fn bind_source<T>(server: SocketAddr, bind: impl Fn(SocketAddr) -> Result<T>) -> Result<T> {
    let ip: IpAddr = if server.is_ipv4() {
        Ipv4Addr::UNSPECIFIED.into()
    } else {
        Ipv6Addr::UNSPECIFIED.into()
    };
    if !FW_DNS_TRICK_OK {
        return bind(SocketAddr::new(ip, 0));
    }
    let (first, last) = DNS_SOURCE_PORTS;
    let ports: RangeInclusive<u16> = first..=last;
    let start = rand::rng().random_range(ports.clone());
    for port in (start..=last).chain(first..start) {
        if let Ok(socket) = bind(SocketAddr::new(ip, port)) {
            return Ok(socket);
        }
    }
    bind(SocketAddr::new(ip, 0))
}

/// The answer belongs to this query: same id, the response bit and the same question. Some
/// servers leave the question out of a failure.
fn answers(query: &[u8], response: &[u8]) -> bool {
    if response.len() < 12 || response[..2] != query[..2] || response[2] & 0x80 == 0 {
        return false;
    }
    match (Message::from_vec(query), Message::from_vec(response)) {
        (Ok(q), Ok(r)) => q.queries == r.queries || (r.queries.is_empty() && r.answers.is_empty()),
        _ => false,
    }
}

async fn ask_udp(server: SocketAddr, packet: &[u8]) -> Result<Vec<u8>> {
    let socket = bind_source(server, |addr| {
        let socket = std::net::UdpSocket::bind(addr)?;
        socket.set_nonblocking(true)?;
        UdpSocket::from_std(socket)
    })?;
    // A connected socket takes packets from this server only.
    socket.connect(server).await?;
    socket.send(packet).await?;
    let mut buf = vec![0; usize::from(u16::MAX)];
    loop {
        let len = socket.recv(&mut buf).await?;
        if answers(packet, &buf[..len]) {
            buf.truncate(len);
            return Ok(buf);
        }
    }
}

async fn ask_tcp(server: SocketAddr, packet: &[u8]) -> Result<Vec<u8>> {
    let socket = bind_source(server, |addr| {
        let socket = if addr.is_ipv4() {
            TcpSocket::new_v4()?
        } else {
            TcpSocket::new_v6()?
        };
        socket.bind(addr)?;
        Ok(socket)
    })?;
    // A reset at the end frees the port at once; otherwise sixteen queries would use up all
    // of them for minutes.
    socket.set_zero_linger()?;
    let mut stream = socket.connect(server).await?;
    write_frame(&mut stream, packet).await?;
    let response = read_frame(&mut stream).await?;
    if answers(packet, &response) {
        Ok(response)
    } else {
        Err(Error::from(ErrorKind::InvalidData))
    }
}

/// DNS over TCP: two bytes of length, then the packet.
pub async fn read_frame(stream: &mut (impl AsyncReadExt + Unpin)) -> Result<Vec<u8>> {
    let mut packet = vec![0; usize::from(stream.read_u16().await?)];
    stream.read_exact(&mut packet).await?;
    Ok(packet)
}

pub async fn write_frame(stream: &mut (impl AsyncWriteExt + Unpin), packet: &[u8]) -> Result<()> {
    let len = u16::try_from(packet.len()).map_err(|_| Error::from(ErrorKind::InvalidData))?;
    let mut frame = Vec::with_capacity(packet.len() + 2);
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(packet);
    stream.write_all(&frame).await
}
