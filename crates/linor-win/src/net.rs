//! Network interfaces of this computer.

use crate::error::{Result, WinError};
use std::net::Ipv4Addr;
use windows::Win32::Foundation::{
    ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA, ERROR_SUCCESS, WIN32_ERROR,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    GET_ADAPTERS_ADDRESSES_FLAGS, IF_TYPE_IEEE80211, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{ADDRESS_FAMILY, AF_INET, SOCKADDR_IN};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ipv4Interface {
    pub addr: Ipv4Addr,
    /// Directed broadcast address of its network.
    pub broadcast: Ipv4Addr,
    pub prefix: u8,
    /// Speed of sending; 0: not known.
    pub link_mbps: u32,
    pub wireless: bool,
}

fn broadcast(addr: Ipv4Addr, prefix: u8) -> Ipv4Addr {
    let host_bits = u32::MAX.checked_shr(prefix.into()).unwrap_or(0);
    Ipv4Addr::from(u32::from(addr) | host_bits)
}

/// The system reports an unknown speed as the largest number.
fn mbps(bits_per_s: u64) -> u32 {
    if bits_per_s == u64::MAX {
        return 0;
    }
    u32::try_from(bits_per_s / 1_000_000).unwrap_or(u32::MAX)
}

/// Addresses of every interface that is up, without loopback.
pub fn ipv4_interfaces() -> Result<Vec<Ipv4Interface>> {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    // SAFETY: `read_adapters` passes the head of a valid list.
    read_adapters(AF_INET, flags, |head| unsafe { collect(head) })
}

/// Reads the adapter list and gives its head to `read`; the list ends with the call.
pub(crate) fn read_adapters<T>(
    family: ADDRESS_FAMILY,
    flags: GET_ADAPTERS_ADDRESSES_FLAGS,
    read: impl Fn(*const IP_ADAPTER_ADDRESSES_LH) -> Vec<T>,
) -> Result<Vec<T>> {
    let mut size = 16 * 1024u32;
    // The list can grow between two calls, so a few attempts are made.
    for _ in 0..4 {
        // `u64` elements give the alignment that the structures need.
        let mut buf = vec![0u64; size.div_ceil(8) as usize];
        let head = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `buf` holds at least `size` bytes.
        let code =
            unsafe { GetAdaptersAddresses(family.0.into(), flags, None, Some(head), &mut size) };
        match WIN32_ERROR(code) {
            ERROR_SUCCESS => return Ok(read(head)),
            ERROR_NO_DATA => return Ok(Vec::new()),
            ERROR_BUFFER_OVERFLOW => {}
            e => return Err(WinError::Other(format!("GetAdaptersAddresses: {}", e.0))),
        }
    }
    Err(WinError::Other(
        "GetAdaptersAddresses: list keeps growing".into(),
    ))
}

/// # Safety
/// `adapter` must be null or the head of a list filled by `GetAdaptersAddresses`.
unsafe fn collect(mut adapter: *const IP_ADAPTER_ADDRESSES_LH) -> Vec<Ipv4Interface> {
    let mut out = Vec::new();
    // SAFETY: the system links the entries with valid pointers and ends both lists with
    // null; the family is checked before the address is read as SOCKADDR_IN.
    unsafe {
        while let Some(a) = adapter.as_ref() {
            let mut unicast = a.FirstUnicastAddress;
            while let Some(u) = unicast.as_ref() {
                let sockaddr = u.Address.lpSockaddr;
                if a.OperStatus == IfOperStatusUp
                    && !sockaddr.is_null()
                    && (*sockaddr).sa_family == AF_INET
                {
                    let raw = (*sockaddr.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr;
                    let addr = Ipv4Addr::from(raw.to_ne_bytes());
                    if !addr.is_loopback() {
                        out.push(Ipv4Interface {
                            addr,
                            broadcast: broadcast(addr, u.OnLinkPrefixLength),
                            prefix: u.OnLinkPrefixLength,
                            link_mbps: mbps(a.TransmitLinkSpeed),
                            wireless: a.IfType == IF_TYPE_IEEE80211,
                        });
                    }
                }
                unicast = u.Next;
            }
            adapter = a.Next;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcast_address() {
        let ip = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        assert_eq!(broadcast(ip("192.168.1.20"), 24), ip("192.168.1.255"));
        assert_eq!(broadcast(ip("10.1.5.20"), 22), ip("10.1.7.255"));
        assert_eq!(broadcast(ip("10.0.0.1"), 32), ip("10.0.0.1"));
        assert_eq!(broadcast(ip("10.0.0.1"), 0), ip("255.255.255.255"));
    }

    #[test]
    fn link_speed() {
        assert_eq!(mbps(1_000_000_000), 1000);
        assert_eq!(mbps(54_500_000), 54);
        assert_eq!(mbps(u64::MAX), 0);
    }

    #[test]
    fn interfaces_are_listed() {
        for i in ipv4_interfaces().unwrap() {
            assert!(!i.addr.is_loopback());
        }
    }
}
