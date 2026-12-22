//! Keyboard Filter: predefined key combinations, changed through WMI.

use crate::error::{Result, WinError};
use crate::proc::{ps_quote, run_powershell};
use serde::Deserialize;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(60);
const QUERY: &str =
    r"Get-WmiObject -Namespace root\standardcimv2\embedded -Class WEKF_PredefinedKey";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PredefinedKey {
    #[serde(rename = "Id")]
    pub id: String,
    #[serde(rename = "Enabled")]
    pub enabled: bool,
}

/// All predefined combinations. Fails when the Windows feature is off.
pub fn list() -> Result<Vec<PredefinedKey>> {
    let script = format!("ConvertTo-Json -Compress @({QUERY} | Select-Object Id, Enabled)");
    let out = run_powershell(&script, TIMEOUT)?;
    serde_json::from_str(out.stdout.trim()).map_err(|e| WinError::Other(format!("WEKF: {e}")))
}

fn set_script(ids: &[&str], enabled: bool) -> String {
    let ids: Vec<String> = ids.iter().map(|id| ps_quote(id)).collect();
    format!(
        "$on = ${enabled}\n\
         $keys = @({QUERY})\n\
         foreach ($id in @({})) {{\n\
           $key = $keys | Where-Object {{ $_.Id -eq $id }} | Select-Object -First 1\n\
           if (-not $key) {{ Write-Output $id; continue }}\n\
           if ([bool]$key.Enabled -ne $on) {{ $key.Enabled = $on; $key.Put() | Out-Null }}\n\
         }}",
        ids.join(", ")
    )
}

/// Turns several combinations on or off with one PowerShell start.
/// Returns the ids that this Windows version does not know.
pub fn set_many(ids: &[&str], enabled: bool) -> Result<Vec<String>> {
    let out = run_powershell(&set_script(ids, enabled), TIMEOUT)?;
    Ok(out
        .stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

pub fn set(id: &str, enabled: bool) -> Result<()> {
    match set_many(&[id], enabled)?.pop() {
        None => Ok(()),
        Some(id) => Err(WinError::Other(format!("unknown key combination {id}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_lists_every_id() {
        let s = set_script(&["Win+L", "Alt+Tab"], true);
        assert!(s.contains("$on = $true") && s.contains("@('Win+L', 'Alt+Tab')"));
        assert!(set_script(&["x"], false).contains("$on = $false"));
    }
}
