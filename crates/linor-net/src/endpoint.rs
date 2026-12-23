//! LAN endpoint configuration (E.1).

use iroh::endpoint::{presets, QuicTransportConfig, VarInt};
use iroh::{Endpoint, EndpointAddr, PublicKey, RelayMode, SecretKey};
use linor_core::consts::{IDLE_TIMEOUT_MS, KEEP_ALIVE_MS};
use linor_core::crypto::Pk;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;
use thiserror::Error;

/// Unread data that one connection may keep in memory, also before `hello`.
const RECEIVE_WINDOW: u32 = 16 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum EndpointError {
    #[error("cannot bind the endpoint: {0}")]
    Bind(String),
    #[error("not a valid public key")]
    Key,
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
        .receive_window(VarInt::from_u32(RECEIVE_WINDOW))
        .build())
}

/// Endpoint without relays or address lookup, bound to `0.0.0.0:<port>`.
pub async fn build_lan_endpoint(seed: &[u8; 32], port: u16) -> Result<Endpoint, EndpointError> {
    bind_endpoint(seed, SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)).await
}

/// Same as [`build_lan_endpoint`] with an explicit local address (tests use loopback).
pub async fn bind_endpoint(seed: &[u8; 32], addr: SocketAddrV4) -> Result<Endpoint, EndpointError> {
    Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::from_bytes(seed))
        .relay_mode(RelayMode::Disabled)
        .clear_ip_transports()
        .bind_addr(addr)
        .map_err(|e| EndpointError::Bind(e.to_string()))?
        .transport_config(transport()?)
        .bind()
        .await
        .map_err(|e| EndpointError::Bind(format!("{e:#}")))
}

/// Address of an agent on the local network.
pub fn lan_addr(pk: &Pk, addr: SocketAddr) -> Result<EndpointAddr, EndpointError> {
    let id = PublicKey::from_bytes(&pk.to_bytes()).map_err(|_| EndpointError::Key)?;
    Ok(EndpointAddr::new(id).with_ip_addr(addr))
}

/// Public key of the remote side of a connection.
pub fn peer_pk(conn: &iroh::endpoint::Connection) -> Pk {
    Pk::from_bytes(conn.remote_id().as_bytes())
}
