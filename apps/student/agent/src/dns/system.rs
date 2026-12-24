//! Points the DNS setting of Windows at the proxy and finds the real servers (2.4).

use crate::app::App;
use crate::state::{load_or_mark_bad, state_file};
use anyhow::{Context, Result};
use linor_core::consts::{
    COUNTERS_FILE, COUNTER_FAIL_MODE, DNS_GUARD_INTERVAL_MS, DNS_PORT, HEARTBEAT_FILE, TMP_DIR,
    UPSTREAM_DNS_FILE,
};
use linor_core::dnscfg::{needs_proxy, upstream_servers, SavedDns};
use linor_core::policy::base::FailMode;
use linor_core::state::{atomic_write, read_json_opt, set_json_field};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::MissedTickBehavior;

/// Works every 30 seconds, and at once when the policy or the server changes.
pub async fn dns_guard_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_millis(DNS_GUARD_INTERVAL_MS));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut policy = app.guard.serials();
    let mut listening = app.dns.listening.subscribe();
    loop {
        // The senders live in `app`, so `changed` cannot fail.
        tokio::select! {
            _ = every.tick() => {}
            _ = policy.changed() => {}
            _ = listening.changed() => {}
        }
        let app = app.clone();
        let done = tokio::task::spawn_blocking(move || {
            heartbeat(&app);
            guard_dns_apply(&app)
        });
        match done.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::error!("DNS setting: {e:#}"),
            Err(e) => tracing::error!("DNS setting: {e}"),
        }
    }
}

/// The launcher opens the internet when this file gets old and the policy allows it.
fn heartbeat(app: &App) {
    let path = app.cfg.data_dir.join(TMP_DIR).join(HEARTBEAT_FILE);
    if let Err(e) = atomic_write(&path, app.clock.now_ms().to_string().as_bytes()) {
        tracing::error!("{}: {e}", path.display());
    }
}

/// Tells the launcher what to do when the agent does not work.
pub fn store_fail_mode(data_dir: &Path, mode: FailMode) -> linor_core::error::Result<()> {
    let value = serde_json::to_value(mode)?;
    set_json_field(
        &state_file(data_dir, COUNTERS_FILE),
        COUNTER_FAIL_MODE,
        value,
    )
}

/// Finds the servers for the proxy; then, if the proxy works, sends every adapter to it.
/// Does nothing before the first policy. Blocks.
pub fn guard_dns_apply(app: &App) -> Result<()> {
    let Some(policy) = app.guard.policy() else {
        return Ok(());
    };
    let guard = &policy.base.settings.guard;
    store_fail_mode(&app.cfg.data_dir, guard.fail_mode).context(COUNTERS_FILE)?;

    let adapters = app.platform.adapters()?;
    let file = state_file(&app.cfg.data_dir, UPSTREAM_DNS_FILE);
    let mut saved =
        load_or_mark_bad(&file, |path| Ok(read_json_opt::<SavedDns>(path)?)).unwrap_or_default();
    if !app.dns.listening.borrow().is_empty() {
        let mut failed = None;
        for adapter in adapters.iter().filter(|a| needs_proxy(a)) {
            // Never replace a setting that could not be saved.
            if saved.remember(adapter, app.clock.now_ms()) {
                atomic_write(&file, &serde_json::to_vec(&saved)?).context(UPSTREAM_DNS_FILE)?;
            }
            set_servers(app, &upstream_servers(&guard.upstream, &adapters, &saved));
            match app.platform.use_dns_proxy(adapter.index) {
                Ok(()) => tracing::info!("DNS of {} goes through the proxy", adapter.name),
                Err(e) => failed = Some(e.context(adapter.name.clone())),
            }
        }
        if let Some(e) = failed {
            return Err(e);
        }
    }
    set_servers(app, &upstream_servers(&guard.upstream, &adapters, &saved));
    Ok(())
}

fn set_servers(app: &App, servers: &[std::net::IpAddr]) {
    let servers: Vec<SocketAddr> = servers
        .iter()
        .map(|ip| SocketAddr::new(*ip, DNS_PORT))
        .collect();
    if *app.dns.upstream.servers() != *servers {
        tracing::info!(?servers, "DNS servers");
        app.dns.upstream.set_servers(servers);
    }
}
