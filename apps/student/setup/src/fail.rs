//! Failures with an exit code and a text for the person (1.7.9).

use linor_core::consts::DEFAULT_LANG;
use linor_core::i18n::t;

pub const NEED_ADMIN: u8 = 2;
pub const BAD_WINDOWS: u8 = 3;
pub const ROOM_CONFLICT: u8 = 4;
pub const NO_PAYLOAD: u8 = 5;
pub const FROZEN: u8 = 6;
pub const PAIR_FAILED: u8 = 7;
pub const FOREIGN_DIR: u8 = 8;
pub const OTHER: u8 = 10;

#[derive(Debug, PartialEq, Eq)]
pub struct Fail {
    pub code: u8,
    pub text: String,
}

pub type Result<T> = std::result::Result<T, Fail>;

pub fn text(key: &str, params: &[(&str, &str)]) -> String {
    t(DEFAULT_LANG, key, params)
}

impl Fail {
    pub fn new(code: u8, key: &str, params: &[(&str, &str)]) -> Self {
        Self {
            code,
            text: text(key, params),
        }
    }

    pub fn other(detail: impl std::fmt::Display) -> Self {
        Self::new(OTHER, "setup.failed", &[("detail", &detail.to_string())])
    }
}

/// Unexpected errors of the system.
pub trait OrFail<T> {
    fn or_fail(self, what: &str) -> Result<T>;
}

impl<T, E: std::fmt::Display> OrFail<T> for std::result::Result<T, E> {
    fn or_fail(self, what: &str) -> Result<T> {
        self.map_err(|e| Fail::other(format!("{what}: {e}")))
    }
}
