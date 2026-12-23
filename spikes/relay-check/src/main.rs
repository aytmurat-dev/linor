//! Stage 6.1.5: two computers in different networks talk through the relay. The endpoints
//! are the ones of the product (`ep_net`, E.1).

use anyhow::{ensure, Context, Result};
use clap::Parser;
use linor_core::consts::PORT_NET;
use linor_core::crypto::{KeyPair, Pk};
use linor_net::endpoint::{build_net_endpoint, net_addr, watch_relay};
use linor_net::iroh::endpoint::Connection;
use linor_net::iroh::{Endpoint, TransportAddr};
use std::time::{Duration, Instant};
use tokio::time::timeout;

const ALPN: &[u8] = b"linor/relay-check/1";
const LIMIT: Duration = Duration::from_secs(10);
const REQUESTS: u32 = 100;

#[derive(Parser)]
enum Cmd {
    /// Print a new seed and its public key.
    Keygen,
    /// Answer clients (the computer at school).
    Server {
        #[arg(long)]
        relay: String,
        /// Seed from `keygen`.
        #[arg(long)]
        key: String,
        #[arg(long, default_value_t = PORT_NET)]
        port: u16,
    },
    /// Connect to the server from another network and measure.
    Client {
        #[arg(long)]
        relay: String,
        #[arg(long)]
        key: String,
        /// Public key of the server.
        #[arg(long)]
        peer: String,
    },
}

fn seed(text: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(text)?;
    bytes.try_into().ok().context("the key is not 32 bytes")
}

fn path_of(conn: &Connection) -> &'static str {
    let paths = conn.paths();
    let selected = paths.iter().find(|p| p.is_selected());
    match selected.map(|p| p.remote_addr().clone()) {
        Some(TransportAddr::Ip(_)) => "direct",
        Some(_) => "relay",
        None => "unknown",
    }
}

async fn echo(conn: Connection) -> Result<()> {
    loop {
        let (mut send, mut recv) = conn.accept_bi().await?;
        let data = recv.read_to_end(1024).await?;
        send.write_all(&data).await?;
        send.finish()?;
    }
}

async fn server(endpoint: Endpoint) -> Result<()> {
    endpoint.set_alpns(vec![ALPN.to_vec()]);
    let watcher = endpoint.clone();
    tokio::spawn(async move {
        watch_relay(&watcher, |online| println!("relay connected: {online}")).await;
    });
    while let Some(incoming) = endpoint.accept().await {
        tokio::spawn(async move {
            match incoming.await {
                Ok(conn) => {
                    println!("connected: {}", conn.remote_id());
                    let _ = echo(conn).await;
                }
                Err(e) => println!("failed: {e:#}"),
            }
        });
    }
    Ok(())
}

async fn client(endpoint: &Endpoint, relay: &str, peer: &str) -> Result<()> {
    let start = Instant::now();
    timeout(LIMIT, endpoint.online())
        .await
        .context("no connection to the relay")?;
    println!("relay_connect_s: {:.2}", start.elapsed().as_secs_f64());
    let target = net_addr(&Pk::new(peer)?, relay)?;
    let conn = timeout(LIMIT, endpoint.connect(target, ALPN))
        .await
        .context("no answer from the server")??;
    println!("connect_time_s: {:.2}", start.elapsed().as_secs_f64());
    println!("first path: {}", path_of(&conn));

    let (mut sum, mut max) = (Duration::ZERO, Duration::ZERO);
    for i in 0..REQUESTS {
        let start = Instant::now();
        let (mut send, mut recv) = conn.open_bi().await?;
        send.write_all(&i.to_le_bytes()).await?;
        send.finish()?;
        let back = timeout(LIMIT, recv.read_to_end(1024)).await??;
        ensure!(back == i.to_le_bytes(), "a wrong answer");
        sum += start.elapsed();
        max = max.max(start.elapsed());
    }
    println!(
        "rtt_ms average: {:.1}",
        (sum / REQUESTS).as_secs_f64() * 1e3
    );
    println!("rtt_ms longest: {:.1}", max.as_secs_f64() * 1e3);
    println!("last path: {}", path_of(&conn));
    println!("relay_ok: yes");
    conn.close(0u32.into(), b"done");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    match Cmd::parse() {
        Cmd::Keygen => {
            let key = KeyPair::generate()?;
            println!("seed:   {}", hex::encode(key.seed()));
            println!("public: {}", key.public());
            Ok(())
        }
        Cmd::Server { relay, key, port } => {
            server(build_net_endpoint(&seed(&key)?, port, &relay).await?).await
        }
        Cmd::Client { relay, key, peer } => {
            let endpoint = build_net_endpoint(&seed(&key)?, 0, &relay).await?;
            let result = client(&endpoint, &relay, &peer).await;
            endpoint.close().await;
            result
        }
    }
}
