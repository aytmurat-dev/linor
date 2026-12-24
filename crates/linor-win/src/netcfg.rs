//! DNS servers of the network adapters (2.4).

use crate::error::Result;
use crate::net::read_adapters;
use crate::proc::{ps_quote, run_powershell};
use crate::registry;
use linor_core::consts::{STATE_DIR, UPSTREAM_DNS_FILE};
use linor_core::dnscfg::{uses_proxy, Adapter, SavedAdapter, SavedDns};
use linor_core::state::read_json_opt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
    IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS,
};

const TIMEOUT: Duration = Duration::from_secs(60);
const TCPIP: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces";
const TCPIP6: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters\Interfaces";
/// Set by hand; empty means automatic.
const NAME_SERVER: &str = "NameServer";
/// Offered by DHCP.
const DHCP_NAME_SERVER: &str = "DhcpNameServer";
/// What an adapter gets while the proxy works.
pub const PROXY: [IpAddr; 2] = [
    IpAddr::V4(Ipv4Addr::LOCALHOST),
    IpAddr::V6(Ipv6Addr::LOCALHOST),
];

/// Addresses separated by spaces or commas.
fn parse_list<T: FromStr>(text: &str) -> Vec<T> {
    text.split([' ', ',', ';'])
        .filter_map(|ip| ip.trim().parse().ok())
        .collect()
}

fn servers<T: FromStr>(root: &str, guid: &str, value: &str) -> Vec<T> {
    let text = registry::get_string(&format!(r"{root}\{guid}"), value).unwrap_or_else(|e| {
        tracing::error!("{value} of {guid}: {e}");
        None
    });
    parse_list(&text.unwrap_or_default())
}

/// Every adapter except loopback.
pub fn adapters() -> Result<Vec<Adapter>> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    // SAFETY: `read_adapters` passes the head of a valid list.
    let mut list = read_adapters(AF_UNSPEC, flags, |head| unsafe { collect(head) })?;
    for adapter in &mut list {
        adapter.dhcp_dns = dhcp_dns(&adapter.guid);
        adapter.static_v4 = servers(TCPIP, &adapter.guid, NAME_SERVER);
        adapter.static_v6 = servers(TCPIP6, &adapter.guid, NAME_SERVER);
    }
    Ok(list)
}

/// Servers from DHCP. The value stays there while other servers are set by hand.
pub fn dhcp_dns(guid: &str) -> Vec<IpAddr> {
    servers(TCPIP, guid, DHCP_NAME_SERVER)
}

/// # Safety
/// `adapter` must be null or the head of a list filled by `GetAdaptersAddresses`.
unsafe fn collect(mut adapter: *const IP_ADAPTER_ADDRESSES_LH) -> Vec<Adapter> {
    let mut out = Vec::new();
    // SAFETY: the system links the entries with valid pointers, ends every list with null and
    // the strings with zero.
    unsafe {
        while let Some(a) = adapter.as_ref() {
            adapter = a.Next;
            if a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let v4_index = a.Anonymous1.Anonymous.IfIndex;
            let mut item = Adapter {
                index: if v4_index == 0 {
                    a.Ipv6IfIndex
                } else {
                    v4_index
                },
                guid: a.AdapterName.to_string().unwrap_or_default(),
                name: a.FriendlyName.to_string().unwrap_or_default(),
                up: a.OperStatus == IfOperStatusUp,
                ..Adapter::default()
            };
            let mut dns = a.FirstDnsServerAddress;
            while let Some(d) = dns.as_ref() {
                match ip_of(&d.Address) {
                    Some(IpAddr::V4(ip)) => item.dns_v4.push(ip),
                    Some(IpAddr::V6(ip)) => item.dns_v6.push(ip),
                    None => {}
                }
                dns = d.Next;
            }
            let mut gateway = a.FirstGatewayAddress;
            while let Some(g) = gateway.as_ref() {
                if let Some(IpAddr::V4(ip)) = ip_of(&g.Address) {
                    item.gateway_v4.push(ip);
                }
                gateway = g.Next;
            }
            out.push(item);
        }
    }
    out
}

