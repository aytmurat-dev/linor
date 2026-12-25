//! State files: atomic writes and optional JSON reads.

use crate::error::{Error, Result};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

const READ_TRIES: u32 = 5;
const READ_PAUSE: Duration = Duration::from_millis(200);

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().map(OsString::from).unwrap_or_default();
    name.push(suffix);
    path.with_file_name(name)
}

/// Writes `<name>.<n>.tmp` in the same directory, then renames it over `path`. The number
/// keeps two writers of one file apart; it begins again with every start, so that a power cut
/// leaves few files behind.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    NewFile::write(path, bytes)?.replace()
}

/// The slow half of `atomic_write`: the content is on the disk, the old file still holds.
/// Without `replace` nothing changes.
pub struct NewFile {
    tmp: PathBuf,
    path: PathBuf,
}

impl NewFile {
    pub fn write(path: &Path, bytes: &[u8]) -> Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let new = Self {
            tmp: with_suffix(path, &format!(".{n}.tmp")),
            path: path.to_owned(),
        };
        let mut file = File::create(&new.tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(new)
    }

    pub fn replace(self) -> Result<()> {
        Ok(fs::rename(&self.tmp, &self.path)?)
    }
}

impl Drop for NewFile {
    fn drop(&mut self) {
        // Gone already after `replace`.
        let _ = fs::remove_file(&self.tmp);
    }
}

/// Another program, for example an antivirus, may hold the file for a moment.
fn read_patiently(path: &Path) -> std::io::Result<Vec<u8>> {
    for _ in 0..READ_TRIES {
        match fs::read(path) {
            Err(e) if e.kind() != ErrorKind::NotFound => std::thread::sleep(READ_PAUSE),
            result => return result,
        }
    }
    fs::read(path)
}

/// Returns `None` when the file does not exist.
pub fn read_json_opt<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match read_patiently(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Changes one field of a JSON object file. A missing or damaged file starts empty;
/// one that cannot be read now stays as it is.
pub fn set_json_field(path: &Path, key: &str, value: Value) -> Result<()> {
    // Two threads must not read the same old content.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut map: Map<String, Value> = match read_json_opt(path) {
        Err(e @ Error::Io(_)) => return Err(e),
        other => other.ok().flatten().unwrap_or_default(),
    };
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

/// Deletes the damaged files that were set aside, and the unfinished ones: they too hold names
/// and PIN hashes. Nobody may write to the folder meanwhile.
pub fn remove_bad(dir: &Path) -> std::io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "bad" || e == "tmp") {
            fs::remove_file(path)?;
        }
    }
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
        remove_bad(&dir).unwrap();
        remove_bad(&dir.join("missing")).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        set_json_field(&file, "a", 1.into()).unwrap();
        set_json_field(&file, "b", "x".into()).unwrap();
        let both = read_json_opt::<Value>(&file).unwrap().unwrap();
        assert_eq!(both, serde_json::json!({"a": 1, "b": "x"}));
        // A folder stands for a file that cannot be read now.
        let busy = dir.join("busy");
        fs::create_dir(&busy).unwrap();
        assert!(set_json_field(&busy, "a", 1.into()).is_err());
        assert!(atomic_write(&busy, b"1").is_err());
        let names = fs::read_dir(&dir).unwrap().count();
        assert_eq!(names, 2, "a temporary file is left");
        fs::remove_dir_all(&dir).unwrap();
    }
}
