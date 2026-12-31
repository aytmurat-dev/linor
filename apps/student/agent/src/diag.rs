//! Logs and state of this computer for the support, so that nobody has to walk to it (H10-02).

use crate::app::{App, VERSION};
use crate::commands::{blocking, data, Reply};
use crate::state::state_file;
use linor_core::consts::{BUILD, COUNTERS_FILE, LOGS_DIR, SOFT_LOG_FILE};
use linor_core::diag::log_tail;
use linor_core::proto::DiagData;
use std::sync::Arc;

/// Together they fit into one JSON answer also when every byte is escaped.
const AGENT_LOG_BYTES: u64 = 128 << 10;
const SOFT_LOG_LINES: usize = 50;
const LAUNCHER_LOG_BYTES: u64 = 16 << 10;

pub async fn get(app: &Arc<App>) -> Reply {
    let here = app.clone();
    let answer = blocking(move || {
        let dir = here.cfg.data_dir.join(LOGS_DIR);
        let logs = [
            last_lines(&log_tail(&dir, SOFT_LOG_FILE, LAUNCHER_LOG_BYTES)),
            log_tail(&dir, "launcher.log", LAUNCHER_LOG_BYTES),
            log_tail(&dir, "agent.log", AGENT_LOG_BYTES),
        ];
        Ok::<_, String>(DiagData {
            summary: summary(&here),
            log: logs.join("\n"),
        })
    });
    data(&answer.await?)
}

/// The log of a failed installation is long, and its end tells why.
fn last_lines(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(SOFT_LOG_LINES)..].join("\n")
}

fn summary(app: &App) -> String {
    let counters = std::fs::read_to_string(state_file(&app.cfg.data_dir, COUNTERS_FILE));
    let free = app.platform.free_space(&app.cfg.data_dir);
    let mut lines = vec![
        ("agent", format!("{VERSION}, build {BUILD}")),
        ("windows", app.platform.windows_version()),
        ("policy", format!("{:?}", app.guard.serial())),
        ("problems", app.problems().join(", ")),
        // Also `fail_mode` and `bad_versions`.
        ("counters", counters.unwrap_or_default().replace('\n', " ")),
        ("disk_free_mb", format!("{:?}", free.map(|b| b >> 20))),
        ("freeze", format!("{:?}", app.freeze_status())),
    ];
    match app.platform.adapters() {
        Ok(list) => lines.extend(list.iter().map(|a| ("adapter", a.dns_text()))),
        Err(e) => lines.push(("adapters", e.to_string())),
    }
    lines
        .iter()
        .map(|(name, value)| format!("{name}: {value}\n"))
        .collect()
}
