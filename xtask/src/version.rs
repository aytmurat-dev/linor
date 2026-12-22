//! `cargo xtask set-version`: one version in every place (C.5).

use anyhow::{ensure, Context, Result};
use std::path::Path;
use std::process::Command;

/// Files with a JSON `version` field. Missing ones belong to later phases.
const JSON_FILES: [&str; 3] = [
    "apps/student/ui/src-tauri/tauri.conf.json",
    "apps/teacher/src-tauri/tauri.conf.json",
    "extension/manifest.json",
];

pub fn valid(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    let number = |p: &&str| {
        p.parse::<u16>().is_ok()
            && p.bytes().all(|b| b.is_ascii_digit())
            && (p.len() == 1 || !p.starts_with('0'))
    };
    parts.len() == 3 && parts.iter().all(number)
}

/// Replaces the value of the first line that starts with `prefix` and holds a quoted value.
/// The rest of the file stays byte for byte the same.
fn replace_line(text: &str, prefix: &str, version: &str) -> Option<String> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if let Some(rest) = line.trim_start().strip_prefix(prefix) {
            let value_at = offset + line.len() - rest.len();
            let open = rest.find('"')?;
            let len = rest[open + 1..].find('"')?;
            let start = value_at + open + 1;
            return Some(format!(
                "{}{version}{}",
                &text[..start],
                &text[start + len..]
            ));
        }
        offset += line.len();
    }
    None
}

fn change(path: &Path, prefix: &str, version: &str) -> Result<()> {
    let name = path.display();
    let text = std::fs::read_to_string(path).with_context(|| name.to_string())?;
    let new =
        replace_line(&text, prefix, version).with_context(|| format!("{name}: no version"))?;
    std::fs::write(path, new).with_context(|| name.to_string())
}

/// Version of the workspace.
pub fn current(root: &Path) -> Result<String> {
    let text = std::fs::read_to_string(root.join("Cargo.toml"))?;
    text.lines()
        .find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"'))
        .map(str::to_owned)
        .context("Cargo.toml: no version")
}

pub fn set(root: &Path, version: &str) -> Result<()> {
    ensure!(valid(version), "the version must look like 1.2.3");
    change(&root.join("Cargo.toml"), "version =", version)?;
    for file in JSON_FILES {
        let path = root.join(file);
        if path.exists() {
            change(&path, "\"version\":", version)?;
        }
    }
    let status = Command::new("cargo")
        .args(["check", "--workspace"])
        .current_dir(root)
        .status()?;
    ensure!(status.success(), "cargo check failed");
    println!("version {version}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        for ok in ["0.1.0", "10.20.30"] {
            assert!(valid(ok), "{ok}");
        }
        for bad in [
            "1.0", "1.0.0.0", "v1.0.0", "1.0.0-a", "01.0.0", "1.+1.0", "",
        ] {
            assert!(!valid(bad), "{bad}");
        }
    }

    #[test]
    fn only_the_value_changes() {
        let toml = "[workspace.package]\r\nversion = \"0.0.0\"\r\nedition = \"2021\"\r\n";
        let got = replace_line(toml, "version =", "0.1.0").unwrap();
        assert_eq!(got, toml.replace("0.0.0", "0.1.0"));
        let json = "{\n  \"version\": \"0.0.0\",\n  \"x\": 1\n}\n";
        let got = replace_line(json, "\"version\":", "1.2.3").unwrap();
        assert_eq!(got, json.replace("0.0.0", "1.2.3"));
        assert_eq!(replace_line("a = 1\n", "version =", "1.2.3"), None);
    }
}
