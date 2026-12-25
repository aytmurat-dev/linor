//! Windows Firewall rules, managed with the built-in PowerShell cmdlets.

use crate::error::Result;
use crate::proc::{ps_quote, run_powershell};
use linor_core::consts::{
    FW_BLOCK_DNS, FW_BLOCK_DOT, FW_DISCOVERY, FW_LAN, FW_NET, LAN_RANGES, PORT_DISCOVERY, PORT_LAN,
    PORT_NET, REG_KEY, REG_LAN_RANGES,
};
use linor_core::hardening::BlockRule;
use linor_core::net::valid_cidr;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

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

/// Creates the rule or gives it the right values. `$p` holds them.
fn put(name: &str) -> String {
    let name = ps_quote(name);
    format!(
        "if (Get-NetFirewallRule -Name {name} -ErrorAction SilentlyContinue) \
         {{ Set-NetFirewallRule -Name {name} @p }} \
         else {{ New-NetFirewallRule -Name {name} -DisplayName {name} @p | Out-Null }}"
    )
}

/// Only the agent may use the port: another program that takes it gets nothing (V04S-07).
fn allow(name: &str, port: u16, remote: &str, agent: &str) -> String {
    format!(
        "$p = @{{ Direction='Inbound'; Action='Allow'; Protocol='UDP'; LocalPort={port}; \
         RemoteAddress={remote}; Program={agent}; Profile='Any'; Enabled='True' }}\n{}",
        put(name)
    )
}

fn block(rule: &BlockRule) -> String {
    // IU: the people who work at the computer, not the services.
    let who = if rule.people_only {
        "D:(A;;CC;;;IU)"
    } else {
        "Any"
    };
    format!(
        "$p = @{{ Direction='Outbound'; Action='Block'; Protocol='{}'; RemotePort={}; \
         LocalPort='Any'; LocalUser='{who}'; Profile='Any'; Enabled='True' }}\n{}",
        rule.protocol,
        rule.remote_port,
        put(rule.name)
    )
}

/// One failed step does not keep the others; the failure is reported at the end.
fn script(steps: &[String]) -> String {
    let steps: String = steps
        .iter()
        .map(|step| format!("try {{ {step} }} catch {{ $failed = $_ }}\n"))
        .collect();
    format!("$failed = $null\n{steps}if ($failed) {{ throw $failed }}")
}

/// What the firewall has to hold for a student computer.
pub struct Rules<'a> {
    /// Program that receives the connections.
    pub agent: &'a Path,
    /// The rule of the internet endpoint exists only while the room has a relay (6.2.3).
    pub net: bool,
    pub block: &'a [BlockRule],
}

/// `ranges`: networks that may reach the ports of the local network.
fn rules_script(rules: &Rules, ranges: &[String]) -> String {
    let agent = ps_quote(&rules.agent.display().to_string());
    let remote: Vec<String> = ranges.iter().map(|r| ps_quote(r)).collect();
    let remote = format!("@({})", remote.join(", "));
    let mut steps = vec![
        allow(FW_LAN, PORT_LAN, &remote, &agent),
        allow(FW_DISCOVERY, PORT_DISCOVERY, &remote, &agent),
    ];
    if rules.net {
        steps.push(allow(FW_NET, PORT_NET, "'Any'", &agent));
    }
    steps.extend(rules.block.iter().map(block));
    let known = [&FW_BLOCK_DOT[..], &FW_BLOCK_DNS[..]].concat();
    let mut old: Vec<&str> = known;
    old.retain(|name| !rules.block.iter().any(|r| r.name == *name));
    if !rules.net {
        old.push(FW_NET);
    }
    steps.push(remove_script(&old));
    script(&steps)
}

/// The cmdlets take seconds of a slow computer, and only an administrator can change a rule.
const CHECK_EVERY: Duration = Duration::from_secs(3600);
static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// Creates or repairs the rules and deletes the other ones of Linor. The same rules are looked
/// at again only after an hour (V04C-09).
pub fn ensure_rules(rules: &Rules) -> Result<()> {
    let script = rules_script(rules, &lan_ranges());
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if last
        .as_ref()
        .is_some_and(|(text, at)| *text == script && at.elapsed() < CHECK_EVERY)
    {
        return Ok(());
    }
    *last = None;
    run_powershell(&script, TIMEOUT)?;
    *last = Some((script, Instant::now()));
    Ok(())
}

/// One failed rule does not keep the others; the failure is reported at the end.
fn remove_script(names: &[&str]) -> String {
    let names: Vec<String> = names.iter().map(|n| ps_quote(n)).collect();
    format!(
        "$left = $null\n\
         foreach ($n in @({})) {{\n\
           try {{ Remove-NetFirewallRule -Name $n -ErrorAction Stop }}\n\
           catch {{ if ($_.CategoryInfo.Category -ne 'ObjectNotFound') {{ $left = $_ }} }}\n\
         }}\n\
         if ($left) {{ throw $left }}",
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

    fn text(net: bool, policy: bool) -> String {
        let rules = Rules {
            agent: Path::new(r"C:\bin\linor-agent.exe"),
            net,
            block: &desired_block_rules(policy, true),
        };
        rules_script(&rules, &["10.0.0.0/8".into(), "fe80::/10".into()])
    }

    #[test]
    fn inbound_rules() {
        let s = text(true, false);
        assert_eq!(
            s.matches("RemoteAddress=@('10.0.0.0/8', 'fe80::/10')")
                .count(),
            2
        );
        assert_eq!(s.matches(r"Program='C:\bin\linor-agent.exe'").count(), 3);
        for (name, port) in [("LAN", 47801), ("Discovery", 47802), ("Net", 47800)] {
            assert!(
                s.contains(&format!("New-NetFirewallRule -Name 'Linor {name}'")),
                "{s}"
            );
            assert!(s.contains(&format!("LocalPort={port};")));
        }
        // The rules that are not wanted go away.
        assert!(s.contains("foreach ($n in @('Linor Block DoT TCP'"), "{s}");
        assert!(text(false, true).contains("foreach ($n in @('Linor Net'))"));
    }

    #[test]
    fn blocking_rules() {
        let s = text(false, true);
        assert_eq!(s.matches("Direction='Outbound'").count(), 4);
        assert!(s.contains("Protocol='UDP'; RemotePort=853; LocalPort='Any'; LocalUser='Any'"));
        assert!(s.contains("RemotePort=53; LocalPort='Any'; LocalUser='D:(A;;CC;;;IU)'"));
    }

    #[test]
    fn only_missing_rules_are_ignored() {
        let s = remove_script(&["Linor LAN", "Linor DoT"]);
        assert!(s.contains("@('Linor LAN', 'Linor DoT')"));
        assert!(!s.contains("SilentlyContinue"));
        assert!(s.contains("-ne 'ObjectNotFound'") && s.contains("throw $left"));
    }
}
