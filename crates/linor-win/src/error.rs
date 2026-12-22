use thiserror::Error;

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
