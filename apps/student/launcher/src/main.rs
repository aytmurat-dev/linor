#![forbid(unsafe_code)]
//! Windows service that keeps the agent running.

#[cfg_attr(not(windows), allow(dead_code))]
mod backoff;
#[cfg(windows)]
mod service;
#[cfg_attr(not(windows), allow(dead_code))]
mod versions;
#[cfg(windows)]
mod watchdog;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "linor-launcher")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run as the service (started by the service manager).
    Service,
    /// Start a stopped service and open the internet when the agent is dead (scheduled task).
    Watchdog,
    /// Ask the agent for the maintenance window (scheduled task).
    Maintenance,
    /// Register the service.
    InstallService,
    /// Stop and delete the service.
    RemoveService,
    /// Print the version.
    Version,
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Version => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        cmd => run(&cmd),
    }
}

#[cfg(windows)]
fn run(cmd: &Cmd) -> Result<()> {
    let _ = linor_win::process::restrict_dll_search();
    match cmd {
        Cmd::Service => service::run()?,
        Cmd::Watchdog => watchdog::run()?,
        Cmd::Maintenance => {
            let file = linor_win::paths::data_dir()
                .join(linor_core::consts::TMP_DIR)
                .join(linor_core::consts::MAINT_REQUEST_FILE);
            std::fs::write(file, "")?;
        }
        Cmd::InstallService => linor_win::service::install(&std::env::current_exe()?)?,
        Cmd::RemoveService => linor_win::service::remove(std::time::Duration::from_secs(20))?,
        Cmd::Version => {}
    }
    Ok(())
}

#[cfg(not(windows))]
fn run(_cmd: &Cmd) -> Result<()> {
    anyhow::bail!("this program runs only on Windows")
}
