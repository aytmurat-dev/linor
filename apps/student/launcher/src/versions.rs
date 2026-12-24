//! `current.txt` and `previous.txt`: which agent is started (3.2.6, 3.2.7).

use anyhow::{bail, Context, Result};
use linor_core::consts::{
    BAD_VERSIONS_MAX, COUNTERS_FILE, COUNTER_BAD_VERSIONS, CURRENT_FILE, PREVIOUS_FILE,
    PROVED_FILE, STATE_DIR,
};
use linor_core::state::{atomic_write, read_json_opt, set_json_field};
use serde_json::{json, Value};
use std::path::Path;

/// Version named in a file of the data directory.
pub fn read(data: &Path, name: &str) -> Result<String> {
    let file = data.join(name);
    let text = std::fs::read_to_string(&file).with_context(|| file.display().to_string())?;
    let version = text.trim();
    let valid = !version.is_empty()
        && !version.starts_with('.')
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b));
    if !valid {
        bail!("{} holds an invalid version", file.display());
    }
    Ok(version.to_owned())
}

/// The current version has worked for a while.
pub fn is_proved(data: &Path) -> bool {
    let current = read(data, CURRENT_FILE).ok();
    current.is_some() && current == read(data, PROVED_FILE).ok()
}

pub fn prove(data: &Path) -> Result<()> {
    let current = read(data, CURRENT_FILE)?;
    atomic_write(&data.join(PROVED_FILE), current.as_bytes()).context(PROVED_FILE)
}

/// Goes back to the previous version, if there is another one, and remembers the bad one.
/// Returns the bad and the good version.
pub fn roll_back(data: &Path) -> Result<Option<(String, String)>> {
    let previous = data.join(PREVIOUS_FILE);
    if !previous.exists() {
        return Ok(None);
    }
    let good = read(data, PREVIOUS_FILE)?;
    let bad = read(data, CURRENT_FILE)?;
    if good == bad {
        return Ok(None);
    }
    // First of all: the bad version must not come back with the next update.
    if let Err(e) = remember_bad(data, &bad) {
        tracing::error!("{COUNTERS_FILE}: {e:#}");
    }
    atomic_write(&data.join(CURRENT_FILE), good.as_bytes())?;
    std::fs::remove_file(&previous)?;
    Ok(Some((bad, good)))
}

fn remember_bad(data: &Path, version: &str) -> Result<()> {
    let file = data.join(STATE_DIR).join(COUNTERS_FILE);
    let counters: Value = read_json_opt(&file).ok().flatten().unwrap_or_default();
    let known = counters[COUNTER_BAD_VERSIONS].as_array();
    let mut list = known.cloned().unwrap_or_default();
    list.retain(|v| v != version);
    list.push(json!(version));
    let extra = list.len().saturating_sub(BAD_VERSIONS_MAX);
    list.drain(..extra);
    set_json_field(&file, COUNTER_BAD_VERSIONS, Value::Array(list))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_back_once_and_remembers() {
        let name = format!("linor-versions-{}", std::process::id());
        let data = std::env::temp_dir().join(name);
        std::fs::create_dir_all(data.join(STATE_DIR)).unwrap();
        let write = |name: &str, text: &str| std::fs::write(data.join(name), text).unwrap();
        let counters = data.join(STATE_DIR).join(COUNTERS_FILE);
        std::fs::write(&counters, r#"{"fail_mode":"open"}"#).unwrap();

        write(CURRENT_FILE, "0.3.2");
        assert!(!is_proved(&data));
        prove(&data).unwrap();
        assert!(is_proved(&data));
        assert_eq!(roll_back(&data).unwrap(), None);
        write(PREVIOUS_FILE, "0.3.2");
        assert_eq!(roll_back(&data).unwrap(), None);
        write(PREVIOUS_FILE, "..\\x");
        assert!(roll_back(&data).is_err());

        write(PREVIOUS_FILE, "0.3.1\r\n");
        let versions = ("0.3.2".to_owned(), "0.3.1".to_owned());
        assert_eq!(roll_back(&data).unwrap(), Some(versions));
        assert_eq!(read(&data, CURRENT_FILE).unwrap(), "0.3.1");
        assert!(!is_proved(&data));
        assert!(!data.join(PREVIOUS_FILE).exists());
        assert_eq!(roll_back(&data).unwrap(), None);

        for n in 0..12 {
            remember_bad(&data, &format!("1.0.{n}")).unwrap();
        }
        remember_bad(&data, "1.0.5").unwrap();
        let counters: Value = read_json_opt(&counters).unwrap().unwrap();
        assert_eq!(counters["fail_mode"], "open");
        let bad = counters[COUNTER_BAD_VERSIONS].as_array().unwrap();
        assert_eq!(bad.len(), BAD_VERSIONS_MAX);
        assert_eq!((&bad[0], &bad[9]), (&json!("1.0.2"), &json!("1.0.5")));
        std::fs::remove_dir_all(&data).unwrap();
    }
}
