#![forbid(unsafe_code)]
//! Build and packaging tasks (`cargo xtask <command>`).

mod dev;
mod gen_ts;
mod licenses;
mod package;
mod screen;
mod sign;
mod translit;
mod update;
mod version;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use linor_core::lists::{build_fst, parse_domain_list, CategoryList};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "xtask")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Generate TypeScript types from linor-core.
    GenTs,
    /// Build the student installer.
    PackageStudent,
    /// Build the teacher installer.
    PackageTeacher,
    /// Build and sign an update package.
    PackageUpdate {
        #[arg(long)]
        key: PathBuf,
        /// Only for the rollback test: the agent ends two seconds after its start.
        #[arg(long)]
        crash_on_start: bool,
    },
    /// Create the key that signs update packages.
    ReleaseKeygen {
        #[arg(long)]
        out: PathBuf,
    },
    /// Build a .fst file from a domain list.
    BuildLists {
        #[arg(long = "in")]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Set the version everywhere.
    SetVersion { version: String },
    /// Sign programs with the certificate named by LINOR_SIGN_CERT.
    Sign {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Generate THIRD_PARTY.md from the packages that the programs use.
    Licenses,
    /// Generate uz-Cyrl.json from uz-Latn.json.
    Translit,
    /// Development-only commands.
    #[command(subcommand)]
    Dev(dev::DevCmd),
}

/// Repository root: the parent of this crate.
fn repo_root() -> Result<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .context("repository root")
}

fn build_list(input: &Path, out: &Path) -> Result<()> {
    let text = std::fs::read(input).with_context(|| input.display().to_string())?;
    let list = parse_domain_list(&String::from_utf8_lossy(&text));
    let bytes = build_fst(list.domains)?;
    std::fs::write(out, &bytes).with_context(|| out.display().to_string())?;
    let count = CategoryList::from_bytes(bytes)?.len();
    println!("{}: {count} domains, {} bad lines", out.display(), list.bad);
    Ok(())
}

fn main() -> Result<()> {
    let root = repo_root()?;
    match Cli::parse().cmd {
        Cmd::GenTs => gen_ts::run(&root),
        Cmd::Dev(cmd) => dev::run(cmd),
        Cmd::PackageStudent => package::student(&root),
        Cmd::PackageTeacher => package::teacher(&root),
        Cmd::PackageUpdate {
            key,
            crash_on_start,
        } => update::package(&root, &key, crash_on_start),
        Cmd::ReleaseKeygen { out } => update::keygen(&root, &out),
        Cmd::Sign { files } => sign::sign(&root, &files),
        Cmd::SetVersion { version } => version::set(&root, &version),
        Cmd::BuildLists { input, out } => build_list(&input, &out),
        Cmd::Licenses => licenses::run(&root),
        Cmd::Translit => translit::run(&root),
    }
}
