//! Points the DNS setting of Windows at the proxy and finds the real servers (2.4).

use crate::app::{lock, App};
use crate::state::{load_or_mark_bad, state_file};
use anyhow::{Context, Result};
use linor_core::consts::{
    COUNTERS_FILE, COUNTER_FAIL_MODE, DNS_GUARD_INTERVAL_MS, DNS_PORT, HEARTBEAT_FILE,
    HEARTBEAT_INTERVAL_MS, PROBLEM_DNS_ADAPTER, PROBLEM_DNS_CLOSED, TMP_DIR, UPSTREAM_DNS_FILE,
};
use linor_core::dnscfg::{needs_proxy, upstream_servers, uses_proxy, SavedDns};
use linor_core::policy::base::FailMode;
use linor_core::state::{atomic_write, read_json_opt, set_json_field};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::MissedTickBehavior;

/// Another program has the port for so long: the teacher is told.
const CLOSED_REPORT: Duration = Duration::from_secs(15);
/// Now the internet is opened, if the policy allows it.
const CLOSED_OPEN: Duration = Duration::from_secs(60);

/// Works every five seconds, because the network may change, and at once when the policy or the server changes.
pub async fn dns_guard_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_millis(DNS_GUARD_INTERVAL_MS));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut policy = app.guard.serials();
    let mut listening = app.dns.listening.subscribe();
    let mut beat = 0;
    loop {
        // The senders live in `app`, so `changed` cannot fail.
        tokio::select! {
            _ = every.tick() => {}
            _ = policy.changed() => {}
            _ = listening.changed() => {}
        }
        let now = app.clock.now_ms();
        let due = now.abs_diff(beat) >= HEARTBEAT_INTERVAL_MS.unsigned_abs();
        if due {
            beat = now;
        }
        let here = app.clone();
        let done = tokio::task::spawn_blocking(move || {
            if due {
                heartbeat(&here);
            }
            guard_dns_apply(&here)
        });
        let error = match done.await {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(format!("{e:#}")),
            Err(e) => Some(e.to_string()),
        };
        if let Some(e) = &error {
            tracing::error!("DNS setting: {e}");
        }
        app.set_problem(PROBLEM_DNS_ADAPTER, error.is_some());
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
/// Without a policy there is no proxy: an adapter that still asks it gets its own servers
/// back, for example after a move to another room. Blocks.
pub fn guard_dns_apply(app: &App) -> Result<()> {
    let Some(policy) = app.guard.policy() else {
        app.set_problem(PROBLEM_DNS_CLOSED, false);
        let file = state_file(&app.cfg.data_dir, UPSTREAM_DNS_FILE);
        if file.exists() || app.platform.adapters()?.iter().any(uses_proxy) {
            tracing::info!("no policy: the adapters get their own DNS servers back");
            app.platform.restore_dns(&app.cfg.data_dir)?;
            // The next policy has to save the setting of that time.
            if file.exists() {
                std::fs::remove_file(&file).context(UPSTREAM_DNS_FILE)?;
            }
        }
        return Ok(());
    };
    let guard = &policy.base.settings.guard;
    store_fail_mode(&app.cfg.data_dir, guard.fail_mode).context(COUNTERS_FILE)?;

    let adapters = app.platform.adapters()?;
    let file = state_file(&app.cfg.data_dir, UPSTREAM_DNS_FILE);
    let mut saved =
        load_or_mark_bad(&file, |path| Ok(read_json_opt::<SavedDns>(path)?)).unwrap_or_default();
    let open = !app.dns.listening.borrow().is_empty();
    let closed_for = {
        let mut closed = lock(&app.dns.closed);
        *closed = (!open).then(|| closed.unwrap_or_else(Instant::now));
        closed.map_or(Duration::ZERO, |since| since.elapsed())
    };
    app.set_problem(PROBLEM_DNS_CLOSED, closed_for >= CLOSED_REPORT);
    if closed_for >= CLOSED_OPEN
        && guard.fail_mode == FailMode::Open
        && adapters.iter().any(uses_proxy)
    {
        tracing::warn!("the DNS server cannot be opened, the internet is opened");
        app.platform.restore_dns(&app.cfg.data_dir)?;
    }
    if open {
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
