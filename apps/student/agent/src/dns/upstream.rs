//! Queries to the real DNS servers.

use linor_core::consts::{DNS_FALLBACK, DNS_PORT, DNS_SOURCE_PORTS};
use rand::RngExt;
use std::future::Future;
use std::io::{Error, ErrorKind, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::ops::RangeInclusive;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpSocket, UdpSocket};
use tokio::sync::Semaphore;
use tokio::time::timeout;

const UDP_TIMEOUT: Duration = Duration::from_secs(2);
const TCP_TIMEOUT: Duration = Duration::from_secs(3);
/// Queries at the same time; every one holds a source port.
const PARALLEL: usize = 16;

/// Sends a query and returns the answer, or `None` when no server answered.
pub trait Resolver: Send + Sync + 'static {
    fn query(&self, packet: &[u8], tcp: bool) -> impl Future<Output = Option<Vec<u8>>> + Send;
}

pub struct Upstream {
    servers: RwLock<Arc<[SocketAddr]>>,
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
    }

    /// Asks the servers one after another.
    pub async fn ask(&self, packet: &[u8], tcp: bool) -> Option<Vec<u8>> {
        let (limit, slots) = if tcp {
            (TCP_TIMEOUT, &self.tcp)
        } else {
            (UDP_TIMEOUT, &self.udp)
        };
        // With dead servers a long queue would only delay the failure.
        let _slot = timeout(limit, slots.acquire()).await.ok()?.ok()?;
        for server in self.servers().iter() {
            let answer = async {
                if tcp {
                    ask_tcp(*server, packet).await
                } else {
                    ask_udp(*server, packet).await
                }
            };
            match timeout(limit, answer).await {
                Ok(Ok(answer)) => return Some(answer),
                Ok(Err(e)) => tracing::debug!("upstream {server}: {e}"),
                Err(_) => tracing::debug!("upstream {server}: no answer"),
            }
        }
        None
    }
}

/// Tries the source ports from a random one on until `bind` accepts one.
fn bind_source<T>(server: SocketAddr, bind: impl Fn(SocketAddr) -> Result<T>) -> Result<T> {
    let ip: IpAddr = if server.is_ipv4() {
        Ipv4Addr::UNSPECIFIED.into()
    } else {
        Ipv6Addr::UNSPECIFIED.into()
    };
    let (first, last) = DNS_SOURCE_PORTS;
    let ports: RangeInclusive<u16> = first..=last;
    let start = rand::rng().random_range(ports.clone());
    let mut error = Error::from(ErrorKind::AddrInUse);
    for port in (start..=last).chain(first..start) {
        match bind(SocketAddr::new(ip, port)) {
            Ok(socket) => return Ok(socket),
            Err(e) => error = e,
        }
    }
    Err(error)
}

/// The answer belongs to this query: same id and the response bit.
fn answers(query: &[u8], response: &[u8]) -> bool {
    response.len() >= 12 && response[..2] == query[..2] && response[2] & 0x80 != 0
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
