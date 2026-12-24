//! Computers that refused a document, and when it is worth sending it again.

use crate::error::AppError;
use crate::screens::lock;
use linor_core::crypto::Pk;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The same document gets the same answer until it, or the computer, changes. After any other
/// error it is sent again.
const LASTING: [&str; 7] = [
    "bad_request",
    "clock",
    "conflict",
    "forbidden",
    "serial_jump",
    "too_large",
    "unsupported",
];
const RETRY: Duration = Duration::from_secs(60);

struct Refusal {
    /// Serial or hash of the document.
    what: String,
    code: String,
    at: Instant,
}

#[derive(Default)]
pub struct Refusals(Mutex<HashMap<Pk, Refusal>>);

impl Refusals {
    pub fn add(&self, pk: &Pk, what: impl ToString, error: &AppError) {
        let refusal = Refusal {
            what: what.to_string(),
            code: error.code.clone(),
            at: Instant::now(),
        };
        lock(&self.0).insert(pk.clone(), refusal);
    }

    /// Why the computer is without this document; also while it waits for the next attempt.
    pub fn code(&self, pk: &Pk, what: impl ToString) -> Option<String> {
        let all = lock(&self.0);
        let refusal = all.get(pk).filter(|r| r.what == what.to_string())?;
        Some(refusal.code.clone())
    }

    /// The document is not sent there now.
    pub fn holds(&self, pk: &Pk, what: impl ToString) -> bool {
        let all = lock(&self.0);
        all.get(pk).is_some_and(|r| {
            let waits = LASTING.contains(&r.code.as_str()) || r.at.elapsed() < RETRY;
            r.what == what.to_string() && waits
        })
    }

    pub fn forget(&self, pk: &Pk) {
        lock(&self.0).remove(pk);
    }

    pub fn clear(&self) {
        lock(&self.0).clear();
    }

    #[cfg(test)]
    fn age(&self, pk: &Pk, by: Duration) {
        if let Some(r) = lock(&self.0).get_mut(pk) {
            r.at = r.at.checked_sub(by).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linor_core::crypto::KeyPair;

    #[test]
    fn only_lasting_refusals_stay() {
        let pk = KeyPair::generate().unwrap().public();
        let refusals = Refusals::default();
        for (code, stays) in [
            ("internal", false),
            ("not_paired", false),
            ("conflict", true),
        ] {
            refusals.add(&pk, 5, &AppError::new(code));
            assert!(refusals.holds(&pk, 5) && !refusals.holds(&pk, 6));
            refusals.age(&pk, RETRY);
            assert_eq!(refusals.holds(&pk, 5), stays, "{code}");
            assert_eq!(refusals.code(&pk, 5).as_deref(), Some(code));
        }
        refusals.forget(&pk);
        assert!(!refusals.holds(&pk, 5));
    }
}
