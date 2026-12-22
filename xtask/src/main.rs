#![forbid(unsafe_code)]
//! Build and packaging tasks (`cargo xtask <command>`).

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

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
    },
    /// Build .fst files from domain lists.
    BuildLists,
    /// Set the version everywhere.
    SetVersion { version: String },
    /// Generate uz-Cyrl.json from uz-Latn.json.
    Translit,
}

fn main() -> ExitCode {
    let _ = Cli::parse();
    eprintln!("not implemented yet");
    ExitCode::from(1)
}
