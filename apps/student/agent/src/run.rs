//! Starts the network part and the periodic tasks, and stops them.

use crate::app::App;
use crate::applocker::applocker_loop;
use crate::apps::guard_loop;
use crate::conn::{handle, revoked_loop, Connections};
use crate::desktop::desktop_loop;
use crate::dns::dns_loop;
use crate::dns::system::dns_guard_loop;
use crate::freeze::freeze_loop;
use crate::net::net_loop;
use crate::ops::Via;
use crate::soft::soft_loop;
use crate::update::{clean_later, on_trial, switch_loop};
use anyhow::{bail, Context, Result};
use linor_core::consts::{
    ALPN_ADMIN, ALPN_PEER, ALPN_SESSION, ENSURE_STATE_INTERVAL_MS, NETWORK_TRIAL_MS,
};
use linor_core::proto::AgentState;
use linor_net::discovery::DiscoveryResponder;
use linor_net::endpoint::bind_endpoint;
use linor_net::iroh::Endpoint;
use linor_net::rpc::serve;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::MissedTickBehavior;

const STOP_LIMIT: Duration = Duration::from_secs(5);
pub(crate) const BIND_RETRY_MAX: Duration = Duration::from_secs(30);
/// Every attempt starts PowerShell, so a Windows without Keyboard Filter is asked rarely.
const KEYS_RETRY_MAX: Duration = Duration::from_millis(ENSURE_STATE_INTERVAL_MS);

/// The network part: discovery and the LAN endpoint.
struct Network {
    discovery: DiscoveryResponder,
    /// `None` while the computer is not paired (D.5).
    endpoint: Option<Endpoint>,
    /// The internet endpoint; ends by itself after a stop request.
    net: JoinHandle<()>,
    tasks: JoinSet<()>,
}

impl Network {
    async fn start(app: &Arc<App>) -> Result<Self> {
        let endpoint = if app.state() == AgentState::Unpaired {
            tracing::warn!("no room file, waiting to be paired");
            None
        } else {
            let endpoint = bind_endpoint(&app.identity.seed(), app.cfg.lan_addr)
                .await
                .context("LAN endpoint")?;
            app.relay.set_endpoint(endpoint.clone());
            Some(endpoint)
        };
        let lan_port = endpoint
            .as_ref()
            .and_then(|e| e.bound_sockets().first().map(SocketAddr::port))
            .unwrap_or(app.cfg.lan_addr.port());
        let here = app.clone();
        let discovery =
            DiscoveryResponder::spawn(app.cfg.discovery_addr.into(), move || here.here(lan_port))
                .await
                .context("discovery port");
        let discovery = match (discovery, &endpoint) {
            (Ok(discovery), _) => discovery,
            (Err(e), Some(endpoint)) => {
                // Frees the port for the next attempt.
                endpoint.close().await;
                return Err(e);
            }
            (Err(e), None) => return Err(e),
        };

        let mut tasks = JoinSet::new();
        // Both endpoints share the limits.
        let conns = Arc::new(Connections::default());
        let net = tokio::spawn(net_loop(app.clone(), conns.clone()));
        if let Some(endpoint) = &endpoint {
            tasks.spawn(revoked_loop(app.clone(), conns.clone()));
            let server = app.clone();
            tasks.spawn(serve(
                endpoint.clone(),
                &[ALPN_SESSION, ALPN_ADMIN, ALPN_PEER],
                move |conn, _alpn| handle(server.clone(), conns.clone(), conn, Via::Lan),
            ));
        }
        Ok(Self {
            discovery,
            endpoint,
            net,
            tasks,
        })
    }

    /// Another program may hold a port for a while, so this tries until it succeeds.
    async fn start_patiently(app: &Arc<App>) -> Self {
        let mut failures = 0;
        loop {
            match Self::start(app).await {
                Ok(network) => return network,
                Err(e) => tracing::error!("network, trying again: {e:#}"),
            }
            failures += 1;
            tokio::time::sleep(backoff(failures, BIND_RETRY_MAX)).await;
        }
    }

    async fn stop(mut self) {
        self.tasks.abort_all();
        let lan = async {
            if let Some(endpoint) = &self.endpoint {
                endpoint.close().await;
            }
        };
        let both = async { tokio::join!(lan, &mut self.net) };
        if tokio::time::timeout(STOP_LIMIT, both).await.is_err() {
            tracing::warn!("the endpoints did not close in time");
            self.net.abort();
        }
    }
}

/// Tasks that work without the network.
struct Local {
    tasks: JoinSet<()>,
    /// Ends by itself after a stop request.
    focus_keys: JoinHandle<()>,
}

impl Local {
    fn start(app: &Arc<App>) -> Self {
        let mut tasks = JoinSet::new();
        tasks.spawn(tick_loop(app.clone()));
        tasks.spawn(prune_loop(app.clone()));
        tasks.spawn(flush_loop(app.clone()));
        tasks.spawn(switch_loop(app.clone()));
        tasks.spawn(freeze_loop(app.clone()));
        tasks.spawn(soft_loop(app.clone()));
        tasks.spawn(desktop_loop(app.clone()));
        tasks.spawn(clean_later(app.clone()));
        tasks.spawn(dns_loop(app.clone()));
        tasks.spawn(dns_guard_loop(app.clone()));
        tasks.spawn(guard_loop(app.clone()));
        tasks.spawn(applocker_loop(app.clone()));
        Self {
            tasks,
            focus_keys: tokio::spawn(focus_keys_loop(app.clone())),
        }
    }

