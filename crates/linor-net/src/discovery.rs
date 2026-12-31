//! LAN discovery over UDP (E.2).

use linor_core::consts::{DISCOVERY_REPLIES_PER_SEC, MAX_DATAGRAM};
use linor_core::crypto::{org_hash, random_bytes, KeyPair, Pk};
use linor_core::proto::{AgentState, Discovery, Here, Kept, Probe};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use uuid::Uuid;

/// Sources remembered by the rate limiter before old entries are dropped.
const RATE_SOURCES: usize = 1024;
/// Nonces accepted in replies.
const NONCES: usize = 3;

/// Any datagram fits: Windows reports a truncated one as an error instead of its length.
const RECEIVE_BUFFER: usize = 65_535;
/// Replies waiting for the application. A flood beyond that is dropped.
const REPLY_QUEUE: usize = 1024;

/// Current data of the agent, asked for on every probe.
#[derive(Debug, Clone)]
pub struct HereInfo {
    /// Signs the replies.
    pub key: KeyPair,
    pub lan_port: u16,
    pub state: AgentState,
    pub room_id: Option<Uuid>,
    pub pc_name: String,
    pub ver: String,
    pub kept: Kept,
    /// `None` when the agent is not paired.
    pub org_pk: Option<Pk>,
    pub lesson_of: Option<String>,
    pub asks_install: bool,
}

/// Sliding one-second window per source. The port counts too: a forged datagram that only
/// knows the address of a teacher cannot use up the replies to that teacher.
#[derive(Default)]
struct RateLimit(HashMap<SocketAddr, VecDeque<Instant>>);

impl RateLimit {
    fn allow(&mut self, ip: SocketAddr, now: Instant) -> bool {
        let window = Duration::from_secs(1);
        let fresh = |t: &Instant| now.duration_since(*t) < window;
        if self.0.len() >= RATE_SOURCES && !self.0.contains_key(&ip) {
            self.0.retain(|_, times| times.back().is_some_and(fresh));
            // Many forged sources must not silence the replies to a real teacher.
            let oldest = self.0.iter().min_by_key(|(_, times)| times.back().copied());
            if let Some(ip) = oldest.map(|(ip, _)| *ip) {
                if self.0.len() >= RATE_SOURCES {
                    self.0.remove(&ip);
                }
            }
        }
        let times = self.0.entry(ip).or_default();
        while times.front().is_some_and(|t| !fresh(t)) {
            times.pop_front();
        }
        if times.len() >= DISCOVERY_REPLIES_PER_SEC {
            return false;
        }
        times.push_back(now);
        true
    }
}

/// Agent side. The task stops when the value is dropped.
pub struct DiscoveryResponder {
    local_addr: SocketAddr,
    task: JoinHandle<()>,
}

impl DiscoveryResponder {
    pub async fn spawn<F>(bind_addr: SocketAddr, state_fn: F) -> io::Result<Self>
    where
        F: Fn() -> HereInfo + Send + 'static,
    {
        let socket = UdpSocket::bind(bind_addr).await?;
        let local_addr = socket.local_addr()?;
        let task = tokio::spawn(respond(socket, state_fn));
        Ok(Self { local_addr, task })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }
}

impl Drop for DiscoveryResponder {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn valid_nonce(nonce: &str) -> bool {
    nonce.len() == 16 && nonce.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Address of this computer on the way to `to`. Connecting a UDP socket sends nothing.
fn own_ip(to: SocketAddr) -> io::Result<IpAddr> {
    let any: IpAddr = if to.is_ipv4() {
        Ipv4Addr::UNSPECIFIED.into()
    } else {
        Ipv6Addr::UNSPECIFIED.into()
    };
    let socket = std::net::UdpSocket::bind((any, 0))?;
    socket.connect(to)?;
    Ok(socket.local_addr()?.ip())
}

fn answer(info: HereInfo, probe: &Probe, ip: IpAddr) -> Option<Here> {
    let ours = info
        .org_pk
        .as_ref()
        .is_some_and(|pk| org_hash(pk) == probe.org);
    if info.state != AgentState::Unpaired && !ours {
        return None;
    }
    let mut here = Here {
        v: 1,
        nonce: probe.nonce.clone(),
        agent_pk: info.key.public(),
        lan_port: info.lan_port,
        state: info.state,
        room_id: info.room_id,
        pc_name: info.pc_name,
        ver: info.ver,
        kept: info.kept,
        ip,
        sig: String::new(),
        lesson_of: info.lesson_of,
        asks_install: info.asks_install,
    };
    here.sign(&info.key);
    Some(here)
}

async fn respond<F: Fn() -> HereInfo + Send>(socket: UdpSocket, state_fn: F) {
    let mut rate = RateLimit::default();
    let mut buf = vec![0u8; RECEIVE_BUFFER];
    loop {
        let Some((len, from)) = receive(&socket, &mut buf).await else {
            continue;
        };
        let Ok(Discovery::Probe(probe)) = serde_json::from_slice(&buf[..len]) else {
            continue;
        };
        if probe.v != 1 || !valid_nonce(&probe.nonce) {
            continue;
        }
        if !rate.allow(from, Instant::now()) {
            continue;
        }
        let ip = match own_ip(from) {
            Ok(ip) => ip,
            Err(e) => {
                tracing::debug!("address for {from}: {e}");
                continue;
            }
        };
        let Some(here) = answer(state_fn(), &probe, ip) else {
            continue;
        };
        if let Ok(bytes) = serde_json::to_vec(&Discovery::Here(here)) {
            if bytes.len() <= MAX_DATAGRAM {
                let _ = socket.send_to(&bytes, from).await;
            }
        }
    }
}

/// One datagram, or `None` when it must be skipped. Windows reports an ICMP "port
/// unreachable" of an earlier send as a receive error, so errors never end the loop.
async fn receive(socket: &UdpSocket, buf: &mut [u8]) -> Option<(usize, SocketAddr)> {
    match socket.recv_from(buf).await {
        Ok((len, from)) if len <= MAX_DATAGRAM => Some((len, from)),
        Ok(_) => None,
        // An answer to an earlier send, not a fault of the socket: no pause.
        Err(e) if e.kind() == io::ErrorKind::ConnectionReset => None,
        Err(e) => {
            tracing::debug!("discovery receive: {e}");
            tokio::time::sleep(Duration::from_millis(20)).await;
            None
        }
    }
}

/// Teacher side: sends probes and yields signed replies whose nonce is one of the last three.
pub struct DiscoveryClient {
    socket: Arc<UdpSocket>,
    nonces: Arc<Mutex<VecDeque<String>>>,
    task: JoinHandle<()>,
}

impl DiscoveryClient {
    /// Replies arrive in the returned channel as `(Here, source IP)`.
    pub async fn bind(addr: SocketAddr) -> io::Result<(Self, mpsc::Receiver<(Here, IpAddr)>)> {
        let socket = Arc::new(UdpSocket::bind(addr).await?);
        socket.set_broadcast(true)?;
        let nonces = Arc::new(Mutex::new(VecDeque::new()));
        let (tx, rx) = mpsc::channel(REPLY_QUEUE);
        let task = tokio::spawn(collect(socket.clone(), nonces.clone(), tx));
        let client = Self {
            socket,
            nonces,
            task,
        };
        Ok((client, rx))
    }

