//! Restart delays of the agent (1.3.7).

use std::time::Duration;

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
