//! Windows Firewall rules, managed with the built-in PowerShell cmdlets.

use crate::error::Result;
use crate::proc::{ps_quote, run_powershell};
use linor_core::consts::{
    FW_DISCOVERY, FW_LAN, FW_NET, LAN_RANGES, PORT_DISCOVERY, PORT_LAN, PORT_NET, REG_KEY,
    REG_LAN_RANGES,
};
use linor_core::hardening::BlockRule;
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

fn allow(name: &str, port: u16, remote: &str) -> String {
    let name = ps_quote(name);
    format!(
        "$p = @{{ Direction='Inbound'; Action='Allow'; Protocol='UDP'; LocalPort={port}; \
         RemoteAddress={remote}; Profile='Any'; Enabled='True' }}\n\
         if (Get-NetFirewallRule -Name {name} -ErrorAction SilentlyContinue) \
         {{ Set-NetFirewallRule -Name {name} @p }} \
         else {{ New-NetFirewallRule -Name {name} -DisplayName {name} @p | Out-Null }}\n"
    )
}

fn script(ranges: &[String]) -> String {
    let remote: Vec<String> = ranges.iter().map(|r| ps_quote(r)).collect();
    let mut out = format!("$remote = @({})\n", remote.join(", "));
    for (name, port) in [(FW_LAN, PORT_LAN), (FW_DISCOVERY, PORT_DISCOVERY)] {
        out.push_str(&allow(name, port, "$remote"));
    }
    out
}

/// Creates or repairs the inbound rules for the LAN and discovery ports.
pub fn ensure_lan_rules() -> Result<()> {
    run_powershell(&script(&lan_ranges()), TIMEOUT).map(|_| ())
}

/// The rule of the internet endpoint exists only while the room has a relay (6.2.3).
pub fn ensure_net_rule(wanted: bool) -> Result<()> {
    if wanted {
        run_powershell(&allow(FW_NET, PORT_NET, "'Any'"), TIMEOUT).map(|_| ())
    } else {
        remove_rules(&[FW_NET])
    }
}

fn block_script(rules: &[BlockRule]) -> String {
    let mut out = String::new();
    for rule in rules {
        let name = ps_quote(rule.name);
        let local: Vec<String> = rule.local_ports.iter().map(|p| ps_quote(p)).collect();
        let local = if local.is_empty() {
            "'Any'".into()
        } else {
            local.join(", ")
        };
        out.push_str(&format!(
            "$p = @{{ Direction='Outbound'; Action='Block'; Protocol='{}'; RemotePort={}; \
             LocalPort=@({local}); Profile='Any'; Enabled='True' }}\n\
             if (Get-NetFirewallRule -Name {name} -ErrorAction SilentlyContinue) \
             {{ Set-NetFirewallRule -Name {name} @p }} \
             else {{ New-NetFirewallRule -Name {name} -DisplayName {name} @p | Out-Null }}\n",
            rule.protocol, rule.remote_port
        ));
    }
    out
}

/// Creates or repairs the blocking rules and deletes the others of `known` (5.7).
pub fn ensure_block_rules(rules: &[BlockRule], known: &[&str]) -> Result<()> {
    let wanted = |name: &&&str| rules.iter().any(|r| r.name == **name);
    let old: Vec<&str> = known.iter().filter(|n| !wanted(n)).copied().collect();
    if !rules.is_empty() {
        run_powershell(&block_script(rules), TIMEOUT)?;
    }
    if !old.is_empty() {
        remove_rules(&old)?;
    }
    Ok(())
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
    use linor_core::hardening::desired_block_rules;

    #[test]
    fn script_has_both_rules() {
        let s = script(&["10.0.0.0/8".into(), "fe80::/10".into()]);
        assert!(s.contains("@('10.0.0.0/8', 'fe80::/10')"));
        assert!(s.contains("'Linor LAN'") && s.contains("LocalPort=47801"));
        assert!(s.contains("'Linor Discovery'") && s.contains("LocalPort=47802"));
    }

    #[test]
    fn blocking_rules() {
        let s = block_script(&desired_block_rules(true, true));
        assert_eq!(s.matches("New-NetFirewallRule").count(), 4);
        assert!(s.contains("Protocol='UDP'; RemotePort=853; LocalPort=@('Any')"));
        assert!(s.contains("RemotePort=53; LocalPort=@('1-52999', '53016-65535')"));
    }

    #[test]
    fn only_missing_rules_are_ignored() {
        let s = remove_script(&["Linor LAN", "Linor DoT"]);
        assert!(s.contains("@('Linor LAN', 'Linor DoT')"));
        assert!(!s.contains("SilentlyContinue"));
        assert!(s.contains("-ne 'ObjectNotFound'") && s.contains("throw $failed"));
    }
}
