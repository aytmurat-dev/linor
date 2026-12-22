//! Starts the network part and the periodic tasks, and stops them.

use crate::app::App;
use crate::conn::{handle, revoked_loop, Connections};
use crate::ops::Via;
use anyhow::{Context, Result};
use linor_core::consts::{ALPN_ADMIN, ALPN_SESSION};
use linor_core::proto::AgentState;
use linor_net::discovery::DiscoveryResponder;
use linor_net::endpoint::bind_endpoint;
use linor_net::iroh::Endpoint;
use linor_net::rpc::serve;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinSet;

const RETENTION_DAYS: u32 = 30;
const STOP_LIMIT: Duration = Duration::from_secs(5);

/// The running agent.
pub struct Agent {
    app: Arc<App>,
    discovery: DiscoveryResponder,
    /// `None` while the computer is not paired (D.5).
    endpoint: Option<Endpoint>,
    tasks: JoinSet<()>,
}

impl Agent {
    pub async fn start(app: Arc<App>) -> Result<Self> {
        let mut tasks = JoinSet::new();
        let endpoint = if app.state() == AgentState::Unpaired {
            tracing::warn!("no room file, waiting to be paired");
            None
        } else {
            let endpoint = bind_endpoint(&app.identity.seed(), app.cfg.lan_addr)
                .await
                .context("LAN endpoint")?;
            let conns = Arc::new(Connections::default());
            tasks.spawn(revoked_loop(app.clone(), conns.clone()));
            let server = app.clone();
            tasks.spawn(serve(
                endpoint.clone(),
                &[ALPN_SESSION, ALPN_ADMIN],
                move |conn, _alpn| handle(server.clone(), conns.clone(), conn, Via::Lan),
            ));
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
                .context("discovery port")?;

        tasks.spawn(tick_loop(app.clone()));
        tasks.spawn(focus_keys_loop(app.clone()));
        tasks.spawn(prune_loop(app.clone()));
        Ok(Self {
            app,
            discovery,
            endpoint,
            tasks,
        })
    }

    pub fn discovery_addr(&self) -> SocketAddr {
        self.discovery.local_addr()
    }

    pub fn lan_addr(&self) -> Option<SocketAddr> {
        self.endpoint
            .as_ref()
            .and_then(|e| e.bound_sockets().first().copied())
    }

    /// Runs until `shutdown` becomes true, then stops everything within five seconds.
    pub async fn wait(mut self) {
        let mut shutdown = self.app.shutdown.subscribe();
        // The sender lives in `app`, so this ends only with a real request.
        let _ = shutdown.wait_for(|stop| *stop).await;
        tracing::info!("stopping");
        self.tasks.abort_all();
        if let Some(endpoint) = &self.endpoint {
            if tokio::time::timeout(STOP_LIMIT, endpoint.close())
                .await
                .is_err()
            {
                tracing::warn!("endpoint did not close in time");
            }
        }
    }
}

async fn tick_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_secs(1));
    loop {
        every.tick().await;
        app.tick();
    }
}

/// Applies the newest wanted state of the lock-time keys, one change at a time.
/// The first run turns them off in case the previous agent died during a lock (1.5.13).
async fn focus_keys_loop(app: Arc<App>) {
    let mut wanted = app.focus_keys.subscribe();
    loop {
        let on = *wanted.borrow_and_update();
        let platform = app.platform.clone();
        let done = tokio::task::spawn_blocking(move || platform.set_focus_keys(on)).await;
        if let Ok(Err(e)) = done {
            tracing::error!("keyboard filter: {e:#}");
        }
        if wanted.changed().await.is_err() {
            return;
        }
    }
}

async fn prune_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_secs(24 * 3600));
    loop {
        every.tick().await;
        let app = app.clone();
        let done = tokio::task::spawn_blocking(move || app.db.prune(RETENTION_DAYS)).await;
        if let Ok(Err(e)) = done {
            tracing::error!("prune: {e}");
        }
    }
}
