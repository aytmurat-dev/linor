//! `cargo xtask release-keygen` and `package-update` (3.1).

use crate::package::{build_student, require_windows_target, warn_gnu};
use crate::version;
use anyhow::{ensure, Context, Result};
use linor_core::consts::{
    AGENT_EXE, HELPER_EXE, MIN_LAUNCHER, RELEASE_PK, STUDENT_UI_EXE, UPDATE_EXTENSION,
    UPDATE_MAX_BYTES, UPDATE_PRODUCT,
};
use linor_core::crypto::KeyPair;
use linor_core::time::now_ms;
use linor_core::update::{describe, verify_package, write_package, UpdateManifest};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;

/// Writes a new seed into a file that does not exist yet and prints the public key.
pub fn keygen(root: &Path, out: &Path) -> Result<()> {
    let parent = match out.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let parent = parent
        .canonicalize()
        .with_context(|| parent.display().to_string())?;
    ensure!(
        !parent.starts_with(root.canonicalize()?),
        "keep the release key outside the repository"
    );
    let key = KeyPair::generate()?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options
        .open(out)
        .with_context(|| out.display().to_string())?;
    file.write_all(key.seed_hex().as_bytes())?;
    file.sync_all()?;
    println!("secret key: {} (make two backups)", out.display());
    println!("RELEASE_PK: {}", key.public());
    Ok(())
}

pub fn package(root: &Path, key: &Path, crash_on_start: bool) -> Result<()> {
    // Checked before the long build.
    let seed = std::fs::read_to_string(key).with_context(|| key.display().to_string())?;
    let key = KeyPair::from_seed_hex(seed.trim())?;
    require_windows_target()?;
    let version = version::current(root)?;
    let release = build_student(root, crash_on_start)?;

    let files: Vec<(String, Vec<u8>)> = [AGENT_EXE, HELPER_EXE, STUDENT_UI_EXE]
        .iter()
        .map(|name| {
            let bytes = std::fs::read(release.join(name)).with_context(|| (*name).to_owned())?;
            Ok(((*name).to_owned(), bytes))
        })
        .collect::<Result<_>>()?;
    let manifest = UpdateManifest {
        product: UPDATE_PRODUCT.into(),
        version: version.clone(),
        created_ms: now_ms(),
        min_launcher: MIN_LAUNCHER.into(),
        files: files.iter().map(|(n, b)| describe(n, b)).collect(),
    };
    let dist = root.join("dist").join("update");
    std::fs::create_dir_all(&dist)?;
    let target = dist.join(format!("linor-student-{version}.{UPDATE_EXTENSION}"));
    write_package(File::create(&target)?, &key, &manifest, &files)?;

    verify_package(File::open(&target)?, key.public().as_str(), None, None)?;
    let size = std::fs::metadata(&target)?.len();
    ensure!(size <= UPDATE_MAX_BYTES, "the package is too large: {size}");
    println!("{}", target.display());
    if key.public().as_str() != RELEASE_PK {
        eprintln!("warning: this key is not RELEASE_PK, computers will refuse the package");
    }
    if crash_on_start {
        eprintln!("warning: test package, its agent crashes on purpose");
    }
    warn_gnu(STUDENT_UI_EXE);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_written_once_and_outside_the_repository() {
        let root = crate::repo_root().unwrap();
        assert!(keygen(&root, &root.join("x.key")).is_err());
        assert!(!root.join("x.key").exists());
        let name = format!("linor-release-{}.key", std::process::id());
        let out = std::env::temp_dir().join(name);
        keygen(&root, &out).unwrap();
        let seed = std::fs::read_to_string(&out).unwrap();
        assert!(KeyPair::from_seed_hex(&seed).is_ok());
        assert!(keygen(&root, &out).is_err());
        assert_eq!(std::fs::read_to_string(&out).unwrap(), seed);
        std::fs::remove_file(&out).unwrap();
    }
}
