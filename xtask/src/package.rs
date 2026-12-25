//! `cargo xtask package-student` and `package-teacher`.

use crate::release::{commit, record, require_release};
use crate::sign::{certificate, sign_package, tauri_config, verify};
use crate::version;
use anyhow::{bail, ensure, Context, Result};
use linor_core::consts::{
    AGENT_EXE, HELPER_EXE, LAUNCHER_EXE, NMH_EXE, SETUP_EXE, STUDENT_UI_EXE, TEACHER_EXE,
};
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const PROGRAMS: [&str; 5] = [LAUNCHER_EXE, AGENT_EXE, HELPER_EXE, STUDENT_UI_EXE, NMH_EXE];

/// The flags of `.cargo/config.toml`, which `CARGO_ENCODED_RUSTFLAGS` replaces.
const RUST_FLAGS: [&str; 4] = [
    "-C",
    "target-feature=+crt-static",
    "-C",
    "link-arg=/DEPENDENTLOADFLAG:0x800",
];

/// Home directory of the person who builds.
fn home() -> Result<String> {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .context("home directory")
}

/// Compiler flags of a release: the programs must not carry the name of the person who builds
/// them (H03-06). The separator allows spaces in the path.
fn release_flags() -> Result<String> {
    let mut flags: Vec<String> = Vec::new();
    // The GNU toolchain (test builds) does not know the MSVC flags.
    if !std::env::var("CARGO_BUILD_TARGET").is_ok_and(|t| t.ends_with("-gnu")) {
        flags.extend(RUST_FLAGS.map(Into::into));
    }
    flags.push(format!("--remap-path-prefix={}=~", home()?));
    Ok(flags.join("\x1f"))
}

/// Fails when a finished program still names the home directory.
fn check_names(name: &str, bytes: &[u8]) -> Result<()> {
    let home = home()?;
    for text in [home.clone(), home.replace('\\', "/")] {
        ensure!(
            !bytes.windows(text.len()).any(|w| w == text.as_bytes()),
            "{name} contains the path of the home directory"
        );
    }
    Ok(())
}

/// Runs a command of the repository root and requires success.
pub fn run(root: &Path, program: &str, args: &[&str], env: &[(&str, &Path)]) -> Result<()> {
    println!("==> {program} {}", args.join(" "));
    // pnpm is a script on Windows, so it needs the command interpreter.
    let mut command = if cfg!(windows) && program == "pnpm" {
        let mut cmd = Command::new("cmd");
        cmd.args(["/c", program]);
        cmd
    } else {
        Command::new(program)
    };
    let status = command
        .args(args)
        .envs(env.iter().copied())
        .env("LINOR_COMMIT", commit(root)?)
        .current_dir(root)
        .status()
        .with_context(|| program.to_owned())?;
    ensure!(status.success(), "{program} failed: {status}");
    Ok(())
}

/// Directory of the release programs, also when `CARGO_BUILD_TARGET` selects a target.
pub fn release_dir(root: &Path) -> PathBuf {
    let target = root.join("target");
    match std::env::var_os("CARGO_BUILD_TARGET").filter(|t| !t.is_empty()) {
        Some(triple) => target.join(triple).join("release"),
        None => target.join("release"),
    }
}

/// The packages contain Windows programs.
pub fn require_windows_target() -> Result<()> {
    let triple = std::env::var("CARGO_BUILD_TARGET").unwrap_or_default();
    if !cfg!(windows) && !triple.contains("windows") {
        bail!("run this on Windows or set CARGO_BUILD_TARGET to a Windows target");
    }
    Ok(())
}

pub fn warn_gnu(program: &str) {
    if std::env::var("CARGO_BUILD_TARGET").is_ok_and(|t| t.ends_with("-gnu")) {
        eprintln!(
            "warning: test build. With the GNU toolchain {program} needs WebView2Loader.dll, \
             which is not in the package. Use the MSVC target for release."
        );
    }
}

/// The libraries are exactly the ones of the lock files; a difference stops the build.
fn locked(root: &Path) -> Result<()> {
    run(root, "pnpm", &["install", "--frozen-lockfile"], &[])?;
    let tree = ["tree", "--locked", "-p", "xtask", "--depth", "0"];
    run(root, "cargo", &tree, &[])
}

/// Builds and signs the release programs of the student computer.
pub fn build_student(root: &Path, crash_on_start: bool) -> Result<PathBuf> {
    require_windows_target()?;
    locked(root)?;
    run(
        root,
        "pnpm",
        &["--filter", "linor-student-ui", "build"],
        &[],
    )?;
    let packages = [
        "-p",
        "linor-launcher",
        "-p",
        "linor-agent",
        "-p",
        "linor-helper",
        "-p",
        "linor-nmh",
    ];
    let mut args = vec!["build", "--release", "--locked"];
    args.extend(packages);
    if crash_on_start {
        args.extend(["--features", "linor-agent/crash_on_start"]);
    }
    let flags = release_flags()?;
    let flags = ("CARGO_ENCODED_RUSTFLAGS", Path::new(&flags));
    run(root, "cargo", &args, &[flags])?;
    let ui = [
        "build",
        "--release",
        "--locked",
        "-p",
        "linor-student-ui",
        "--features",
        "custom-protocol",
    ];
    run(root, "cargo", &ui, &[flags])?;
    let release = release_dir(root);
    sign_package(root, &PROGRAMS.map(|name| release.join(name)))?;
    Ok(release)
}

