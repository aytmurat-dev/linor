#![forbid(unsafe_code)]
//! Agent process, started by the launcher.

use clap::Parser;

#[derive(Parser)]
#[command(name = "linor-agent", version)]
struct Cli {
    /// Also print the log to the console.
    #[arg(long)]
    console: bool,
    /// Event that asks the agent to stop; the launcher passes the name it created.
    #[arg(long, default_value = linor_core::consts::STOP_EVENT)]
    stop_event: String,
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let _ = linor_win::process::restrict_dll_search();
    let code = linor_agent::win::service::run(cli.console, &cli.stop_event)?;
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() -> anyhow::Result<()> {
    let Cli { .. } = Cli::parse();
    anyhow::bail!("this program runs only on Windows")
}
