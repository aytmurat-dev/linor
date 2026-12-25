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

    /// The computers may come over another network during the demonstration.
    pub fn set_budget(&mut self, budget: u64) {
        self.budget = budget;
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

// ---- small pictures over the internet (6.5) ----

/// Usual limit of all pictures over the internet in Mbit/s.
pub const NET_MBPS: u32 = 4;
pub const NET_INTERVAL_MS: u64 = 3_000;
const NET_INTERVAL_MAX_MS: u64 = 12_000;
/// Seconds over the limit that double the interval.
const NET_OVER_S: u32 = 10;
/// Seconds under half of the limit that take one step back.
const NET_CALM_S: u32 = 60;

/// Chooses the interval of the small pictures by the received speed of every second.
#[derive(Debug, Default)]
pub struct NetPace {
    step: u32,
    over: u32,
    calm: u32,
}

impl NetPace {
    pub fn interval_ms(&self) -> u64 {
        NET_INTERVAL_MS << self.step
    }

    /// One second has passed. True when the interval has changed.
    pub fn second(&mut self, bits: u64, limit: u64) -> bool {
        self.over = if bits > limit { self.over + 1 } else { 0 };
        self.calm = if bits < limit / 2 { self.calm + 1 } else { 0 };
        let before = self.step;
        if self.over >= NET_OVER_S {
            self.over = 0;
            if self.interval_ms() < NET_INTERVAL_MAX_MS {
                self.step += 1;
            }
        }
        if self.calm >= NET_CALM_S {
            self.calm = 0;
            self.step = self.step.saturating_sub(1);
        }
        self.step != before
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

    #[test]
    fn small_pictures_follow_the_limit() {
        const LIMIT: u64 = 4_000_000;
        let mut pace = NetPace::default();
        let mut run = |bits: u64, seconds: u32| {
            let changes = (0..seconds).filter(|_| pace.second(bits, LIMIT)).count();
            (pace.interval_ms(), changes)
        };
        assert_eq!(run(LIMIT + 1, 9), (3000, 0));
        // A quiet second starts the count again.
        assert_eq!(run(LIMIT, 1), (3000, 0));
        assert_eq!(run(LIMIT + 1, 9), (3000, 0));
        assert_eq!(run(LIMIT + 1, 1), (6000, 1));
        assert_eq!(run(LIMIT + 1, 10), (12_000, 1));
        assert_eq!(run(LIMIT + 1, 30), (12_000, 0));
        // Between the half and the limit nothing changes.
        assert_eq!(run(LIMIT / 2, 200), (12_000, 0));
        assert_eq!(run(0, 59), (12_000, 0));
        assert_eq!(run(0, 1), (6000, 1));
        assert_eq!(run(0, 60), (3000, 1));
        assert_eq!(run(0, 120), (3000, 0));
    }
}
