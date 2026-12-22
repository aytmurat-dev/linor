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
    /// The key wipes its seed when it is dropped.
    org: Option<(KeyPair, Instant)>,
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
        self.open_at(file, password, Instant::now())
    }

    fn open_at(&self, file: &OrgKeyFile, password: &str, now: Instant) -> Result<KeyPair> {
        // The lock is held during the check, so parallel calls cannot get extra attempts.
        let mut inner = self.inner();
        Self::check_wait(&mut inner, now)?;
        let result = file.decrypt(password);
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

    pub fn unlock(&self, org: KeyPair) {
        self.inner().org = Some((org, Instant::now()));
    }

    pub fn lock(&self) {
        self.inner().org = None;
    }

    pub fn is_unlocked(&self) -> bool {
        self.inner().org.is_some()
    }

    /// The organization key; every use restarts the idle time.
    pub fn key(&self) -> Result<KeyPair> {
        match self.inner().org.as_mut() {
            Some((key, used)) => {
                *used = Instant::now();
                Ok(key.clone())
            }
            None => Err(AppError::new("admin_locked")),
        }
    }

    /// Like [`Admin::key`] for pages that only look: does not count as a use.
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
        let idle = matches!(&inner.org, Some((_, used)) if now.duration_since(*used) >= IDLE);
        if idle {
            inner.org = None;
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
        let try_at = |pw: &str, t| admin.open_at(&file, pw, t).map_err(|e| e.code);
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
        admin.unlock(KeyPair::generate().unwrap());
        admin.key().unwrap();
        assert!(!admin.lock_if_idle(Instant::now()));
        assert!(admin.lock_if_idle(Instant::now() + IDLE));
        assert!(!admin.is_unlocked());
    }
}
