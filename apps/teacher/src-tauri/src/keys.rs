//! Key files of the teacher application (D.7).

use crate::error::{AppError, Result};
use base64::prelude::{Engine as _, BASE64_STANDARD as BASE64};
use linor_core::consts::{TEACHER_KEY_ENTROPY, TEACHER_KEY_FILE};
use linor_core::crypto::{KeyPair, Zeroizing};
use linor_core::state::{atomic_write, read_json_opt};
use linor_core::time::now_ms;
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::Path;

/// The organization seed encrypted with the administration password.
pub type OrgKeyFile = linor_core::keyfile::KeyFile;

/// `wrong_password` when the password does not open the key.
pub fn decrypt(file: &OrgKeyFile, password: &str) -> Result<KeyPair> {
    file.decrypt(password).map_err(|e| match e {
        linor_core::error::Error::Decrypt => AppError::new("wrong_password"),
        _ => AppError::new("bad_key_file"),
    })
}

/// `org_key.json` and `admin_key.json`. The password alone does not protect a copied file from
/// somebody who tries passwords for weeks: without this computer it does not open (H01-04).
/// Bound to the computer and not to the user, whose password a school resets now and then.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum OnDisk {
    Wrapped {
        wrapped: String,
    },
    /// Versions up to 0.9.1.
    Plain(OrgKeyFile),
}

pub fn save_password_key(path: &Path, file: &OrgKeyFile) -> Result<()> {
    let wrapped = BASE64.encode(protect_here(&serde_json::to_vec(file)?)?);
    let text = serde_json::to_vec(&OnDisk::Wrapped { wrapped })?;
    Ok(atomic_write(path, &text)?)
}

pub fn read_password_key(path: &Path) -> Result<Option<OrgKeyFile>> {
    let bad = |e: &dyn std::fmt::Display| {
        tracing::error!("{}: {e}", path.display());
        AppError::new("bad_key_file")
    };
    match read_json_opt(path)? {
        None => Ok(None),
        Some(OnDisk::Plain(file)) => {
            if let Err(e) = save_password_key(path, &file) {
                tracing::error!("{}: {e}", path.display());
            }
            Ok(Some(file))
        }
        Some(OnDisk::Wrapped { wrapped }) => {
            let bytes = BASE64.decode(wrapped).map_err(|e| bad(&e))?;
            let text = unprotect(&bytes).map_err(|e| bad(&e))?;
            Ok(Some(serde_json::from_slice(&text).map_err(|e| bad(&e))?))
        }
    }
}

/// Reads the key of this application, or creates it at the first start.
pub fn load_teacher_key(dir: &Path) -> Result<KeyPair> {
    load_key(&dir.join(TEACHER_KEY_FILE))
}

/// Reads a key that only this Windows user can open, or creates it.
pub fn load_key(path: &Path) -> Result<KeyPair> {
    match std::fs::read(path) {
        Ok(bytes) => match read_seed(&bytes) {
            Ok(key) => Ok(key),
            // Windows does not open it any more, for example after an administrator has reset the
            // password of the user. Without a new key the application would never start again.
            Err(e) => {
                let bad = path.with_extension(format!("{}.bad", now_ms()));
                tracing::error!("{}: {e}; kept as {}", path.display(), bad.display());
                std::fs::rename(path, bad).map_err(AppError::internal)?;
                new_key(path)
            }
        },
        Err(e) if e.kind() == ErrorKind::NotFound => new_key(path),
        Err(e) => Err(AppError::internal(e)),
    }
}

fn read_seed(bytes: &[u8]) -> Result<KeyPair> {
    let seed = Zeroizing::new(unprotect(bytes)?);
    let seed = <&[u8; 32]>::try_from(seed.as_slice()).map_err(AppError::internal)?;
    Ok(KeyPair::from_seed(seed))
}

fn new_key(path: &Path) -> Result<KeyPair> {
    let key = KeyPair::generate()?;
    atomic_write(path, &protect(&*key.seed())?)?;
    Ok(key)
}

#[cfg(windows)]
fn protect(seed: &[u8]) -> Result<Vec<u8>> {
    linor_win::dpapi::protect(seed, TEACHER_KEY_ENTROPY).map_err(AppError::internal)
}

#[cfg(windows)]
fn protect_here(bytes: &[u8]) -> Result<Vec<u8>> {
    linor_win::dpapi::protect_here(bytes, TEACHER_KEY_ENTROPY).map_err(AppError::internal)
}

#[cfg(windows)]
fn unprotect(bytes: &[u8]) -> Result<Vec<u8>> {
    linor_win::dpapi::unprotect(bytes, TEACHER_KEY_ENTROPY).map_err(AppError::internal)
}

// The product runs on Windows only. Elsewhere (tests, development) the seed is not wrapped.
#[cfg(not(windows))]
fn protect(seed: &[u8]) -> Result<Vec<u8>> {
    Ok([TEACHER_KEY_ENTROPY, seed].concat())
}

#[cfg(not(windows))]
fn protect_here(bytes: &[u8]) -> Result<Vec<u8>> {
    protect(bytes)
}

#[cfg(not(windows))]
fn unprotect(bytes: &[u8]) -> Result<Vec<u8>> {
    bytes
        .strip_prefix(TEACHER_KEY_ENTROPY)
        .map(<[u8]>::to_vec)
        .ok_or_else(|| AppError::new("internal"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_copied_key_file_is_useless() {
        let dir = TempDir::new();
        let path = dir.path().join("org_key.json");
        assert!(read_password_key(&path).unwrap().is_none());
        let file = OrgKeyFile::encrypt(&KeyPair::generate().unwrap(), "olma-anor-1").unwrap();
        // The file of an earlier version is wrapped when it is read.
        std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();
        for _ in 0..2 {
            assert_eq!(read_password_key(&path).unwrap().as_ref(), Some(&file));
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains("wrapped") && !text.contains("argon2id"));
        }
        std::fs::write(&path, r#"{"wrapped":"AAAA"}"#).unwrap();
        assert_eq!(read_password_key(&path).unwrap_err().code, "bad_key_file");
    }

    #[test]
    fn teacher_key_is_stable() {
        let dir = TempDir::new();
        let first = load_teacher_key(dir.path()).unwrap();
        let second = load_teacher_key(dir.path()).unwrap();
        assert_eq!(first.seed(), second.seed());
    }
}
