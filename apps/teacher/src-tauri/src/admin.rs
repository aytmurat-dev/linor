//! Administration lock: keeps the organization key while the section is open (1.8.9).

use crate::error::{AppError, Result};
use crate::keys::OrgKeyFile;
use linor_core::crypto::KeyPair;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const MAX_FAILURES: u32 = 5;
const WAIT: Duration = Duration::from_secs(60);
const IDLE: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
struct Inner {
    /// Time of the last use while the section is open.
    used: Option<Instant>,
    /// Not known to a deputy administrator. The key wipes its seed when it is dropped.
    org: Option<KeyPair>,
    failures: u32,
    wait_until: Option<Instant>,
}

#[derive(Default)]
pub struct Admin(Mutex<Inner>);

impl Admin {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn check_wait(inner: &mut Inner, now: Instant) -> Result<()> {
        match inner.wait_until {
            Some(until) if now < until => {
                let seconds = (until - now).as_secs() + 1;
                Err(AppError::new("too_many_attempts").with("seconds", seconds))
            }
            Some(_) => {
                inner.wait_until = None;
                inner.failures = 0;
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Opens a key file. Failures are counted for every file together. Slow: about a second.
    pub fn open(&self, file: &OrgKeyFile, password: &str) -> Result<KeyPair> {
        self.attempt(Instant::now(), || file.decrypt(password))
    }

    /// Runs a check of a password, unless there were too many wrong ones.
    pub fn attempt<T>(&self, now: Instant, check: impl FnOnce() -> Result<T>) -> Result<T> {
        // The lock is held during the check, so parallel calls cannot get extra attempts.
        let mut inner = self.inner();
        Self::check_wait(&mut inner, now)?;
        let result = check();
        match &result {
            Ok(_) => inner.failures = 0,
            Err(e) if e.code == "wrong_password" => {
                inner.failures += 1;
                if inner.failures >= MAX_FAILURES {
                    inner.wait_until = Some(now + WAIT);
                }
            }
            Err(_) => {}
        }
        result
    }

    /// `None`: a deputy administrator, who signs with the own key and permit (8.1.6).
    pub fn unlock(&self, org: Option<KeyPair>) {
        let mut inner = self.inner();
        inner.org = org;
        inner.used = Some(Instant::now());
    }

    pub fn lock(&self) {
        let mut inner = self.inner();
        inner.org = None;
        inner.used = None;
    }

    pub fn is_unlocked(&self) -> bool {
        self.inner().used.is_some()
    }

    /// Every use restarts the idle time.
    pub fn touch(&self) -> Result<()> {
        match self.inner().used.as_mut() {
            Some(used) => {
                *used = Instant::now();
                Ok(())
            }
            None => Err(AppError::new("admin_locked")),
        }
    }

    /// The organization key, for what only its owner may do.
    pub fn key(&self) -> Result<KeyPair> {
        self.touch()?;
        let org = self.inner().org.clone();
        org.ok_or_else(|| AppError::new("org_key_needed"))
    }

    /// Like [`Admin::touch`] for pages that only look: does not count as a use.
    pub fn check(&self) -> Result<()> {
        if self.is_unlocked() {
            Ok(())
        } else {
            Err(AppError::new("admin_locked"))
        }
    }

    /// Locks after five idle minutes. Returns true when it locked now.
    pub fn lock_if_idle(&self, now: Instant) -> bool {
        let mut inner = self.inner();
        let idle = inner
            .used
            .is_some_and(|used| now.duration_since(used) >= IDLE);
        if idle {
            inner.org = None;
            inner.used = None;
        }
        idle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_failures_force_a_wait() {
        let org = KeyPair::generate().unwrap();
        let file = OrgKeyFile::encrypt(&org, "password").unwrap();
        let admin = Admin::default();
        let t0 = Instant::now();
        let try_at = |pw: &str, t| admin.attempt(t, || file.decrypt(pw)).map_err(|e| e.code);
        for _ in 0..MAX_FAILURES {
            assert_eq!(try_at("nope", t0).unwrap_err(), "wrong_password");
        }
        // Even the correct password has to wait.
        assert_eq!(try_at("password", t0).unwrap_err(), "too_many_attempts");
        let early = t0 + WAIT - Duration::from_millis(1);
        assert_eq!(try_at("password", early).unwrap_err(), "too_many_attempts");
        assert_eq!(try_at("nope", t0 + WAIT).unwrap_err(), "wrong_password");
        assert!(try_at("password", t0 + WAIT).is_ok());
    }

    #[test]
    fn idle_lock() {
        let admin = Admin::default();
        assert_eq!(admin.key().unwrap_err().code, "admin_locked");
        admin.unlock(None);
        admin.touch().unwrap();
        assert_eq!(admin.key().unwrap_err().code, "org_key_needed");
        admin.unlock(Some(KeyPair::generate().unwrap()));
        admin.key().unwrap();
        assert!(!admin.lock_if_idle(Instant::now()));
        assert!(admin.lock_if_idle(Instant::now() + IDLE));
        assert!(!admin.is_unlocked());
    }
}
