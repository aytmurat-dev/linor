//! Wall-clock time in Unix milliseconds.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
        Err(_) => 0,
    }
}

/// What `may_prune` decides.
#[derive(Debug, PartialEq, Eq)]
pub enum Prune {
    Now,
    /// The clock may be wrong; asked again a day after this moment.
    Wait(i64),
}

/// Old rows are deleted by the clock, and a wrong one would delete everything (V01C-06).
/// `last`: the last deletion; `wait`: the moment of an earlier `Wait`; `limit`: age of the
/// rows that go.
pub fn may_prune(last: Option<i64>, wait: Option<i64>, now: i64, limit: i64) -> Prune {
    const DAY_MS: i64 = 86_400_000;
    if now < crate::consts::BUILD_TIME_MS {
        return Prune::Wait(now);
    }
    // Also after a long holiday, which looks the same.
    if last.is_none_or(|last| now.saturating_sub(last) <= limit) {
        return Prune::Now;
    }
    match wait {
        Some(since) if now.saturating_sub(since) >= DAY_MS => Prune::Now,
        Some(since) if since <= now => Prune::Wait(since),
        _ => Prune::Wait(now),
    }
}

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> i64;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        now_ms()
    }
}

/// Manually advanced clock for tests.
#[derive(Debug, Default)]
pub struct FakeClock(AtomicI64);

impl FakeClock {
    pub fn new(ms: i64) -> Self {
        Self(AtomicI64::new(ms))
    }

    pub fn set(&self, ms: i64) {
        self.0.store(ms, Ordering::SeqCst);
    }

    pub fn advance(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jump_of_the_clock_deletes_nothing_for_a_day() {
        const DAY: i64 = 86_400_000;
        let (now, limit) = (now_ms(), 30 * DAY);
        let ask = |last, wait, now| may_prune(last, wait, now, limit);
        assert_eq!(ask(None, None, now), Prune::Now);
        assert_eq!(ask(Some(now - DAY), None, now), Prune::Now);
        assert_eq!(ask(Some(now), None, 5), Prune::Wait(5));
        let far = now + 31 * DAY;
        assert_eq!(ask(Some(now), None, far), Prune::Wait(far));
        assert_eq!(ask(Some(now), Some(far), far + DAY - 1), Prune::Wait(far));
        assert_eq!(ask(Some(now), Some(far), far + DAY), Prune::Now);
        // The clock was right again and jumps once more.
        assert_eq!(ask(Some(now), Some(far + 5), far), Prune::Wait(far));
    }

    #[test]
    fn fake_clock_moves_only_by_hand() {
        let c = FakeClock::new(10);
        assert_eq!(c.now_ms(), 10);
        c.advance(5);
        assert_eq!(c.now_ms(), 15);
        c.set(1);
        assert_eq!(c.now_ms(), 1);
        assert!(SystemClock.now_ms() > 1_700_000_000_000);
    }
}
