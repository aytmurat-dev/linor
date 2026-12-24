//! `cargo xtask sign` and the signing of the packages (8.6.2).

use crate::package::run;
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Thumbprint of a certificate in the store of the current user. A file with a password would
/// put the password on the command line.
const CERT_VAR: &str = "LINOR_SIGN_CERT";
const TIMESTAMP_URL: &str = "http://timestamp.digicert.com";
const KITS: &str = r"C:\Program Files (x86)\Windows Kits\10\bin";

fn thumbprint(text: &str) -> Result<String> {
    let plain: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    ensure!(
        plain.len() == 40 && plain.bytes().all(|b| b.is_ascii_hexdigit()),
        "{CERT_VAR} must be the SHA-1 thumbprint of the certificate (40 hexadecimal digits)"
    );
    Ok(plain.to_uppercase())
}

/// `None`: the packages stay without a signature.
pub fn certificate() -> Result<Option<String>> {
    match std::env::var(CERT_VAR) {
        Ok(text) if !text.trim().is_empty() => Ok(Some(thumbprint(&text)?)),
        _ => Ok(None),
    }
}

fn arguments(cert: &str, files: &[PathBuf]) -> Vec<String> {
    let fixed = [
        "sign",
        "/fd",
        "SHA256",
        "/td",
        "SHA256",
        "/tr",
        TIMESTAMP_URL,
        "/sha1",
        cert,
    ];
    let files = files.iter().map(|f| f.display().to_string());
    fixed.map(String::from).into_iter().chain(files).collect()
}

/// The newest one of the Windows SDK, otherwise the one in PATH.
fn signtool() -> String {
    let version = |dir: &Path| -> Vec<u32> {
        let name = dir.file_name().unwrap_or_default().to_string_lossy();
        name.split('.').filter_map(|n| n.parse().ok()).collect()
    };
    let dirs = std::fs::read_dir(KITS).into_iter().flatten().flatten();
    let found = dirs
        .map(|entry| entry.path())
        .filter(|dir| dir.join(r"x64\signtool.exe").is_file())
        .max_by_key(|dir| version(dir));
    match found {
        Some(dir) => dir.join(r"x64\signtool.exe").display().to_string(),
        None => "signtool.exe".into(),
    }
}

pub fn sign(root: &Path, files: &[PathBuf]) -> Result<()> {
    let cert = certificate()?.with_context(|| format!("{CERT_VAR} is not set"))?;
    let args = arguments(&cert, files);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run(root, &signtool(), &args, &[])?;
    verify(root, files)
}

/// Requires a signature that Windows trusts, unless no certificate is given.
pub fn verify(root: &Path, files: &[PathBuf]) -> Result<()> {
    if certificate()?.is_none() {
        return Ok(());
    }
    let files: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    let mut args = vec!["verify", "/pa", "/all"];
    args.extend(files.iter().map(String::as_str));
    run(root, &signtool(), &args, &[])
}

/// Signs the files of a package when a certificate is given.
pub fn sign_package(root: &Path, files: &[PathBuf]) -> Result<()> {
    if certificate()?.is_none() {
        eprintln!("warning: {CERT_VAR} is not set, the programs are not signed");
        return Ok(());
    }
    sign(root, files)
}

/// Tauri signs the program, its uninstaller and the installer in the right order.
pub fn tauri_config(cert: &str) -> Value {
    json!({"bundle": {"windows": {
        "certificateThumbprint": cert,
        "digestAlgorithm": "sha256",
        "timestampUrl": TIMESTAMP_URL,
        "tsp": true,
    }}})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_of_signtool() {
        let cert = thumbprint("01 23456789abcdef 0123456789abcdef 01234567\n").unwrap();
        assert_eq!(cert, "0123456789ABCDEF0123456789ABCDEF01234567");
        let args = arguments(&cert, &["a b.exe".into(), "c.exe".into()]).join("|");
        assert_eq!(
            args,
            "sign|/fd|SHA256|/td|SHA256|/tr|http://timestamp.digicert.com|/sha1|\
             0123456789ABCDEF0123456789ABCDEF01234567|a b.exe|c.exe"
        );
        for wrong in ["", "C:\\key.pfx", "0123", &"g".repeat(40)] {
            assert!(thumbprint(wrong).is_err(), "{wrong}");
        }
    }
}
