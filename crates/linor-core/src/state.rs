//! State files: atomic writes and optional JSON reads.

use crate::error::Result;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().map(OsString::from).unwrap_or_default();
    name.push(suffix);
    path.with_file_name(name)
}

/// Writes `<name>.tmp` in the same directory, then renames it over `path`.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = with_suffix(path, ".tmp");
    let mut file = File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Returns `None` when the file does not exist.
pub fn read_json_opt<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Changes one field of a JSON object file. A missing or damaged file starts empty.
pub fn set_json_field(path: &Path, key: &str, value: Value) -> Result<()> {
    // Two threads must not read the same old content.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut map: Map<String, Value> = read_json_opt(path).ok().flatten().unwrap_or_default();
    if map.get(key) != Some(&value) {
        map.insert(key.to_owned(), value);
        atomic_write(path, &serde_json::to_vec(&map)?)?;
    }
    Ok(())
}

/// Moves a damaged file aside as `<name>.bad`.
pub fn mark_bad(path: &Path) -> Result<()> {
    fs::rename(path, with_suffix(path, ".bad"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn atomic_write_replaces_and_leaves_no_tmp() {
        let dir = std::env::temp_dir().join(format!("linor-core-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.json");
        assert_eq!(read_json_opt::<u32>(&file).unwrap(), None);
        atomic_write(&file, b"1").unwrap();
        atomic_write(&file, b"2").unwrap();
        assert_eq!(read_json_opt::<u32>(&file).unwrap(), Some(2));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        atomic_write(&file, b"{").unwrap();
        assert!(read_json_opt::<u32>(&file).is_err());
        mark_bad(&file).unwrap();
        assert!(dir.join("a.json.bad").exists() && !file.exists());
        set_json_field(&file, "a", 1.into()).unwrap();
        set_json_field(&file, "b", "x".into()).unwrap();
        let both = read_json_opt::<Value>(&file).unwrap().unwrap();
        assert_eq!(both, serde_json::json!({"a": 1, "b": "x"}));
        fs::remove_dir_all(&dir).unwrap();
    }
}
