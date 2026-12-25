//! Endpoint configuration (E.1).

use iroh::endpoint::{presets, QuicTransportConfig, VarInt};
use iroh::{Endpoint, EndpointAddr, PublicKey, RelayMap, RelayMode, RelayUrl, SecretKey, Watcher};
use linor_core::consts::{IDLE_TIMEOUT_MS, KEEP_ALIVE_MS};
use linor_core::crypto::Pk;
use linor_core::net::{split_relay_url, valid_relay_url};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;
use thiserror::Error;

/// Unread data that one connection may keep in memory.
const RECEIVE_WINDOW: u32 = 16 * 1024 * 1024;
/// The same before `hello`, when nobody knows who is there.
const FIRST_WINDOW: u32 = 256 * 1024;
/// Bytes on the way to a slow computer. With the usual megabytes the pictures and the voice
/// would come many seconds late instead of being left out.
const SEND_WINDOW: u64 = 256 * 1024;

#[derive(Debug, Error)]
pub enum EndpointError {
    #[error("cannot bind the endpoint: {0}")]
    Bind(String),
    #[error("not a valid public key")]
    Key,
    #[error("not a valid relay address")]
    RelayUrl,
}

fn transport() -> Result<QuicTransportConfig, EndpointError> {
    let idle = Duration::from_millis(IDLE_TIMEOUT_MS);
    let keep_alive = Duration::from_millis(KEEP_ALIVE_MS);
    let idle_limit = idle
        .try_into()
        .map_err(|_| EndpointError::Bind("idle timeout is out of range".into()))?;
    Ok(QuicTransportConfig::builder()
        .max_idle_timeout(Some(idle_limit))
        .keep_alive_interval(keep_alive)
        .default_path_max_idle_timeout(idle)
        .default_path_keep_alive_interval(keep_alive)
        // The protocol has no unidirectional streams (E.3).
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .receive_window(VarInt::from_u32(FIRST_WINDOW))
        .send_window(SEND_WINDOW)
        .build())
}

/// Endpoint without relays or address lookup, bound to `0.0.0.0:<port>`.
pub async fn build_lan_endpoint(seed: &[u8; 32], port: u16) -> Result<Endpoint, EndpointError> {
    bind_endpoint(seed, SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)).await
}

/// Same as [`build_lan_endpoint`] with an explicit local address (tests use loopback).
pub async fn bind_endpoint(seed: &[u8; 32], addr: SocketAddrV4) -> Result<Endpoint, EndpointError> {
    bind(seed, addr, RelayMode::Disabled).await
}

/// Endpoint for the internet: the only relay it knows is `relay_url`.
pub async fn build_net_endpoint(
    seed: &[u8; 32],
    port: u16,
    relay_url: &str,
) -> Result<Endpoint, EndpointError> {
    let mut relay = RelayMap::from(parse_relay(relay_url)?);
    if let (_, Some(token)) = split_relay_url(relay_url) {
        relay = relay.with_auth_token(token);
    }
    let relay = RelayMode::Custom(relay);
    bind(seed, SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port), relay).await
}

async fn bind(
    seed: &[u8; 32],
    addr: SocketAddrV4,
    relay: RelayMode,
) -> Result<Endpoint, EndpointError> {
    Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::from_bytes(seed))
        .relay_mode(relay)
        .clear_ip_transports()
        .bind_addr(addr)
        .map_err(|e| EndpointError::Bind(e.to_string()))?
        .transport_config(transport()?)
        .bind()
        .await
        .map_err(|e| EndpointError::Bind(format!("{e:#}")))
}

fn endpoint_id(pk: &Pk) -> Result<PublicKey, EndpointError> {
    PublicKey::from_bytes(&pk.to_bytes()).map_err(|_| EndpointError::Key)
}

/// Address of an agent on the local network.
pub fn lan_addr(pk: &Pk, addr: SocketAddr) -> Result<EndpointAddr, EndpointError> {
    Ok(EndpointAddr::new(endpoint_id(pk)?).with_ip_addr(addr))
}

/// Address of an agent on the internet.
pub fn net_addr(pk: &Pk, relay_url: &str) -> Result<EndpointAddr, EndpointError> {
    Ok(EndpointAddr::new(endpoint_id(pk)?).with_relay_url(parse_relay(relay_url)?))
}

/// Without the token: other computers and the log see this address.
fn parse_relay(url: &str) -> Result<RelayUrl, EndpointError> {
    if !valid_relay_url(url) {
        return Err(EndpointError::RelayUrl);
    }
    let (address, _) = split_relay_url(url);
    address.parse().map_err(|_| EndpointError::RelayUrl)
}

/// Calls `report` with the state of the connection to the relay, first now and then after
/// every change. Ends together with the endpoint.
pub async fn watch_relay(endpoint: &Endpoint, mut report: impl FnMut(bool)) {
    let mut status = endpoint.home_relay_status();
    let mut last = None;
    loop {
        let online = status.get().iter().any(|relay| relay.is_connected());
        if last.replace(online) != Some(online) {
            report(online);
        }
        tokio::select! {
            changed = status.updated() => if changed.is_err() { return },
            () = endpoint.closed() => return,
        }
    }
}

/// The other side is known: from now on it may send as much as the work needs.
pub fn open_window(conn: &iroh::endpoint::Connection) {
    conn.set_receive_window(VarInt::from_u32(RECEIVE_WINDOW));
}

/// Public key of the remote side of a connection.
pub fn peer_pk(conn: &iroh::endpoint::Connection) -> Pk {
    Pk::from_bytes(conn.remote_id().as_bytes())
}
