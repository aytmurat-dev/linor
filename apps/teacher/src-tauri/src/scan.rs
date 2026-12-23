//! Manually entered address ranges (1.9.17, E.2).

use crate::error::{AppError, Result};
use linor_core::consts::SCAN_MAX_ADDRS;
use std::net::Ipv4Addr;
use std::time::Duration;

/// First and last address of one entry: `a.b.c.d`, `a.b.c.d-e.f.g.h` or `a.b.c.d/nn`.
fn bounds(entry: &str) -> Option<(u32, u32)> {
    let ip = |s: &str| s.trim().parse::<Ipv4Addr>().ok().map(u32::from);
    if let Some((first, last)) = entry.split_once('-') {
        let (first, last) = (ip(first)?, ip(last)?);
        return (first <= last).then_some((first, last));
    }
    if let Some((addr, prefix)) = entry.split_once('/') {
        let prefix: u32 = prefix.trim().parse().ok().filter(|p| *p <= 32)?;
        let hosts = u32::MAX.checked_shr(prefix).unwrap_or(0);
        let first = ip(addr)? & !hosts;
        let last = first | hosts;
        // The network and broadcast addresses are not computers.
        return Some(if prefix < 31 {
            (first + 1, last - 1)
        } else {
            (first, last)
        });
    }
    ip(entry).map(|a| (a, a))
}

/// Every address once, in order.
pub fn expand(entries: &[String]) -> Result<Vec<Ipv4Addr>> {
    let mut all = std::collections::BTreeSet::new();
    for entry in entries {
        let bad = || AppError::new("bad_range").with("range", entry.as_str());
        let (first, last) = bounds(entry).ok_or_else(bad)?;
        let too_many = || AppError::new("too_many_addrs").with("max", SCAN_MAX_ADDRS);
        // Checked before the loop: a /8 must not be expanded.
        if (last - first) as usize >= SCAN_MAX_ADDRS {
            return Err(too_many());
        }
        all.extend((first..=last).map(Ipv4Addr::from));
        if all.len() > SCAN_MAX_ADDRS {
            return Err(too_many());
        }
    }
    Ok(all.into_iter().collect())
}

/// How many of `total` probes must have been sent after `elapsed` of `period`. Rounded up:
/// the first one goes out at once.
pub fn due(total: usize, elapsed: Duration, period: Duration) -> usize {
    if elapsed >= period {
        return total;
    }
    let part = (elapsed.as_millis() * total as u128).div_ceil(period.as_millis().max(1));
    usize::try_from(part).unwrap_or(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(entries: &[&str]) -> Result<Vec<Ipv4Addr>> {
        expand(&entries.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn ranges() {
        let got = list(&["10.1.5.20", "10.1.5.20 - 10.1.5.22", "10.1.6.0/30"]).unwrap();
        let want = [
            "10.1.5.20",
            "10.1.5.21",
            "10.1.5.22",
            "10.1.6.1",
            "10.1.6.2",
        ];
        assert_eq!(got, want.map(|s| s.parse::<Ipv4Addr>().unwrap()));
        assert_eq!(list(&["10.1.5.77/24"]).unwrap().len(), 254);
        assert_eq!(list(&["10.1.5.7/32"]).unwrap().len(), 1);
        for bad in [
            "",
            "10.1.5",
            "10.1.5.9-10.1.5.1",
            "10.1.5.0/33",
            "fe80::1",
            "a-b",
        ] {
            assert_eq!(list(&[bad]).unwrap_err().code, "bad_range", "{bad}");
        }
    }

    #[test]
    fn at_most_1024_addresses() {
        assert_eq!(list(&["10.0.0.0/22"]).unwrap().len(), 1022);
        assert_eq!(list(&["10.0.0.0-10.0.3.255"]).unwrap().len(), 1024);
        for bad in [
            &["10.0.0.0-10.0.4.0"][..],
            &["0.0.0.0/0"],
            &["10.0.0.0/22", "10.1.0.0/29"],
        ] {
            assert_eq!(list(bad).unwrap_err().code, "too_many_addrs");
        }
    }

    #[test]
    fn probes_are_spread_evenly() {
        let s = Duration::from_secs;
        assert_eq!(due(100, s(0), s(60)), 0);
        assert_eq!(due(100, s(30), s(60)), 50);
        assert_eq!(due(1, Duration::from_millis(200), s(60)), 1);
        assert_eq!(due(100, s(61), s(60)), 100);
        assert_eq!(due(0, s(30), s(60)), 0);
    }
}
