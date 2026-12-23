//! DNS settings of the network adapters: what to replace, what to remember and which servers
//! to ask (2.4). Pure functions; Windows itself is in `linor-win`.

use crate::consts::{DNS_FALLBACK, MAX_UPSTREAMS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Adapter {
    pub index: u32,
    /// With braces, as in the registry.
    pub guid: String,
    pub name: String,
    pub up: bool,
    /// Servers in use now.
    pub dns_v4: Vec<Ipv4Addr>,
    pub dns_v6: Vec<Ipv6Addr>,
    pub gateway_v4: Vec<Ipv4Addr>,
    /// Servers offered by DHCP, also while other ones are set.
    pub dhcp_dns: Vec<IpAddr>,
    /// Servers set by hand.
    pub static_v4: Vec<Ipv4Addr>,
    pub static_v6: Vec<Ipv6Addr>,
}

/// Original setting of one adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAdapter {
    #[serde(default)]
    pub static_v4: Vec<Ipv4Addr>,
    #[serde(default)]
    pub static_v6: Vec<Ipv6Addr>,
    pub was_dhcp: bool,
}

/// Contents of `state\upstream_dns.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDns {
    pub adapters: BTreeMap<String, SavedAdapter>,
    pub saved_ms: i64,
}

impl SavedDns {
    /// Remembers the original setting once. Returns true when something was added.
    pub fn remember(&mut self, adapter: &Adapter, now_ms: i64) -> bool {
        if self.adapters.contains_key(&adapter.guid) {
            return false;
        }
        let static_v4 = without_loopback(&adapter.static_v4, Ipv4Addr::is_loopback);
        let static_v6 = without_loopback(&adapter.static_v6, Ipv6Addr::is_loopback);
        let saved = SavedAdapter {
            was_dhcp: static_v4.is_empty() && static_v6.is_empty(),
            static_v4,
            static_v6,
        };
        self.adapters.insert(adapter.guid.clone(), saved);
        self.saved_ms = now_ms;
        true
    }
}

fn without_loopback<T: Copy>(list: &[T], loopback: impl Fn(&T) -> bool) -> Vec<T> {
    list.iter().copied().filter(|ip| !loopback(ip)).collect()
}

/// The adapter still asks a server other than the proxy. A protocol without servers (IPv6 is
/// often off) needs nothing.
pub fn needs_proxy(adapter: &Adapter) -> bool {
    adapter.up
        && (adapter.dns_v4.iter().any(|ip| *ip != Ipv4Addr::LOCALHOST)
            || adapter.dns_v6.iter().any(|ip| *ip != Ipv6Addr::LOCALHOST))
}

/// The servers were set by hand to this computer: only the proxy does that.
pub fn uses_proxy(adapter: &Adapter) -> bool {
    adapter.static_v4.contains(&Ipv4Addr::LOCALHOST)
        || adapter.static_v6.contains(&Ipv6Addr::LOCALHOST)
}

/// `fec0:0:0:ffff::1` and its neighbours are placeholders of Windows, not real servers.
fn usable(ip: &IpAddr) -> bool {
    let placeholder = matches!(ip, IpAddr::V6(v6) if v6.segments()[0] & 0xFFC0 == 0xFEC0);
    !ip.is_loopback() && !ip.is_unspecified() && !placeholder
}

/// Servers for the proxy, best first (2.4.5). `configured` is `guard.upstream`.
pub fn upstream_servers(
    configured: &[String],
    adapters: &[Adapter],
    saved: &SavedDns,
) -> Vec<IpAddr> {
    let configured = select(configured.iter().filter_map(|ip| ip.parse().ok()));
    if !configured.is_empty() {
        return configured;
    }
    let active = || adapters.iter().filter(|a| a.up);
    let dhcp = active().flat_map(|a| a.dhcp_dns.iter().copied());
    let set_by_hand = active()
        .filter_map(|a| saved.adapters.get(&a.guid))
        .flat_map(|s| {
            let v4 = s.static_v4.iter().copied().map(IpAddr::from);
            v4.chain(s.static_v6.iter().copied().map(IpAddr::from))
        });
    let gateways = active().flat_map(|a| a.gateway_v4.iter().copied().map(IpAddr::from));
    let found = select(dhcp.chain(set_by_hand).chain(gateways));
    if !found.is_empty() {
        return found;
    }
    select(DNS_FALLBACK.iter().filter_map(|ip| ip.parse().ok()))
}

