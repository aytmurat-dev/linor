//! How much of the network the demonstration may use (4.5.3). Pure rules.

use std::collections::VecDeque;
use std::net::Ipv4Addr;
use std::time::Duration;

const WIRED_MBPS: u32 = 40;
const WIRELESS_MBPS: u32 = 15;
/// Seconds over the budget that make the pictures simpler.
const OVER_S: u32 = 2;
/// Seconds under half of the budget that make them better.
const CALM_S: usize = 10;
/// The students' windows close after 30 silent seconds, so a pause is much shorter.
const MAX_HOLD: Duration = Duration::from_secs(9);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interface {
    pub addr: Ipv4Addr,
    pub prefix: u8,
    /// 0: not known.
    pub link_mbps: u32,
    pub wireless: bool,
}

impl Interface {
    fn contains(&self, ip: Ipv4Addr) -> bool {
        let host_bits = u32::MAX.checked_shr(self.prefix.into()).unwrap_or(0);
        u32::from(self.addr) | host_bits == u32::from(ip) | host_bits
    }
}

#[cfg(windows)]
pub fn interfaces() -> Vec<Interface> {
    match linor_win::net::ipv4_interfaces() {
        Ok(list) => list
            .into_iter()
            .map(|i| Interface {
                addr: i.addr,
                prefix: i.prefix,
                link_mbps: i.link_mbps,
                wireless: i.wireless,
            })
            .collect(),
        Err(e) => {
            tracing::error!("interfaces: {e}");
            Vec::new()
        }
    }
}

#[cfg(not(windows))]
pub fn interfaces() -> Vec<Interface> {
    Vec::new()
}

/// Bits per second for all computers together. `student`: address of one of them.
pub fn budget(list: &[Interface], student: Option<Ipv4Addr>, setting: Option<u32>) -> u64 {
    let near = |i: &&Interface| student.is_some_and(|ip| i.contains(ip));
    let slowest = || {
        // A speed that is not known says nothing.
        let speed = |i: &&Interface| (i.link_mbps == 0, i.link_mbps);
        list.iter().min_by_key(speed)
    };
    let used = list.iter().find(near).or_else(slowest);
    let usual = if used.is_some_and(|i| i.wireless) {
        WIRELESS_MBPS
    } else {
        WIRED_MBPS
    };
    let wanted = u64::from(setting.unwrap_or(usual)) * 1_000_000;
    match used {
        Some(i) if i.link_mbps > 0 => wanted.min(u64::from(i.link_mbps) * 400_000),
        _ => wanted,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub fps: u32,
    pub quality: u8,
    pub max_w: u32,
}

const fn level(fps: u32, quality: u8, max_w: u32) -> Level {
    Level {
        fps,
        quality,
        max_w,
    }
}

pub const LEVELS: [Level; 5] = [
    level(5, 70, 1920),
    level(4, 60, 1920),
    level(3, 50, 1600),
    level(2, 45, 1280),
    level(1, 40, 1280),
];

/// Chooses the level by the speed of every second.
#[derive(Debug)]
pub struct Pace {
    budget: u64,
    level: usize,
    over: u32,
    /// Speeds of the last seconds at this level. A complete picture comes every ten seconds
    /// and takes one busy second, so their average is compared.
    last: VecDeque<u64>,
}

impl Pace {
    pub fn new(budget: u64) -> Self {
        Self {
            budget,
            level: 0,
            over: 0,
            last: VecDeque::new(),
        }
    }

    pub fn number(&self) -> usize {
        self.level
    }

    pub fn level(&self) -> Level {
        LEVELS[self.level]
    }

    fn go(&mut self, level: usize) {
        self.level = level;
        self.over = 0;
        self.last.clear();
    }

    /// One second has passed. At the last level the answer may be a pause of all pictures.
    pub fn second(&mut self, bits: u64) -> Option<Duration> {
        self.last.push_back(bits);
        if self.last.len() > CALM_S {
            self.last.pop_front();
        }
        if bits > self.budget {
            self.over += 1;
            if self.level == LEVELS.len() - 1 {
                // The next pictures wait until the average fits the budget again.
                let extra_ms = (bits - self.budget).saturating_mul(1000) / self.budget.max(1);
                return Some(Duration::from_millis(extra_ms).min(MAX_HOLD));
            }
            if self.over >= OVER_S {
                self.go(self.level + 1);
            }
            return None;
        }
        self.over = 0;
        let average = self.last.iter().sum::<u64>() / CALM_S as u64;
        if self.level > 0 && self.last.len() == CALM_S && average < self.budget / 2 {
            self.go(self.level - 1);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: u64 = 1_000_000;

    fn interface(addr: &str, link_mbps: u32, wireless: bool) -> Interface {
        Interface {
            addr: addr.parse().unwrap(),
            prefix: 24,
            link_mbps,
            wireless,
        }
    }

    #[test]
    fn budgets() {
        let cable = interface("10.0.0.2", 1000, false);
        let slow = interface("10.0.1.2", 10, false);
        let wifi = interface("10.0.2.2", 300, true);
        let unknown = interface("10.0.3.2", 0, false);
        let all = [cable, wifi, slow, unknown];
        let at = |ip: &str, setting| budget(&all, Some(ip.parse().unwrap()), setting) / M;
        assert_eq!(at("10.0.0.77", None), 40);
        assert_eq!(at("10.0.2.77", None), 15);
        assert_eq!(at("10.0.1.77", None), 4);
        assert_eq!(at("10.0.3.77", None), 40);
        assert_eq!(at("10.0.0.77", Some(100)), 100);
        assert_eq!(at("10.0.2.77", Some(500)), 120);
        // Another network: the slowest interface whose speed is known.
        assert_eq!(at("192.168.1.1", None), 4);
        assert_eq!(budget(&[unknown], None, None), 40 * M);
        assert_eq!(budget(&[], None, Some(7)), 7 * M);
        let mut open = cable;
        open.prefix = 0;
        assert!(open.contains("8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn levels_follow_the_speed() {
        let mut pace = Pace::new(40 * M);
        // One busy second is a new slide.
        for bits in [100, 0, 100, 0] {
            pace.second(bits * M);
        }
        assert_eq!(pace.number(), 0);
        for level in 1..=4 {
            assert_eq!(pace.second(50 * M), None);
            assert_eq!(pace.second(50 * M), None);
            assert_eq!(pace.number(), level);
        }
        assert_eq!(pace.second(60 * M), Some(Duration::from_millis(500)));
        assert_eq!(pace.second(4000 * M), Some(MAX_HOLD));
        assert_eq!(pace.number(), 4);
    }

    #[test]
    fn quiet_seconds_bring_the_quality_back() {
        let mut pace = Pace::new(40 * M);
        pace.go(2);
        for _ in 0..30 {
            pace.second(39 * M);
        }
        assert_eq!(pace.number(), 2);
        // A complete picture every ten seconds does not hinder it.
        let mut seconds = 0;
        while pace.number() == 2 {
            pace.second(if seconds % 10 == 5 { 90 * M } else { M });
            seconds += 1;
        }
        assert!(
            (5..=20).contains(&seconds) && pace.number() == 1,
            "{seconds}"
        );
        for _ in 0..9 {
            pace.second(0);
        }
        assert_eq!(pace.number(), 1);
        pace.second(0);
        assert_eq!(pace.number(), 0);
        for _ in 0..20 {
            pace.second(0);
        }
        assert_eq!(pace.number(), 0);
    }
}
