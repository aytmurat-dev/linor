//! Failures with an exit code and a text for the person (1.7.9).

use linor_core::consts::DEFAULT_LANG;
use linor_core::i18n::t;

pub const NEED_ADMIN: i32 = 2;
pub const BAD_WINDOWS: i32 = 3;
pub const ROOM_CONFLICT: i32 = 4;
pub const NO_PAYLOAD: i32 = 5;
pub const FROZEN: i32 = 6;
pub const PAIR_FAILED: i32 = 7;
pub const FOREIGN_DIR: i32 = 8;
pub const BUSY: i32 = 9;
pub const OTHER: i32 = 10;
pub const WRONG_ORG: i32 = 11;
/// Everything is done, but Windows has to restart; known to deployment tools.
pub const REBOOT: i32 = 3010;

#[derive(Debug, PartialEq, Eq)]
pub struct Fail {
    pub code: i32,
    pub text: String,
}

pub type Result<T> = std::result::Result<T, Fail>;

pub fn text(key: &str, params: &[(&str, &str)]) -> String {
    t(DEFAULT_LANG, key, params)
}

impl Fail {
    pub fn new(code: i32, key: &str, params: &[(&str, &str)]) -> Self {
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
