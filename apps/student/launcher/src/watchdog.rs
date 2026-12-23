//! Scheduled check of the service and the agent (2.4.8).

use crate::backoff::heartbeat_stale;
use anyhow::Result;
use linor_core::consts::{
    COUNTERS_FILE, COUNTER_FAIL_MODE, HEARTBEAT_FILE, LOGS_DIR, STATE_DIR, TMP_DIR,
};
use linor_core::state::read_json_opt;
use linor_core::time::now_ms;
use linor_win::netcfg::guard_dns_restore;
use linor_win::paths::data_dir;
use linor_win::service;
use serde_json::Value;
use std::path::Path;

pub fn run() -> Result<()> {
    let data = data_dir();
    let _guard = linor_core::logging::init(&data.join(LOGS_DIR), "launcher.log", false)?;
    // `None`: the program is being removed.
    match service::state()? {
        None => return Ok(()),
        Some("stopped") => {
            tracing::warn!("watchdog: the service is stopped, starting it");
            if let Err(e) = service::start() {
                tracing::error!("watchdog: {e}");
            }
        }
        Some(_) => {}
    }
    if fails_open(&data) && agent_is_dead(&data) {
        tracing::warn!("watchdog: the agent does not work, the internet is opened");
        guard_dns_restore(&data)?;
    }
    Ok(())
}

fn fails_open(data: &Path) -> bool {
    let file = data.join(STATE_DIR).join(COUNTERS_FILE);
    match read_json_opt::<Value>(&file) {
        Ok(counters) => counters.is_some_and(|c| c[COUNTER_FAIL_MODE] == "open"),
        Err(e) => {
            tracing::error!("{}: {e}", file.display());
            false
        }
    }
}

fn agent_is_dead(data: &Path) -> bool {
    let text = std::fs::read_to_string(data.join(TMP_DIR).join(HEARTBEAT_FILE));
    heartbeat_stale(text.ok().as_deref(), now_ms())
}