/// # Safety
/// The socket address must be null or valid for its family.
unsafe fn ip_of(address: &SOCKET_ADDRESS) -> Option<IpAddr> {
    let raw = address.lpSockaddr;
    if raw.is_null() {
        return None;
    }
    // SAFETY: the family says which structure the pointer leads to.
    unsafe {
        match (*raw).sa_family {
            AF_INET => {
                let addr = (*raw.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr;
                Some(Ipv4Addr::from(addr.to_ne_bytes()).into())
            }
            AF_INET6 => {
                let addr = (*raw.cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte;
                Some(Ipv6Addr::from(addr).into())
            }
            _ => None,
        }
    }
}

fn set_script(index: u32, servers: &[IpAddr]) -> String {
    let list: Vec<String> = servers.iter().map(|ip| ps_quote(&ip.to_string())).collect();
    let list = list.join(",");
    format!("Set-DnsClientServerAddress -InterfaceIndex {index} -ServerAddresses @({list})")
}

pub fn set_dns(index: u32, servers: &[IpAddr]) -> Result<()> {
    run_powershell(&set_script(index, servers), TIMEOUT).map(drop)
}

/// Gives every adapter that uses the proxy its original servers back (2.4.6). Every adapter is
/// tried; the last error is returned.
pub fn guard_dns_restore(data_dir: &Path) -> Result<()> {
    let file = data_dir.join(STATE_DIR).join(UPSTREAM_DNS_FILE);
    let saved = read_json_opt::<SavedDns>(&file).unwrap_or_else(|e| {
        // Without the file every adapter goes back to DHCP.
        tracing::error!("{}: {e}", file.display());
        None
    });
    let saved = saved.unwrap_or_default();
    let present = adapters()?;
    let mut result = Ok(());
    let mut keep_error = |done: Result<()>, name: &str| {
        if let Err(e) = done {
            tracing::error!("DNS of {name}: {e}");
            result = Err(e);
        }
    };
    for adapter in &present {
        let original = saved.adapters.get(&adapter.guid);
        // Left without its servers by an attempt that did not end.
        let lost = original.is_some_and(|o| !o.was_dhcp)
            && adapter.static_v4.is_empty()
            && adapter.static_v6.is_empty()
            && adapter.dhcp_dns.is_empty();
        if uses_proxy(adapter) || lost {
            keep_error(restore(adapter.index, original), &adapter.name);
        }
    }
    // An adapter that is not plugged in now has only its registry values.
    for (guid, original) in &saved.adapters {
        if !present.iter().any(|a| a.guid == *guid) {
            keep_error(restore_absent(guid, original), guid);
        }
    }
    result
}

fn restore(index: u32, original: Option<&SavedAdapter>) -> Result<()> {
    // Back to DHCP, also before static servers: they may cover only one of the two protocols.
    let mut script =
        format!("Set-DnsClientServerAddress -InterfaceIndex {index} -ResetServerAddresses");
    let servers: Vec<IpAddr> = original
        .into_iter()
        .flat_map(|o| {
            let v4 = o.static_v4.iter().copied().map(IpAddr::from);
            v4.chain(o.static_v6.iter().copied().map(IpAddr::from))
        })
        .collect();
    if !servers.is_empty() {
        script += "\n";
        script += &set_script(index, &servers);
    }
    run_powershell(&script, TIMEOUT).map(drop)
}

fn restore_absent(guid: &str, original: &SavedAdapter) -> Result<()> {
    fn join<T: ToString>(list: &[T]) -> String {
        let list: Vec<String> = list.iter().map(ToString::to_string).collect();
        list.join(",")
    }
    let values = [
        (TCPIP, PROXY[0], join(&original.static_v4)),
        (TCPIP6, PROXY[1], join(&original.static_v6)),
    ];
    for (root, proxy, value) in values {
        if servers::<IpAddr>(root, guid, NAME_SERVER).contains(&proxy) {
            registry::set_string(&format!(r"{root}\{guid}"), NAME_SERVER, &value)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_lists() {
        assert_eq!(
            parse_list::<Ipv4Addr>("10.0.0.1 10.0.0.2"),
            [Ipv4Addr::new(10, 0, 0, 1), Ipv4Addr::new(10, 0, 0, 2)]
        );
        assert_eq!(parse_list::<IpAddr>("::1,8.8.8.8, x").len(), 2);
        assert!(parse_list::<IpAddr>("").is_empty());
    }

    #[test]
    fn adapters_are_listed() {
        for a in adapters().unwrap() {
            assert!(a.guid.starts_with('{') && a.guid.ends_with('}'), "{a:?}");
            assert!(a.index != 0, "{a:?}");
        }
    }
}
