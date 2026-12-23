//! Scheduled tasks.

use crate::error::Result;
use crate::proc::{run_hidden, system_exe, CmdOutput};
use linor_core::consts::{TASK_WATCHDOG, WATCHDOG_INTERVAL_MIN};
use std::path::Path;
use std::time::Duration;

fn schtasks(args: &[&str]) -> Result<CmdOutput> {
    run_hidden(&system_exe("schtasks.exe"), args, Duration::from_secs(30))
}

pub fn exists(name: &str) -> Result<bool> {
    Ok(schtasks(&["/Query", "/TN", name])?.code == 0)
}

/// Creates the task that starts `<launcher> watchdog` as SYSTEM every few minutes.
pub fn ensure_watchdog(launcher: &Path) -> Result<()> {
    if exists(TASK_WATCHDOG)? {
        return Ok(());
    }
    schtasks(&[
        "/Create",
        "/TN",
        TASK_WATCHDOG,
        "/SC",
        "MINUTE",
        "/MO",
        &WATCHDOG_INTERVAL_MIN.to_string(),
        "/RU",
        "SYSTEM",
        "/TR",
        &format!("\"{}\" watchdog", launcher.display()),
        "/F",
    ])?
    .check("schtasks.exe")?;
    Ok(())
}

/// A missing task is not an error.
pub fn delete(name: &str) -> Result<()> {
    if exists(name)? {
        schtasks(&["/Delete", "/TN", name, "/F"])?.check("schtasks.exe")?;
    }
    Ok(())
}
