//! Windows Firewall rules, managed with the built-in PowerShell cmdlets.

use crate::error::Result;
use crate::proc::{ps_quote, run_powershell};
use linor_core::consts::{
    FW_DISCOVERY, FW_LAN, LAN_RANGES, PORT_DISCOVERY, PORT_LAN, REG_KEY, REG_LAN_RANGES,
};
use linor_core::net::valid_cidr;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(120);

/// Built-in private networks and the extra ones from the registry (1.7.3).
pub fn lan_ranges() -> Vec<String> {
    let extra = crate::registry::get_multi_string(REG_KEY, REG_LAN_RANGES).unwrap_or_else(|e| {
        tracing::error!("{REG_LAN_RANGES}: {e}");
        Vec::new()
    });
    LAN_RANGES
        .iter()
        .map(|r| (*r).to_owned())
        .chain(extra.into_iter().filter(|r| valid_cidr(r)))
        .collect()
}

fn script(ranges: &[String]) -> String {
    let remote: Vec<String> = ranges.iter().map(|r| ps_quote(r)).collect();
    let mut out = format!("$remote = @({})\n", remote.join(", "));
    for (name, port) in [(FW_LAN, PORT_LAN), (FW_DISCOVERY, PORT_DISCOVERY)] {
        let name = ps_quote(name);
        out.push_str(&format!(
            "$p = @{{ Direction='Inbound'; Action='Allow'; Protocol='UDP'; LocalPort={port}; \
             RemoteAddress=$remote; Profile='Any'; Enabled='True' }}\n\
             if (Get-NetFirewallRule -Name {name} -ErrorAction SilentlyContinue) \
             {{ Set-NetFirewallRule -Name {name} @p }} \
             else {{ New-NetFirewallRule -Name {name} -DisplayName {name} @p | Out-Null }}\n"
        ));
    }
    out
}

/// Creates or repairs the inbound rules for the LAN and discovery ports.
pub fn ensure_lan_rules() -> Result<()> {
    run_powershell(&script(&lan_ranges()), TIMEOUT).map(|_| ())
}

/// One failed rule does not keep the others; the failure is reported at the end.
fn remove_script(names: &[&str]) -> String {
    let names: Vec<String> = names.iter().map(|n| ps_quote(n)).collect();
    format!(
        "$failed = $null\n\
         foreach ($n in @({})) {{\n\
           try {{ Remove-NetFirewallRule -Name $n -ErrorAction Stop }}\n\
           catch {{ if ($_.CategoryInfo.Category -ne 'ObjectNotFound') {{ $failed = $_ }} }}\n\
         }}\n\
         if ($failed) {{ throw $failed }}",
        names.join(", ")
    )
}

/// Deletes rules by name; missing rules are not an error.
pub fn remove_rules(names: &[&str]) -> Result<()> {
    run_powershell(&remove_script(names), TIMEOUT).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_has_both_rules() {
        let s = script(&["10.0.0.0/8".into(), "fe80::/10".into()]);
        assert!(s.contains("@('10.0.0.0/8', 'fe80::/10')"));
        assert!(s.contains("'Linor LAN'") && s.contains("LocalPort=47801"));
        assert!(s.contains("'Linor Discovery'") && s.contains("LocalPort=47802"));
    }

    #[test]
    fn only_missing_rules_are_ignored() {
        let s = remove_script(&["Linor LAN", "Linor DoT"]);
        assert!(s.contains("@('Linor LAN', 'Linor DoT')"));
        assert!(!s.contains("SilentlyContinue"));
        assert!(s.contains("-ne 'ObjectNotFound'") && s.contains("throw $failed"));
    }
}