fn select(candidates: impl Iterator<Item = IpAddr>) -> Vec<IpAddr> {
    let mut out = Vec::new();
    for ip in candidates.filter(usable) {
        if !out.contains(&ip) {
            out.push(ip);
        }
    }
    out.truncate(MAX_UPSTREAMS);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ips<T: std::str::FromStr>(list: &[&str]) -> Vec<T>
    where
        T::Err: std::fmt::Debug,
    {
        list.iter().map(|ip| ip.parse().unwrap()).collect()
    }

    fn adapter(guid: &str, dhcp: &[&str], gateway: &[&str]) -> Adapter {
        Adapter {
            guid: guid.into(),
            up: true,
            dhcp_dns: ips(dhcp),
            gateway_v4: ips(gateway),
            ..Adapter::default()
        }
    }

    fn saved(guid: &str, v4: &[&str], v6: &[&str]) -> SavedDns {
        let entry = SavedAdapter {
            static_v4: ips(v4),
            static_v6: ips(v6),
            was_dhcp: false,
        };
        SavedDns {
            adapters: [(guid.to_owned(), entry)].into(),
            saved_ms: 1,
        }
    }

    #[test]
    fn upstream_list() {
        let none = SavedDns::default();
        let check = |configured: &[&str], adapters: &[Adapter], saved: &SavedDns, want: &[&str]| {
            let configured: Vec<String> = configured.iter().map(|s| (*s).into()).collect();
            let got = upstream_servers(&configured, adapters, saved);
            assert_eq!(got, ips::<IpAddr>(want));
        };
        let lan = adapter("{a}", &["10.0.0.2", "10.0.0.3"], &["10.0.0.1"]);
        let usb = adapter("{b}", &["192.168.42.129"], &["192.168.42.129"]);
        let down = Adapter {
            up: false,
            ..lan.clone()
        };
        // The policy wins over everything.
        check(
            &["9.9.9.9"],
            std::slice::from_ref(&lan),
            &none,
            &["9.9.9.9"],
        );
        // DHCP, then the gateway.
        check(
            &[],
            std::slice::from_ref(&lan),
            &none,
            &["10.0.0.2", "10.0.0.3", "10.0.0.1"],
        );
        // DHCP of every adapter comes before the gateways; no duplicates; four at most.
        check(
            &[],
            &[lan.clone(), usb.clone()],
            &none,
            &["10.0.0.2", "10.0.0.3", "192.168.42.129", "10.0.0.1"],
        );
        let many = adapter(
            "{c}",
            &["1.0.0.1", "1.0.0.2", "1.0.0.3", "1.0.0.4", "1.0.0.5"],
            &[],
        );
        check(
            &[],
            &[many],
            &none,
            &["1.0.0.1", "1.0.0.2", "1.0.0.3", "1.0.0.4"],
        );
        // Servers set by hand before Linor, only of active adapters.
        let by_hand = saved("{d}", &["127.0.0.1", "8.8.4.4"], &["2001:db8::1"]);
        let manual = adapter("{d}", &[], &["10.0.0.1"]);
        check(
            &[],
            &[manual],
            &by_hand,
            &["8.8.4.4", "2001:db8::1", "10.0.0.1"],
        );
        check(&[], &[usb], &by_hand, &["192.168.42.129"]);
        // Nothing usable.
        check(&[], &[down], &none, &["1.1.1.1", "8.8.8.8"]);
        check(&[], &[], &none, &["1.1.1.1", "8.8.8.8"]);
        let looped = adapter(
            "{e}",
            &["127.0.0.1", "::1", "0.0.0.0", "fec0:0:0:ffff::1"],
            &[],
        );
        check(
            &[],
            std::slice::from_ref(&looped),
            &none,
            &["1.1.1.1", "8.8.8.8"],
        );
        check(
            &["127.0.0.1"],
            &[lan],
            &none,
            &["10.0.0.2", "10.0.0.3", "10.0.0.1"],
        );
    }

    #[test]
    fn adapters_to_replace() {
        let with = |v4: &[&str], v6: &[&str]| Adapter {
            up: true,
            dns_v4: ips(v4),
            dns_v6: ips(v6),
            ..Adapter::default()
        };
        assert!(needs_proxy(&with(&["10.0.0.1"], &[])));
        assert!(needs_proxy(&with(&["127.0.0.1", "8.8.8.8"], &["::1"])));
        assert!(needs_proxy(&with(&["127.0.0.1"], &["fec0:0:0:ffff::1"])));
        assert!(needs_proxy(&with(&["127.0.0.2"], &[])));
        assert!(!needs_proxy(&with(&["127.0.0.1"], &["::1"])));
        assert!(!needs_proxy(&with(&["127.0.0.1"], &[])));
        assert!(!needs_proxy(&with(&[], &[])));
        let down = Adapter {
            up: false,
            ..with(&["10.0.0.1"], &[])
        };
        assert!(!needs_proxy(&down));
    }

    #[test]
    fn the_original_setting_is_saved_once() {
        let mut file = SavedDns::default();
        let mut a = adapter("{a}", &["10.0.0.2"], &[]);
        assert!(file.remember(&a, 5));
        assert!(file.adapters["{a}"].was_dhcp);
        a.static_v4 = ips(&["8.8.8.8"]);
        assert!(!file.remember(&a, 6));
        assert_eq!((file.adapters["{a}"].was_dhcp, file.saved_ms), (true, 5));

        let mut b = adapter("{b}", &[], &[]);
        b.static_v4 = ips(&["127.0.0.1", "8.8.8.8"]);
        b.static_v6 = ips(&["::1"]);
        assert!(uses_proxy(&b) && !uses_proxy(&a));
        assert!(file.remember(&b, 7));
        let json = serde_json::to_value(&file).unwrap();
        assert_eq!(
            json["adapters"]["{b}"],
            serde_json::json!({"static_v4": ["8.8.8.8"], "static_v6": [], "was_dhcp": false})
        );
    }
}
