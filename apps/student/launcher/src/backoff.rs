//! Restart delays of the agent (1.3.7).

use linor_core::consts::HEARTBEAT_STALE_MS;
use std::time::{Duration, Instant};

const DELAYS_S: [u64; 5] = [1, 2, 5, 10, 30];
/// A run longer than this starts the delays from the beginning.
const STABLE_AFTER: Duration = Duration::from_secs(60);
/// The agent asks for an immediate restart (for example after an update).
pub const EXIT_RESTART: i32 = 75;

/// Delay before the next start. `failures` counts short runs in a row.
pub fn next_delay(failures: &mut usize, ran: Duration, code: Option<i32>) -> Duration {
    if ran > STABLE_AFTER {
        *failures = 0;
    }
    if code == Some(EXIT_RESTART) {
        return Duration::ZERO;
    }
    let delay = DELAYS_S[(*failures).min(DELAYS_S.len() - 1)];
    *failures += 1;
    Duration::from_secs(delay)
}

/// Reports an agent that keeps failing, at most once an hour (2.4.12).
#[derive(Default)]
pub struct CrashLoop(Option<Instant>);

impl CrashLoop {
    const FAILURES: usize = 10;
    const REPORT_EVERY: Duration = Duration::from_secs(3600);

    /// `failures` counts short runs in a row.
    pub fn report(&mut self, failures: usize, now: Instant) -> bool {
        let quiet = self
            .0
            .is_some_and(|last| now.duration_since(last) < Self::REPORT_EVERY);
        if failures < Self::FAILURES || quiet {
            return false;
        }
        self.0 = Some(now);
        true
    }
}

/// The agent wrote no sign of life for three minutes. A time far in the future means that
/// the clock was changed, so it says nothing either.
pub fn heartbeat_stale(text: Option<&str>, now_ms: i64) -> bool {
    let last = text.and_then(|t| t.trim().parse::<i64>().ok());
    last.is_none_or(|last| now_ms.abs_diff(last) > HEARTBEAT_STALE_MS.unsigned_abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_grow_then_stay() {
        let mut n = 0;
        let short = Duration::from_secs(1);
        let got: Vec<u64> = (0..7)
            .map(|_| next_delay(&mut n, short, Some(1)).as_secs())
            .collect();
        assert_eq!(got, [1, 2, 5, 10, 30, 30, 30]);
        assert_eq!(
            next_delay(&mut n, Duration::from_secs(61), None).as_secs(),
            1
        );
        assert_eq!(next_delay(&mut n, short, None).as_secs(), 2);
    }

    #[test]
    fn crash_loop_is_reported_once_an_hour() {
        let mut log = CrashLoop::default();
        let t0 = Instant::now();
        assert!(!log.report(9, t0));
        assert!(log.report(10, t0));
        assert!(!log.report(11, t0 + Duration::from_secs(3599)));
        assert!(log.report(130, t0 + Duration::from_secs(3600)));
        assert!(!log.report(0, t0 + Duration::from_secs(8000)));
    }

    #[test]
    fn heartbeat_age() {
        let now = 1_000_000_000;
        let stale = |text: &str| heartbeat_stale(Some(text), now);
        assert!(!stale("1000000000") && !stale("999820000\n"));
        assert!(stale("999819999") && stale("1000180001"));
        assert!(stale("") && stale("x") && heartbeat_stale(None, now));
    }

    #[test]
    fn restart_code_does_not_wait() {
        let mut n = 0;
        let short = Duration::from_secs(1);
        assert_eq!(
            next_delay(&mut n, short, Some(EXIT_RESTART)),
            Duration::ZERO
        );
        assert_eq!(next_delay(&mut n, short, Some(0)).as_secs(), 1);
    }
}
