use thiserror::Error;
use windows::Win32::Foundation::{
    ERROR_ACCESS_DISABLED_BY_POLICY, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND,
};

#[derive(Debug, Error)]
pub enum WinError {
    #[error("{0}: {1}")]
    Api(&'static str, windows::core::Error),
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
    #[error("{program} exited with code {code}: {output}")]
    Command {
        program: String,
        code: i32,
        output: String,
    },
    #[error("{0} timed out")]
    Timeout(String),
}

impl WinError {
    /// The file or its folder does not exist.
    pub fn is_missing(&self) -> bool {
        let missing = [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].map(|e| e.to_hresult());
        matches!(self, Self::Api(_, e) if missing.contains(&e.code()))
    }

    /// AppLocker does not let the program start.
    pub fn is_blocked_program(&self) -> bool {
        matches!(self, Self::Api(_, e) if e.code() == ERROR_ACCESS_DISABLED_BY_POLICY.to_hresult())
    }
}

pub type Result<T> = std::result::Result<T, WinError>;

pub(crate) trait Ctx<T> {
    /// Names the API call that failed.
    fn ctx(self, call: &'static str) -> Result<T>;
}

impl<T> Ctx<T> for windows::core::Result<T> {
    fn ctx(self, call: &'static str) -> Result<T> {
        self.map_err(|e| WinError::Api(call, e))
    }
}
