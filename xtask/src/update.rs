//! `cargo xtask release-keygen` and `package-update` (3.1).

use crate::package::{build_student, require_windows_target, warn_gnu};
use crate::release::{committed, record, require_release};
use crate::version;
use anyhow::{ensure, Context, Result};
use linor_core::consts::{
    MIN_LAUNCHER, RELEASE_PKS, STUDENT_UI_EXE, UPDATE_EXTENSION, UPDATE_MAX_BYTES, UPDATE_PRODUCT,
};
use linor_core::crypto::KeyPair;
use linor_core::keyfile::KeyFile;
use linor_core::time::now_ms;
use linor_core::update::{describe, verify_package, write_package, UpdateManifest, REQUIRED};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;

const PASSWORD_CHARS: usize = 12;

fn ask_password(text: &str) -> Result<String> {
    eprint!("{text}: ");
    #[cfg(windows)]
    let line = linor_win::console::read_hidden()?;
    #[cfg(not(windows))]
    let line = {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line.trim_end().to_owned()
    };
    eprintln!();
    Ok(line)
}

/// Creates a key and writes it, encrypted with a password, into a file that does not exist yet.
pub fn keygen(root: &Path, out: &Path) -> Result<()> {
    let password = ask_password("Password of the new key")?;
    ensure!(
        password == ask_password("The same password again")?,
        "the passwords differ"
    );
    write_key(root, out, &password)
}

fn write_key(root: &Path, out: &Path, password: &str) -> Result<()> {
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
    ensure!(
        password.chars().count() >= PASSWORD_CHARS,
        "the password needs at least {PASSWORD_CHARS} characters"
    );
    let key = KeyPair::generate()?;
    let text = serde_json::to_string_pretty(&KeyFile::encrypt(&key, password)?)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options
        .open(out)
        .with_context(|| out.display().to_string())?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    println!("secret key: {} (make two backups)", out.display());
    println!("for RELEASE_PKS: \"{}\"", key.public());
    Ok(())
}

pub fn package(root: &Path, key: &Path, crash_on_start: bool, unsigned: bool) -> Result<()> {
    // Checked before the long build.
    require_release(root, unsigned)?;
    let text = std::fs::read_to_string(key).with_context(|| key.display().to_string())?;
    let file: KeyFile = serde_json::from_str(&text).context("not a file of release-keygen")?;
    let pk = file.org_pk.as_str();
    ensure!(
        unsigned || RELEASE_PKS.contains(&pk),
        "this key is not in RELEASE_PKS: computers would refuse the package"
    );
    // Such a package would put a good version number on the list of the bad ones.
    ensure!(
        !crash_on_start || !committed(root, "crates/linor-core/src/consts.rs")?.contains(pk),
        "a package that crashes must not be signed with a release key"
    );
    let key = file
        .decrypt(&ask_password("Password of the key")?)
        .context("password")?;
    require_windows_target()?;
    let version = version::current(root)?;
    let release = build_student(root, crash_on_start)?;

    let files: Vec<(String, Vec<u8>)> = REQUIRED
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
    let test = if crash_on_start { "-crashtest" } else { "" };
    let target = dist.join(format!("linor-student-{version}{test}.{UPDATE_EXTENSION}"));
    write_package(File::create(&target)?, &key, &manifest, &files)?;

    verify_package(File::open(&target)?, &[key.public()], None, None)?;
    let size = std::fs::metadata(&target)?.len();
    ensure!(size <= UPDATE_MAX_BYTES, "the package is too large: {size}");
    println!("{}", target.display());
    record(root, &target)?;
    if crash_on_start {
        eprintln!("warning: test package, its agent crashes on purpose");
    }
    warn_gnu(STUDENT_UI_EXE);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "a long password";

    #[test]
    fn key_is_written_once_and_outside_the_repository() {
        let root = crate::repo_root().unwrap();
        assert!(write_key(&root, &root.join("x.key"), PASSWORD).is_err());
        assert!(!root.join("x.key").exists());
        let name = format!("linor-release-{}.key", std::process::id());
        let out = std::env::temp_dir().join(name);
        assert!(write_key(&root, &out, "short").is_err());
        write_key(&root, &out, PASSWORD).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let file: KeyFile = serde_json::from_str(&text).unwrap();
        assert!(!text.contains(&*file.decrypt(PASSWORD).unwrap().seed_hex()));
        assert!(write_key(&root, &out, PASSWORD).is_err());
        assert_eq!(std::fs::read_to_string(&out).unwrap(), text);
        std::fs::remove_file(&out).unwrap();
    }
}
