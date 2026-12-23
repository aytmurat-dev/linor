//! Scheduled tasks.

use crate::error::{Result, WinError};
use crate::proc::{run_hidden, system_exe, CmdOutput};
use linor_core::consts::{TASK_MAINTENANCE, TASK_WATCHDOG, WATCHDOG_INTERVAL_MIN};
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

/// Creates or changes the weekly task that starts `<launcher> maintenance` as SYSTEM.
/// `weekday`: 1 (Monday) to 7 (Sunday).
pub fn set_maintenance(launcher: &Path, weekday: u8, hour: u8) -> Result<()> {
    const DAYS: [&str; 7] = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];
    let day = usize::from(weekday)
        .checked_sub(1)
        .and_then(|i| DAYS.get(i));
    let day = day.ok_or_else(|| WinError::Other(format!("weekday {weekday}")))?;
    schtasks(&[
        "/Create",
        "/TN",
        TASK_MAINTENANCE,
        "/SC",
        "WEEKLY",
        "/D",
        day,
        "/ST",
        &format!("{hour:02}:00"),
        "/RU",
        "SYSTEM",
        "/TR",
        &format!("\"{}\" maintenance", launcher.display()),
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
