#![forbid(unsafe_code)]
//! Agent process, started by the launcher.

use clap::Parser;

#[derive(Parser)]
#[command(name = "linor-agent", version)]
struct Cli {
    /// Also print the log to the console.
    #[arg(long)]
    console: bool,
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    linor_agent::win::service::run(Cli::parse().console)
}

#[cfg(not(windows))]
fn main() -> anyhow::Result<()> {
    let _ = Cli::parse().console;
    anyhow::bail!("this program runs only on Windows")
}
