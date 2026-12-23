//! Automatic updates of Windows, the Store, Chrome and Edge (3.5.6).

use crate::error::Result;
use crate::proc::{run_hidden, run_json, system_exe};
use crate::registry;
use linor_core::consts::{REG_NO_AUTO_UPDATE, REG_STORE, REG_STORE_DOWNLOAD, REG_WINDOWS_UPDATE};
use linor_core::updaters::{Change, UpdatePolicy, Updaters};
use serde::Deserialize;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(60);
const LIST: &str = r"
$tasks = @(Get-ScheduledTask |
  Where-Object { $_.TaskName -like 'GoogleUpdate*' -or $_.TaskName -like 'MicrosoftEdgeUpdate*' } |
  Select-Object @{n='path';e={$_.TaskPath}}, @{n='name';e={$_.TaskName}},
    @{n='enabled';e={[bool]$_.Settings.Enabled}})
$services = @(Get-ChildItem HKLM:\SYSTEM\CurrentControlSet\Services -ErrorAction SilentlyContinue |
  Where-Object { $_.PSChildName -match '^(gupdate|GoogleUpdater|edgeupdate)' } |
  Select-Object @{n='name';e={$_.PSChildName}}, @{n='start';e={[int]$_.GetValue('Start', 3)}},
    @{n='delayed';e={[int]$_.GetValue('DelayedAutostart', 0) -eq 1}})
ConvertTo-Json -Compress -Depth 4 @{ tasks = $tasks; services = $services }";

#[derive(Deserialize)]
struct Listed {
    tasks: Vec<linor_core::updaters::Task>,
    services: Vec<linor_core::updaters::Service>,
}

fn place(policy: UpdatePolicy) -> (&'static str, &'static str) {
    match policy {
        UpdatePolicy::Windows => (REG_WINDOWS_UPDATE, REG_NO_AUTO_UPDATE),
        UpdatePolicy::Store => (REG_STORE, REG_STORE_DOWNLOAD),
    }
}

pub fn read() -> Result<Updaters> {
    let value = |policy| {
        let (key, name) = place(policy);
        registry::get_dword(key, name)
    };
    let listed: Listed = run_json(LIST, TIMEOUT)?;
    Ok(Updaters {
        windows: value(UpdatePolicy::Windows)?,
        store: value(UpdatePolicy::Store)?,
        tasks: listed.tasks,
        services: listed.services,
    })
}

pub fn change(change: &Change) -> Result<()> {
    match change {
        Change::Policy(policy, value) => {
            let (key, name) = place(*policy);
            match value {
                Some(value) => registry::set_dword(key, name, *value),
                None => registry::delete_value(key, name),
            }
        }
        Change::Task {
            path,
            name,
            enabled,
        } => {
            let flag = if *enabled { "/ENABLE" } else { "/DISABLE" };
            let args = ["/Change", "/TN", &format!("{path}{name}"), flag];
            run_hidden(&system_exe("schtasks.exe"), &args, TIMEOUT)?.check("schtasks.exe")?;
            Ok(())
        }
        Change::Service {
            name,
            start,
            delayed,
        } => {
            let sc = |args: &[&str]| run_hidden(&system_exe("sc.exe"), args, TIMEOUT);
            let mode = match (start, delayed) {
                (2, true) => "delayed-auto",
                (2, false) => "auto",
                (4, _) => "disabled",
                _ => "demand",
            };
            if *start == 4 {
                // Fails when the service does not run.
                sc(&["stop", name])?;
            }
            sc(&["config", name, "start=", mode])?.check("sc.exe")?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updaters_are_listed() {
        if system_exe("wineboot.exe").exists() {
            eprintln!("skipped: Wine has no PowerShell");
            return;
        }
        let found = read().unwrap();
        eprintln!("{found:?}");
        assert!(found.services.iter().all(|s| s.start <= 4));
    }
}
