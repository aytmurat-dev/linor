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

/// The address of a relay and its token: `https://relay.uz/?token=...` (H03-04). Everybody in the
/// room knows the token, so it only keeps strangers from using the relay.
pub fn split_relay_url(url: &str) -> (&str, Option<&str>) {
    match url.split_once("?token=") {
        Some((address, token)) => (address, Some(token)),
        None => (url, None),
    }
}

/// `https://<host>[:port][/][?token=<token>]`. Plain `http` is accepted only for this computer
/// (tests).
pub fn valid_relay_url(url: &str) -> bool {
    let (url, token) = split_relay_url(url);
    if token.is_some_and(|t| {
        !(16..=128).contains(&t.len())
            || !t
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    }) {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let (host, port) = rest.split_once(':').unwrap_or((rest, "443"));
    let label = |l: &str| {
        !l.is_empty()
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let local = matches!(host, "localhost" | "127.0.0.1");
    host.len() <= 253
        && host.split('.').all(label)
        && (local || host.contains('.'))
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|p| p != 0)
        && (scheme == "https" || (scheme == "http" && local))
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
    fn relay_urls() {
        for ok in [
            "https://relay.maktab.uz",
            "https://relay.maktab.uz:8443/",
            "http://localhost:3340",
            "https://relay.maktab.uz/?token=0123456789abcdef",
        ] {
            assert!(valid_relay_url(ok), "{ok}");
        }
        for bad in [
            "",
            "relay.maktab.uz",
            "http://relay.maktab.uz",
            "https://relay",
            "https://relay.maktab.uz/x",
            "https://a@relay.maktab.uz",
            "https://relay..uz",
            "https://relay.uz:0",
            "https://relay.uz:",
            "https://relay.uz:+80",
            "https://[::1]",
            "https://relay.maktab.uz/?token=",
            "https://relay.maktab.uz/?token=0123456789 abcdef",
            "https://relay.maktab.uz/?key=0123456789abcdef",
        ] {
            assert!(!valid_relay_url(bad), "{bad}");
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
