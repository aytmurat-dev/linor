//! What makes a package a release: the keys, the certificate, the commit it was built from.

use crate::sign::certificate;
use anyhow::{ensure, Context, Result};
use linor_core::consts::{RELEASE_PKS, SUPPORT_CONTACT};
use linor_core::update::describe;
use std::path::Path;
use std::process::Command;

const SUMS: &str = "SHA256SUMS";

/// Short name of the commit for the logs; `+`: with changes that are not in it.
pub fn commit(root: &Path) -> Result<String> {
    let commit = git(root, &["rev-parse", "--short=10", "HEAD"])?;
    let clean = git(root, &["status", "--porcelain"])?.is_empty();
    Ok(format!("{commit}{}", if clean { "" } else { "+" }))
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").args(args).current_dir(root).output();
    let out = out.context("git")?;
    ensure!(out.status.success(), "git {} failed", args.join(" "));
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Text of a file in the last commit.
pub fn committed(root: &Path, file: &str) -> Result<String> {
    git(root, &["show", &format!("HEAD:{file}")])
}

/// Stops a release that computers could not update, that nobody could trust or repeat.
pub fn require_release(root: &Path, unsigned: bool) -> Result<()> {
    if unsigned {
        eprintln!("warning: a build for tests, do not install it in a classroom");
        return Ok(());
    }
    ensure!(
        !RELEASE_PKS.is_empty(),
        "RELEASE_PKS is empty: computers with this build could never be updated \
         (docs/RELEASE.md; --unsigned for tests)"
    );
    ensure!(
        !SUPPORT_CONTACT.is_empty(),
        "SUPPORT_CONTACT is empty: schools could not reach anybody (docs/BLOCKERS.md, B-11)"
    );
    ensure!(
        certificate()?.is_some(),
        "LINOR_SIGN_CERT is not set: the programs would not be signed (--unsigned for tests)"
    );
    let changes = git(root, &["status", "--porcelain"])?;
    ensure!(changes.is_empty(), "commit these changes first:\n{changes}");
    Ok(())
}

/// Writes the hash of a package to `dist/SHA256SUMS`, next to the commit it was built from.
pub fn record(root: &Path, file: &Path) -> Result<()> {
    let dist = root.join("dist");
    let commit = git(root, &["rev-parse", "HEAD"])?;
    let dirty = !git(root, &["status", "--porcelain"])?.is_empty();
    let head = format!(
        "# commit {commit}{}",
        if dirty { " with changes" } else { "" }
    );
    let bytes = std::fs::read(file).with_context(|| file.display().to_string())?;
    let name = file.strip_prefix(&dist).unwrap_or(file);
    let name = name.display().to_string().replace('\\', "/");
    let sums = dist.join(SUMS);
    let old = std::fs::read_to_string(&sums).unwrap_or_default();
    let new = with_sum(&old, &head, &name, &describe(&name, &bytes).sha256);
    std::fs::write(&sums, new).with_context(|| sums.display().to_string())
}

/// Files of another commit are forgotten.
fn with_sum(old: &str, head: &str, name: &str, sha256: &str) -> String {
    let mut old = old.lines();
    let same = old.next() == Some(head);
    let mut lines: Vec<String> = old
        .filter(|line| same && line.split_once("  ").is_some_and(|(_, n)| n != name))
        .map(str::to_owned)
        .collect();
    lines.push(format!("{sha256}  {name}"));
    format!("{head}\n{}\n", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_belong_to_one_commit() {
        let one = with_sum("", "# commit a", "x.exe", "11");
        let two = with_sum(&one, "# commit a", "y.exe", "22");
        assert_eq!(two, "# commit a\n11  x.exe\n22  y.exe\n");
        let again = with_sum(&two, "# commit a", "x.exe", "33");
        assert_eq!(again, "# commit a\n22  y.exe\n33  x.exe\n");
        assert_eq!(
            with_sum(&two, "# commit b", "x.exe", "4"),
            "# commit b\n4  x.exe\n"
        );
    }

    #[test]
    fn a_release_needs_the_keys() {
        let root = crate::repo_root().unwrap();
        assert!(require_release(&root, true).is_ok());
        if RELEASE_PKS.is_empty() {
            assert!(require_release(&root, false).is_err());
        }
    }
}
