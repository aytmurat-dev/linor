//! Address ranges entered by people.

use std::net::IpAddr;

/// `address/prefix` with a prefix that fits the address family.
pub fn valid_cidr(text: &str) -> bool {
    let Some((addr, prefix)) = text.split_once('/') else {
        return false;
    };
    let (Ok(addr), Ok(bits)) = (addr.parse::<IpAddr>(), prefix.parse::<u8>()) else {
        return false;
    };
    prefix.bytes().all(|b| b.is_ascii_digit()) && bits <= if addr.is_ipv4() { 32 } else { 128 }
}

/// Host name inside `https://host:port/path`, in lower case.
pub fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#', ':']).next()?;
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_of_urls() {
        for (url, host) in [
            ("https://Relay.maktab.uz", Some("relay.maktab.uz")),
            ("https://relay.maktab.uz.:8443/a?b", Some("relay.maktab.uz")),
            ("relay.maktab.uz/x", Some("relay.maktab.uz")),
            ("https://", None),
        ] {
            assert_eq!(url_host(url).as_deref(), host);
        }
    }

    #[test]
    fn cidr() {
        for ok in ["10.0.0.0/8", "192.0.2.1/32", "fd00::/7", "::/0"] {
            assert!(valid_cidr(ok), "{ok}");
        }
        for bad in [
            "10.0.0.0",
            "10.0.0/8",
            "10.0.0.0/33",
            "fd00::/129",
            "a/1",
            "1.1.1.1/+8",
            "",
        ] {
            assert!(!valid_cidr(bad), "{bad}");
        }
    }
}
