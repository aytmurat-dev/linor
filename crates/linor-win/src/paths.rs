//! Directories of the student programs (B.3).

use crate::error::Result;
use crate::fs::create_dir;
use crate::proc::{run_hidden, system_exe};
use crate::registry;
use linor_core::consts::{
    BIN_DIR, DATA_DIR, DATA_DIR_ENV, DB_DIR, INSTALL_DIR, LISTS_DIR, LOGS_DIR, REG_DATA_DIR,
    REG_INSTALL_DIR, REG_KEY, SID_ADMINS, SID_SYSTEM, SID_USERS, SOFT_DIR, STATE_DIR,
    TEMPLATES_DIR, TMP_DIR, UPDATES_DIR,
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

/// Creates a directory that only SYSTEM and Administrators can use. Returns false when the
/// path already exists; its owner and contents are then unknown.
pub fn create_private_dir(path: &Path) -> Result<bool> {
    let sddl = format!("O:{SID_ADMINS}D:P(A;OICI;FA;;;{SID_SYSTEM})(A;OICI;FA;;;{SID_ADMINS})");
    create_dir(path, &sddl)
}

/// Creates a directory with the inherited rights. The owner is always the Administrators
/// group, so the checks of a later installation accept it.
pub fn create_inner_dir(path: &Path) -> Result<bool> {
    create_dir(path, &format!("O:{SID_ADMINS}"))
}

/// Creates the data directories and restricts them to SYSTEM and Administrators.
pub fn ensure_data_dirs() -> Result<PathBuf> {
    let root = data_dir();
    ensure_dirs_in(&root)?;
    Ok(root)
}

pub fn ensure_dirs_in(root: &Path) -> Result<()> {
    if !root.exists() {
        if let Some(parent) = root.parent().filter(|p| !p.exists()) {
            std::fs::create_dir_all(parent.parent().unwrap_or(parent))?;
            create_private_dir(parent)?;
        }
        create_private_dir(root)?;
    }
    // The ACL comes first, so everything created below inherits it.
    restrict_dir(root)?;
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
        PathBuf::from(SOFT_DIR),
    ];
    for dir in dirs {
        create_inner_dir(&root.join(dir))?;
    }
    let bin = root.join(BIN_DIR);
    icacls(&bin, &["/grant", &format!("*{SID_USERS}:(OI)(CI)RX")])
}

/// Removes the inherited rights: only SYSTEM and Administrators keep access.
pub fn restrict_dir(root: &Path) -> Result<()> {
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

fn icacls(path: &Path, args: &[&str]) -> Result<()> {
    let path = path.display().to_string();
    let mut all = vec![path.as_str()];
    all.extend_from_slice(args);
    run_hidden(&system_exe("icacls.exe"), &all, Duration::from_secs(60))?.check("icacls.exe")?;
    Ok(())
}