    /// Ends when a task has panicked. Without its loops the agent would look alive, but a
    /// lesson would never expire.
    async fn broken(&mut self) -> anyhow::Error {
        loop {
            match self.tasks.join_next().await {
                Some(Ok(())) => {}
                Some(Err(e)) => return anyhow::anyhow!("a task has ended: {e}"),
                None => std::future::pending().await,
            }
        }
    }

    async fn stop(mut self) {
        self.tasks.abort_all();
        if tokio::time::timeout(STOP_LIMIT, &mut self.focus_keys)
            .await
            .is_err()
        {
            tracing::warn!("the lock-time keys were not turned off in time");
            self.focus_keys.abort();
        }
    }
}

/// Waits for a stop request. The sender lives in `app`, so this ends only with a real one.
async fn stop_requested(app: &App) {
    let _ = app.shutdown.subscribe().wait_for(|stop| *stop).await;
    tracing::info!("stopping");
}

/// The running agent.
pub struct Agent {
    app: Arc<App>,
    network: Network,
    local: Local,
}

impl Agent {
    /// Fails when a port is taken.
    pub async fn start(app: Arc<App>) -> Result<Self> {
        let network = Network::start(&app).await?;
        let local = Local::start(&app);
        Ok(Self {
            app,
            network,
            local,
        })
    }

    pub fn discovery_addr(&self) -> SocketAddr {
        self.network.discovery.local_addr()
    }

    pub fn lan_addr(&self) -> Option<SocketAddr> {
        self.network
            .endpoint
            .as_ref()
            .and_then(|e| e.bound_sockets().first().copied())
    }

    /// Runs until `shutdown` becomes true, then stops everything within five seconds. Fails
    /// when a task has died: the launcher then starts the agent again.
    pub async fn wait(mut self) -> Result<()> {
        let result = tokio::select! {
            () = stop_requested(&self.app) => Ok(()),
            e = self.local.broken() => Err(e),
        };
        tokio::join!(self.network.stop(), self.local.stop());
        result
    }

    /// Runs the agent until `shutdown`. A taken port only delays the network part.
    pub async fn run(app: Arc<App>) -> Result<()> {
        // Without the network no teacher could send a better version.
        let trial = on_trial(&app.cfg.data_dir);
        let local = Local::start(&app);
        let network = tokio::select! {
            network = Network::start_patiently(&app) => network,
            () = stop_requested(&app) => {
                local.stop().await;
                return Ok(());
            }
            () = tokio::time::sleep(Duration::from_millis(NETWORK_TRIAL_MS)), if trial => {
                local.stop().await;
                bail!("this new version cannot open the network");
            }
        };
        let agent = Self {
            app,
            network,
            local,
        };
        agent.wait().await
    }
}

/// Pause after `failures` failed attempts in a row: 1, 2, 4 … seconds, at most `max`.
pub(crate) fn backoff(failures: u32, max: Duration) -> Duration {
    Duration::from_secs(1 << failures.saturating_sub(1).min(16)).min(max)
}

async fn tick_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_secs(1));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        app.tick();
    }
}

/// Applies the newest wanted state of the lock-time keys, one change at a time, and repeats
/// a failed change. The first run turns them off in case the previous agent died during a
/// lock (1.5.13). After a stop request it turns them off and ends.
async fn focus_keys_loop(app: Arc<App>) {
    let mut wanted = app.focus_keys.subscribe();
    let mut shutdown = app.shutdown.subscribe();
    let mut applied = None;
    let mut failures = 0;
    loop {
        let stopping = *shutdown.borrow_and_update();
        let on = *wanted.borrow_and_update() && !stopping;
        if applied != Some(on) {
            let platform = app.platform.clone();
            let done = tokio::task::spawn_blocking(move || platform.set_focus_keys(on)).await;
            match done {
                Ok(Ok(())) => {
                    applied = Some(on);
                    failures = 0;
                    continue;
                }
                Ok(Err(e)) => tracing::error!("keyboard filter: {e:#}"),
                Err(e) => tracing::error!("keyboard filter: {e}"),
            }
            // A failed change may have been carried out in part.
            applied = None;
            failures += 1;
        }
        if stopping {
            return;
        }
        // The senders live in `app`, so `changed` cannot fail.
        tokio::select! {
            _ = wanted.changed() => failures = 0,
            _ = shutdown.changed() => {}
            () = tokio::time::sleep(backoff(failures, KEYS_RETRY_MAX)), if applied.is_none() => {}
        }
    }
}

async fn flush_loop(app: Arc<App>) {
    loop {
        app.flush.notified().await;
        let platform = app.platform.clone();
        match tokio::task::spawn_blocking(move || platform.flush_dns()).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::error!("flush the DNS cache: {e:#}"),
            Err(e) => tracing::error!("flush the DNS cache: {e}"),
        }
    }
}

async fn prune_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_secs(24 * 3600));
    loop {
        every.tick().await;
        let app = app.clone();
        let policy = app.guard.policy();
        let settings = policy.map(|p| p.base.settings.logs.clone());
        let retention = settings.unwrap_or_default().retention_days;
        let done = tokio::task::spawn_blocking(move || app.db.prune(retention.into())).await;
        if let Ok(Err(e)) = done {
            tracing::error!("prune: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_up_to_the_limit() {
        let got = [1, 2, 3, 5, 6, 1000].map(|n| backoff(n, BIND_RETRY_MAX).as_secs());
        assert_eq!(got, [1, 2, 4, 16, 30, 30]);
    }
}