pub fn student(root: &Path, unsigned: bool) -> Result<()> {
    require_release(root, unsigned)?;
    let release = build_student(root, false)?;
    let dist = root.join("dist").join("student");
    std::fs::create_dir_all(&dist)?;
    let payload = dist.join("payload.zip");
    write_payload(&payload, &release, &version::current(root)?)?;
    let setup = [
        "build",
        "--release",
        "--locked",
        "-p",
        "linor-student-setup",
    ];
    let flags = release_flags()?;
    let flags = ("CARGO_ENCODED_RUSTFLAGS", Path::new(&flags));
    run(root, "cargo", &setup, &[("LINOR_PAYLOAD", &payload), flags])?;
    check_names(SETUP_EXE, &std::fs::read(release.join(SETUP_EXE))?)?;
    let target = dist.join(SETUP_EXE);
    std::fs::copy(release.join(SETUP_EXE), &target).context(SETUP_EXE)?;
    sign_package(root, std::slice::from_ref(&target))?;
    record(root, &target)?;
    println!("{}", target.display());
    warn_gnu(STUDENT_UI_EXE);
    Ok(())
}

pub fn teacher(root: &Path, unsigned: bool) -> Result<()> {
    require_release(root, unsigned)?;
    require_windows_target()?;
    locked(root)?;
    run(root, "pnpm", &["--filter", "linor-teacher", "build"], &[])?;
    let bundles = release_dir(root).join("bundle").join("nsis");
    // Installers of earlier versions must not be taken for the new one.
    if bundles.exists() {
        std::fs::remove_dir_all(&bundles)?;
    }
    let mut args = vec!["--filter", "linor-teacher", "exec", "tauri", "build"];
    let triple = std::env::var("CARGO_BUILD_TARGET").unwrap_or_default();
    if !triple.is_empty() {
        args.extend(["--target", &triple]);
    }
    let config = root.join("target").join("sign.json");
    let config_arg = config.display().to_string();
    if let Some(cert) = certificate()? {
        std::fs::write(&config, tauri_config(&cert).to_string())?;
        args.extend(["--config", &config_arg]);
    } else {
        eprintln!("warning: the installer is not signed");
    }
    let flags = release_flags()?;
    let flags = ("CARGO_ENCODED_RUSTFLAGS", Path::new(&flags));
    run(root, "pnpm", &args, &[flags])?;
    // The installer is compressed, so the program is checked before it.
    let program = release_dir(root).join(TEACHER_EXE);
    check_names(TEACHER_EXE, &std::fs::read(program)?)?;

    let dist = root.join("dist").join("teacher");
    if dist.exists() {
        std::fs::remove_dir_all(&dist)?;
    }
    std::fs::create_dir_all(&dist)?;
    let mut copied = 0;
    for entry in std::fs::read_dir(&bundles).with_context(|| bundles.display().to_string())? {
        let path = entry?.path();
        if path.extension() == Some(OsStr::new("exe")) {
            let target = dist.join(path.file_name().context("file name")?);
            std::fs::copy(&path, &target)?;
            verify(root, std::slice::from_ref(&target))?;
            record(root, &target)?;
            println!("{}", target.display());
            copied += 1;
        }
    }
    ensure!(copied > 0, "no installer in {}", bundles.display());
    warn_gnu(TEACHER_EXE);
    Ok(())
}

fn write_payload(path: &Path, release: &Path, version: &str) -> Result<()> {
    let mut zip = ZipWriter::new(std::fs::File::create(path)?);
    let options = SimpleFileOptions::default();
    for name in PROGRAMS {
        let bytes = std::fs::read(release.join(name)).with_context(|| name.to_owned())?;
        check_names(name, &bytes)?;
        zip.start_file(name, options)?;
        zip.write_all(&bytes)?;
    }
    zip.start_file("version.txt", options)?;
    zip.write_all(version.as_bytes())?;
    zip.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_keeps_the_flags_of_the_configuration() {
        let config = include_str!("../../.cargo/config.toml");
        let line = format!("rustflags = {RUST_FLAGS:?}");
        assert!(config.contains(&line), "{line}");
        let home = home().unwrap();
        assert!(check_names("a.exe", format!("x{home}\\y").as_bytes()).is_err());
        check_names("a.exe", b"~\\.cargo").unwrap();
    }
}