    /// Starts a new probe cycle (new nonce) and sends it to every target.
    pub async fn probe(&self, org_hash: &str, targets: &[SocketAddr]) -> io::Result<()> {
        let nonce = hex::encode(random_bytes::<8>().map_err(io::Error::other)?);
        {
            let mut nonces = self.nonces.lock().unwrap_or_else(PoisonError::into_inner);
            nonces.push_back(nonce.clone());
            while nonces.len() > NONCES {
                nonces.pop_front();
            }
        }
        self.send(&nonce, org_hash, targets).await
    }

    /// Sends the current cycle's probe to one more address (slow range sweeps).
    pub async fn probe_more(&self, org_hash: &str, target: SocketAddr) -> io::Result<()> {
        let current = {
            let nonces = self.nonces.lock().unwrap_or_else(PoisonError::into_inner);
            nonces.back().cloned()
        };
        match current {
            Some(nonce) => self.send(&nonce, org_hash, &[target]).await,
            None => self.probe(org_hash, &[target]).await,
        }
    }

    async fn send(&self, nonce: &str, org: &str, targets: &[SocketAddr]) -> io::Result<()> {
        let bytes = serde_json::to_vec(&Discovery::Probe(Probe {
            v: 1,
            nonce: nonce.to_owned(),
            org: org.to_owned(),
        }))?;
        for target in targets {
            // An unreachable network must not stop the other targets.
            if let Err(e) = self.socket.send_to(&bytes, target).await {
                tracing::debug!("probe to {target}: {e}");
            }
        }
        Ok(())
    }
}

impl Drop for DiscoveryClient {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn collect(
    socket: Arc<UdpSocket>,
    nonces: Arc<Mutex<VecDeque<String>>>,
    tx: mpsc::Sender<(Here, IpAddr)>,
) {
    let mut buf = vec![0u8; RECEIVE_BUFFER];
    // Computers that answered a nonce already: repeated datagrams must not fill the queue.
    let mut answered: HashMap<String, HashSet<Pk>> = HashMap::new();
    loop {
        let Some((len, from)) = receive(&socket, &mut buf).await else {
            continue;
        };
        let Ok(Discovery::Here(here)) = serde_json::from_slice(&buf[..len]) else {
            continue;
        };
        let known = {
            let nonces = nonces.lock().unwrap_or_else(PoisonError::into_inner);
            answered.retain(|nonce, _| nonces.contains(nonce));
            nonces.contains(&here.nonce)
        };
        let again = |all: &HashSet<Pk>| all.contains(&here.agent_pk);
        if here.v != 1 || !known || answered.get(&here.nonce).is_some_and(again) {
            continue;
        }
        if here.ip != from.ip() || !here.verify() {
            tracing::debug!("forged reply from {from}");
            continue;
        }
        let all = answered.entry(here.nonce.clone()).or_default();
        all.insert(here.agent_pk.clone());
        if let Err(mpsc::error::TrySendError::Closed(_)) = tx.try_send((here, from.ip())) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_window() {
        let mut r = RateLimit::default();
        let ip: SocketAddr = "10.0.0.1:5".parse().unwrap();
        let t0 = Instant::now();
        for _ in 0..DISCOVERY_REPLIES_PER_SEC {
            assert!(r.allow(ip, t0));
        }
        assert!(!r.allow(ip, t0));
        assert!(r.allow("10.0.0.1:6".parse().unwrap(), t0));
        assert!(r.allow(ip, t0 + Duration::from_millis(1001)));
    }

    #[test]
    fn many_sources_do_not_silence_a_new_one() {
        let mut r = RateLimit::default();
        let t0 = Instant::now();
        for i in 0..2 * RATE_SOURCES as u32 {
            let ip = IpAddr::from((0x0a00_0000 + i).to_be_bytes());
            assert!(r.allow(SocketAddr::new(ip, 5), t0));
        }
        assert!(r.0.len() <= RATE_SOURCES);
    }
}
