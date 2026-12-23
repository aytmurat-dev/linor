//! Settings of Windows that the agent keeps in place (1.5.13).

use crate::app::App;
use anyhow::Result;
use linor_core::consts::{
    ENSURE_STATE_INTERVAL_MS, KF_STATIC, LAUNCHER_EXE, REG_DISABLE_LOCK, REG_POLICY_SYSTEM,
    TASK_WATCHDOG,
};
use linor_win::paths::install_dir;
use linor_win::{browsers, firewall, registry, tasks};
use std::sync::Arc;
use std::time::Duration;

fn disable_lock_workstation() -> Result<()> {
    if registry::get_dword(REG_POLICY_SYSTEM, REG_DISABLE_LOCK)? != Some(1) {
        registry::set_dword(REG_POLICY_SYSTEM, REG_DISABLE_LOCK, 1)?;
    }
    Ok(())
}

/// The steps do not depend on each other: a failed one is logged and the rest still run.
pub fn ensure_state(has_policy: bool) {
    let steps: [(&str, &dyn Fn() -> Result<()>); 5] = [
        ("DisableLockWorkstation", &disable_lock_workstation),
        ("firewall", &|| Ok(firewall::ensure_lan_rules()?)),
        ("Keyboard Filter", &|| super::set_keys(KF_STATIC, true)),
        (TASK_WATCHDOG, &|| {
            Ok(tasks::ensure_watchdog(&install_dir().join(LAUNCHER_EXE))?)
        }),
        ("encrypted DNS", &|| {
            Ok(browsers::forbid_encrypted_dns(has_policy)?)
        }),
    ];
    for (name, step) in steps {
        if let Err(e) = step() {
            tracing::error!("ensure_state, {name}: {e:#}");
        }
    }
}

/// Repeats the steps every ten minutes and after every accepted policy.
pub async fn ensure_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_millis(ENSURE_STATE_INTERVAL_MS));
    loop {
        tokio::select! {
            _ = every.tick() => {}
            () = app.ensure.notified() => {}
        }
        let has_policy = app.guard.policy().is_some();
        let _ = tokio::task::spawn_blocking(move || ensure_state(has_policy)).await;
    }
}
