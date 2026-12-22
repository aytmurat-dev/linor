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

#[cfg(test)]
mod tests {
    use super::*;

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
