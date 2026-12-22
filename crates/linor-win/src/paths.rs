//! Directories of the student programs (B.3).

use crate::error::Result;
use crate::proc::{run_hidden, system_exe};
use crate::registry;
use linor_core::consts::{
    BIN_DIR, DATA_DIR, DATA_DIR_ENV, DB_DIR, INSTALL_DIR, LISTS_DIR, LOGS_DIR, REG_DATA_DIR,
    REG_INSTALL_DIR, REG_KEY, SID_ADMINS, SID_SYSTEM, SID_USERS, STATE_DIR, TEMPLATES_DIR, TMP_DIR,
    UPDATES_DIR,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn from_registry(name: &str, default: &str) -> PathBuf {
    match registry::get_string(REG_KEY, name) {
        Ok(Some(dir)) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(default),
    }
}

pub fn install_dir() -> PathBuf {
    from_registry(REG_INSTALL_DIR, INSTALL_DIR)
}

/// `LINOR_DATA_DIR` wins over the registry (development only: the environment of the
/// service is writable by administrators alone).
pub fn data_dir() -> PathBuf {
    match std::env::var_os(DATA_DIR_ENV) {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => from_registry(REG_DATA_DIR, DATA_DIR),
    }
}

/// Creates the data directories and restricts them to SYSTEM and Administrators.
pub fn ensure_data_dirs() -> Result<PathBuf> {
    let root = data_dir();
    std::fs::create_dir_all(&root)?;
    // The ACL comes first, so everything created below inherits it.
    set_acl(&root)?;
    let state = Path::new(STATE_DIR);
    let dirs = [
        PathBuf::from(BIN_DIR),
        state.to_owned(),
        state.join(TEMPLATES_DIR),
        state.join(LISTS_DIR),
        PathBuf::from(DB_DIR),
        PathBuf::from(LOGS_DIR),
        PathBuf::from(UPDATES_DIR),
        PathBuf::from(TMP_DIR),
    ];
    for dir in dirs {
        std::fs::create_dir_all(root.join(dir))?;
    }
    let bin = root.join(BIN_DIR);
    icacls(&bin, &["/grant", &format!("*{SID_USERS}:(OI)(CI)RX")])?;
    Ok(root)
}

fn set_acl(root: &Path) -> Result<()> {
    icacls(
        root,
        &[
            "/inheritance:r",
            "/grant:r",
            &format!("*{SID_SYSTEM}:(OI)(CI)F"),
            &format!("*{SID_ADMINS}:(OI)(CI)F"),
        ],
    )
}

/// Makes the Administrators group the owner, whatever account created the directory.
pub fn set_admin_owner(path: &Path) -> Result<()> {
    icacls(path, &["/setowner", &format!("*{SID_ADMINS}")])
}

fn icacls(path: &Path, args: &[&str]) -> Result<()> {
    let path = path.display().to_string();
    let mut all = vec![path.as_str()];
    all.extend_from_slice(args);
    run_hidden(&system_exe("icacls.exe"), &all, Duration::from_secs(60))?.check("icacls.exe")?;
    Ok(())
}
