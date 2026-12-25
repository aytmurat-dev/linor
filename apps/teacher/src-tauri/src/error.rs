//! Errors shown to the person: a code for `error.<code>` and its parameters (1.8.13).

use linor_core::proto::{ErrCode, LOCKED, NO_PROGRAM, NO_UI, NO_USER};
use linor_net::rpc::RpcError;
use rusqlite::ErrorCode;
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppError {
    pub code: String,
    pub params: Map<String, Value>,
}

pub type Result<T> = std::result::Result<T, AppError>;

impl AppError {
    pub fn new(code: &str) -> Self {
        Self {
            code: code.to_owned(),
            params: Map::new(),
        }
    }

    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.params.insert(name.to_owned(), value.into());
        self
    }

    /// The computer was not reached; everything else is an answer.
    pub fn is_network(&self) -> bool {
        ["offline", "timeout"].contains(&self.code.as_str())
    }

    /// Unexpected failure: details go to the log only.
    pub fn internal(e: impl std::fmt::Display) -> Self {
        tracing::error!("internal: {e}");
        Self::new("internal")
    }

    /// A file chosen by the person cannot be read or written.
    pub fn file(e: impl std::fmt::Display) -> Self {
        tracing::warn!("file: {e}");
        Self::new("file")
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.code)
    }
}

impl std::error::Error for AppError {}

macro_rules! internal_from {
    ($($t:ty),*) => {$(
        impl From<$t> for AppError {
            fn from(e: $t) -> Self {
                Self::internal(e)
            }
        }
    )*};
}
impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        let code = e.sqlite_error_code();
        let broken = [ErrorCode::DatabaseCorrupt, ErrorCode::NotADatabase];
        if code.is_some_and(|code| broken.contains(&code)) {
            crate::db::damaged(&e.to_string());
            return Self::new("db_damaged");
        }
        Self::internal(e)
    }
}
internal_from!(
    linor_core::error::Error,
    serde_json::Error,
    tauri::Error,
    anyhow::Error
);

impl From<RpcError> for AppError {
    fn from(e: RpcError) -> Self {
        match e {
            // The person can do something about it.
            RpcError::Remote {
                code: ErrCode::Unauthorized,
                msg,
                ..
            } if ["expired", "revoked", "blocked"].contains(&msg.as_str()) => {
                Self::new(&format!("permit_{msg}"))
            }
            // Documents signed by a deputy administrator.
            RpcError::Remote {
                code: ErrCode::Forbidden,
                msg,
                ..
            } if msg == "clock" => Self::new("clock"),
            RpcError::Remote {
                code: ErrCode::NotFound,
                msg,
                ..
            } if [NO_UI, NO_USER].contains(&msg.as_str()) => Self::new("no_student_ui"),
            RpcError::Remote {
                code: ErrCode::NotFound,
                msg,
                ..
            } if msg == NO_PROGRAM => Self::new("program_missing"),
            RpcError::Remote {
                code: ErrCode::Conflict,
                msg,
                ..
            } if msg == LOCKED => Self::new("screen_locked"),
            RpcError::Remote { code, msg, extra } => {
                tracing::info!(code = code.as_str(), "agent: {msg:?}");
                Self {
                    code: code.as_str().to_owned(),
                    params: extra,
                }
            }
            RpcError::Timeout => Self::new("timeout"),
            RpcError::Transport(e) => {
                tracing::info!("transport: {e}");
                Self::new("offline")
            }
        }
    }
}
