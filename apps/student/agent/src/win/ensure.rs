//! Settings of Windows that the agent keeps in place (1.5.13).

use crate::app::App;
use crate::nmh::manifest_text;
use crate::platform::Platform;
use crate::win::WindowsPlatform;
use anyhow::Result;
use linor_core::consts::{
    ENSURE_STATE_INTERVAL_MS, FW_BLOCK_DNS, FW_BLOCK_DOT, FW_DNS_TRICK_OK, FW_NET, KF_STATIC,
    LAUNCHER_EXE, LINOR_DATA_DIR, NMH_EXE, NMH_HOST, PROBLEM_PROXY, REG_DISABLE_LOCK,
    REG_NATIVE_HOSTS, REG_POLICY_SYSTEM, TASK_MAINTENANCE, TASK_WATCHDOG,
};
use linor_core::hardening::desired_block_rules;
use linor_core::policy::base::PolicySettings;
use linor_core::state::atomic_write;
use linor_win::paths::install_dir;
use linor_win::{browsers, clipboard, firewall, registry, tasks};
use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::MissedTickBehavior;

fn disable_lock_workstation() -> Result<()> {
    if registry::get_dword(REG_POLICY_SYSTEM, REG_DISABLE_LOCK)? != Some(1) {
        registry::set_dword(REG_POLICY_SYSTEM, REG_DISABLE_LOCK, 1)?;
    }
    Ok(())
}

/// Tells the browsers where the native messaging host is (5.2.6).
fn native_host(bin: &Path) -> Result<()> {
    let manifest = bin.join(format!("{NMH_HOST}.json"));
    let text = manifest_text(&bin.join(NMH_EXE))?;
    if std::fs::read(&manifest).ok().as_deref() != Some(text.as_bytes()) {
        atomic_write(&manifest, text.as_bytes())?;
    }
    let path = manifest.to_string_lossy();
    for key in REG_NATIVE_HOSTS {
        if registry::get_string(key, "")?.as_deref() != Some(&*path) {
            registry::set_string(key, "", &path)?;
        }
    }
    Ok(())
}

/// The steps do not depend on each other: a failed one is logged and the rest still run.
/// Returns whether the student can change the proxy.
pub fn ensure_state(bin: &Path, settings: Option<&PolicySettings>, relay: bool) -> bool {
    let proxy_open = Cell::new(false);
    let steps: [(&str, &dyn Fn() -> Result<()>); 8] = [
        ("DisableLockWorkstation", &disable_lock_workstation),
        ("firewall", &|| Ok(firewall::ensure_lan_rules()?)),
        (FW_NET, &|| Ok(firewall::ensure_net_rule(relay)?)),
        ("Keyboard Filter", &|| super::set_keys(KF_STATIC, true)),
        (TASK_WATCHDOG, &|| {
            Ok(tasks::ensure_watchdog(&install_dir().join(LAUNCHER_EXE))?)
        }),
        (NMH_HOST, &|| native_host(bin)),
        ("browser policy", &|| {
            proxy_open.set(browsers::set_policy(settings)?);
            Ok(())
        }),
        ("blocking rules", &|| {
            let rules = desired_block_rules(settings.is_some(), FW_DNS_TRICK_OK);
            let known = [FW_BLOCK_DOT, FW_BLOCK_DNS].concat();
            Ok(firewall::ensure_block_rules(&rules, &known)?)
        }),
    ];
    for (name, step) in steps {
        if let Err(e) = step() {
            tracing::error!("ensure_state, {name}: {e:#}");
        }
    }
    proxy_open.get()
}

/// The folder of the students exists also on a computer that is never frozen (3.5.1).
fn shared_dir() {
    if let Err(e) = WindowsPlatform.prepare_shared_dir() {
        tracing::error!("{LINOR_DATA_DIR}: {e:#}");
    }
}

/// Weekday and hour of the maintenance window.
type Window = Option<(u8, u8)>;

/// A frozen computer forgets its task with every restart, so the first call always sets it.
fn ensure_maintenance(window: Window) -> Result<()> {
    match window {
        Some((weekday, hour)) => {
            tasks::set_maintenance(&install_dir().join(LAUNCHER_EXE), weekday, hour)?;
        }
        None => tasks::delete(TASK_MAINTENANCE)?,
    }
    Ok(())
}

/// Repeats the steps every ten minutes and after every accepted policy.
pub async fn ensure_loop(app: Arc<App>, bin: Arc<Path>) {
    let mut every = tokio::time::interval(Duration::from_millis(ENSURE_STATE_INTERVAL_MS));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let _ = tokio::task::spawn_blocking(shared_dir).await;
    let mut task: Option<Window> = None;
    loop {
        tokio::select! {
            _ = every.tick() => {}
            () = app.ensure.notified() => {}
        }
        let policy = app.guard.policy();
        let settings = policy.as_ref().map(|p| p.base.settings.clone());
        let window = policy.and_then(|p| {
            let window = &p.base.settings.freeze.maintenance;
            window.enabled.then_some((window.weekday, window.hour))
        });
        if task != Some(window) {
            match tokio::task::spawn_blocking(move || ensure_maintenance(window)).await {
                Ok(Ok(())) => task = Some(window),
                Ok(Err(e)) => tracing::error!("{TASK_MAINTENANCE}: {e:#}"),
                Err(e) => tracing::error!("{TASK_MAINTENANCE}: {e}"),
            }
        }
        let exam = app.guard.layer().is_some_and(|l| l.layer.sticky);
        let history = tokio::task::spawn_blocking(move || clipboard::block_history(exam)).await;
        if let Ok(Err(e)) = history {
            tracing::error!("history of the clipboard: {e}");
        }
        let bin = bin.clone();
        let relay = app.room().is_some_and(|r| r.relay_url.is_some());
        let work = move || ensure_state(&bin, settings.as_ref(), relay);
        if let Ok(open) = tokio::task::spawn_blocking(work).await {
            app.set_problem(PROBLEM_PROXY, open);
        }
    }
}
