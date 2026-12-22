//! Settings of Windows that the agent keeps in place (1.5.13).

use anyhow::Result;
use linor_core::consts::{
    ENSURE_STATE_INTERVAL_MS, KF_STATIC, REG_DISABLE_LOCK, REG_POLICY_SYSTEM,
};
use linor_win::{firewall, registry};
use std::time::Duration;

fn disable_lock_workstation() -> Result<()> {
    if registry::get_dword(REG_POLICY_SYSTEM, REG_DISABLE_LOCK)? != Some(1) {
        registry::set_dword(REG_POLICY_SYSTEM, REG_DISABLE_LOCK, 1)?;
    }
    Ok(())
}

type Step = fn() -> Result<()>;

/// The steps do not depend on each other: a failed one is logged and the rest still run.
pub fn ensure_state() {
    let steps: [(&str, Step); 3] = [
        ("DisableLockWorkstation", disable_lock_workstation),
        ("firewall", || Ok(firewall::ensure_lan_rules()?)),
        ("Keyboard Filter", || super::set_keys(KF_STATIC, true)),
    ];
    for (name, step) in steps {
        if let Err(e) = step() {
            tracing::error!("ensure_state, {name}: {e:#}");
        }
    }
}

pub async fn ensure_loop() {
    let mut every = tokio::time::interval(Duration::from_millis(ENSURE_STATE_INTERVAL_MS));
    loop {
        every.tick().await;
        let _ = tokio::task::spawn_blocking(ensure_state).await;
    }
}
