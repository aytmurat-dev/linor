//! Error type of this crate.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid key: expected 64 lowercase hex characters")]
    InvalidKey,
    #[error("invalid document: {0}")]
    InvalidDoc(&'static str),
    #[error("key derivation failed")]
    Kdf,
    #[error("decryption failed")]
    Decrypt,
    #[error("encryption failed")]
    Encrypt,
    #[error("random number generator failed")]
    Random,
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
