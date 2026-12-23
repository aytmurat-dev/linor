#![forbid(unsafe_code)]
//! Build and packaging tasks (`cargo xtask <command>`).

mod dev;
mod gen_ts;
mod package;
mod screen;
mod update;
mod version;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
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
    /// Build .fst files from domain lists.
    BuildLists,
    /// Set the version everywhere.
    SetVersion { version: String },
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
        Cmd::SetVersion { version } => version::set(&root, &version),
        _ => bail!("not implemented yet"),
    }
}
