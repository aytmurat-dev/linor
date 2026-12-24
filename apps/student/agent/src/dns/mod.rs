//! Local DNS server that applies the policy (F.4, 2.3).

pub mod handler;
pub mod server;
pub mod stats;
pub mod system;
pub mod upstream;

use crate::app::App;
use handler::{Handler, Rules};
use linor_core::policy::{Decision, Engine};
use server::Listeners;
use stats::Stats;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use upstream::{Resolver, Upstream};

const BIND_RETRY: Duration = Duration::from_secs(10);
const STATS_INTERVAL: Duration = Duration::from_secs(3600);

/// State of the DNS server that other parts of the agent use.
pub struct Dns {
    pub upstream: Arc<Upstream>,
    pub stats: Stats,
    /// Addresses the server listens on; empty while it does not run.
    pub listening: watch::Sender<Vec<SocketAddr>>,
    /// There is a policy, but the server is not open since then.
    pub closed: Mutex<Option<Instant>>,
}

impl Default for Dns {
    fn default() -> Self {
        Self {
            upstream: Arc::new(Upstream::default()),
            stats: Stats::default(),
            listening: watch::Sender::new(Vec::new()),
            closed: Mutex::default(),
        }
    }
}

impl Rules for App {
    fn engine(&self) -> Option<Arc<Engine>> {
        self.guard.engine()
    }

    fn stats(&self) -> &Stats {
        &self.dns.stats
    }

    fn seen(&self, host: &str, decision: &Decision) {
        self.host_seen(host, decision);
    }
}

impl Resolver for Upstream {
    async fn query(&self, packet: &[u8], tcp: bool) -> Option<Vec<u8>> {
        self.ask(packet, tcp).await
    }
}

/// Opens the server when the first policy is there and keeps it open.
pub async fn dns_loop(app: Arc<App>) {
    let mut policy = app.guard.serials();
    // The sender lives in `app`, so this ends only with a policy.
    let _ = policy.wait_for(Option::is_some).await;

    let handler = Arc::new(Handler::new(app.clone(), app.dns.upstream.clone()));
    let listeners = loop {
        match Listeners::open(&app.cfg.dns_addrs, handler.clone()).await {
            Ok(listeners) => break listeners,
            Err(e) => tracing::error!("DNS server, trying again: {e}"),
        }
        tokio::time::sleep(BIND_RETRY).await;
    };
    tracing::info!(addrs = ?listeners.addrs, "DNS server is open");
    app.dns.listening.send_replace(listeners.addrs.clone());

    let start = tokio::time::Instant::now() + STATS_INTERVAL;
    let mut every = tokio::time::interval_at(start, STATS_INTERVAL);
    loop {
        every.tick().await;
        app.dns.stats.log();
    }
}
