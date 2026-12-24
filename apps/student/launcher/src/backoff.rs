//! Restart delays of the agent (1.3.7).

use linor_core::consts::{EARLY_FAILURE_MS, EXIT_RESTART, HEARTBEAT_STALE_MS};
use std::time::{Duration, Instant};

const DELAYS_S: [u64; 5] = [1, 2, 5, 10, 30];
/// A run longer than this starts the delays from the beginning.
const STABLE_AFTER: Duration = Duration::from_secs(60);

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

    pub fn is_loop(failures: usize) -> bool {
        failures >= Self::FAILURES
    }

    /// `failures` counts short runs in a row.
    pub fn report(&mut self, failures: usize, now: Instant) -> bool {
        let quiet = self
            .0
            .is_some_and(|last| now.duration_since(last) < Self::REPORT_EVERY);
        if !Self::is_loop(failures) || quiet {
            return false;
        }
        self.0 = Some(now);
        true
    }
}

/// Decides when a new version has to give way to the previous one (3.2.6).
#[derive(Default)]
pub struct Rollback {
    failures: u32,
    /// The program cannot be started since then.
    no_start: Option<Instant>,
}

impl Rollback {
    const FAILURES: u32 = 3;
    /// A scan of an antivirus holds the file for less.
    const NO_START: Duration = Duration::from_secs(5 * 60);

    /// One run of the agent has ended. `code`: how it ended; `None` when it did not start.
    /// `proved`: this version has worked before, so a crash is not its fault.
    /// Returns true after three early failures in a row, or when the program cannot be
    /// started for five minutes.
    pub fn due(&mut self, ran: Duration, code: Option<i32>, proved: bool, now: Instant) -> bool {
        let early = ran < Duration::from_millis(EARLY_FAILURE_MS);
        let due = if code.is_none() {
            now.duration_since(*self.no_start.get_or_insert(now)) >= Self::NO_START
        } else {
            self.no_start = None;
            if !early || proved || matches!(code, Some(0 | EXIT_RESTART)) {
                self.failures = 0;
            } else {
                self.failures += 1;
            }
            self.failures >= Self::FAILURES
        };
        if due {
            *self = Self::default();
        }
        due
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
    fn rollback_after_three_early_failures() {
        let t0 = Instant::now();
        let run = |runs: &[(u64, Option<i32>)]| {
            let mut rollback = Rollback::default();
            runs.iter()
                .map(|(s, code)| rollback.due(Duration::from_secs(*s), *code, false, t0))
                .collect::<Vec<_>>()
        };
        let crash = (2, Some(1));
        assert_eq!(run(&[crash; 4]), [false, false, true, false]);
        // A long run, a normal end and a wanted restart start the count again.
        for other in [(120, Some(1)), (1, Some(0)), (1, Some(EXIT_RESTART))] {
            assert_eq!(
                run(&[crash, crash, other, crash, crash]),
                [false; 5],
                "{other:?}"
            );
        }
        // An antivirus may hold the file for a moment.
        assert_eq!(run(&[(0, None); 5]), [false; 5]);
        assert_eq!(run(&[crash, crash, (0, None), crash]).pop(), Some(true));

        let mut rollback = Rollback::default();
        let mut due = |s: u64, code, proved| {
            rollback.due(Duration::ZERO, code, proved, t0 + Duration::from_secs(s))
        };
        assert!(!due(0, None, true) && !due(299, None, true) && due(300, None, true));
        assert!(!due(301, None, true) && !due(310, Some(1), true) && !due(700, None, true));
        // The version worked for months: the reason is not in it.
        assert!((0..5).all(|_| !due(701, Some(1), true)));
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
