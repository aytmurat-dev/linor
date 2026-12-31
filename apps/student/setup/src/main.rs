#![forbid(unsafe_code)]
#![cfg_attr(not(windows), allow(dead_code))]
//! Installer of the student programs (Stage 1.7).

mod check;
mod color;
mod fail;
mod pair;
mod payload;
mod room;
#[cfg(windows)]
mod win;

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "linor-student-setup", version, disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Install or update the student programs.
    Install(InstallArgs),
    /// Remove the student programs.
    Uninstall {
        /// Keep the data directory.
        #[arg(long)]
        keep_data: bool,
        #[arg(long, hide = true)]
        from_temp: bool,
    },
    /// Take the write filter off without the application of the teacher.
    Thaw,
    /// Print every command and exit code.
    Help,
    /// Save the logs and a summary into one zip file.
    Diag { file: Option<PathBuf> },
    /// Show what is installed.
    Status,
    /// Bind the computer to a room.
    ImportRoom {
        file: PathBuf,
        /// Code of the organization; without it the program asks.
        #[arg(long)]
        org: Option<String>,
    },
    /// Prepare this computer for a disk image that other computers will get.
    PrepareImage,
    /// Bind the computer to a room with the code that the teacher application shows.
    Pair,
    /// Replace the additional LAN ranges; without arguments the list becomes empty.
    SetLanRanges { ranges: Vec<String> },
}

#[derive(Args, Default, Debug)]
struct InstallArgs {
    /// Room file (.lnrroom).
    #[arg(long)]
    room: Option<PathBuf>,
    /// Code of the organization that the room file must belong to.
    #[arg(long, requires = "room")]
    org: Option<String>,
    /// Ask for the code of the room at the end.
    #[arg(long, conflicts_with_all = ["room", "quiet"])]
    pair: bool,
    /// Additional LAN range, for example 192.0.2.0/24.
    #[arg(long = "lan-range")]
    lan_ranges: Vec<String>,
    /// Print only errors and the final summary, and never ask.
    #[arg(long)]
    quiet: bool,
    /// Do not offer to restart.
    #[arg(long)]
    no_reboot: bool,
    /// Install over a newer version.
    #[arg(long)]
    force: bool,
}

fn main() {
    #[cfg(windows)]
    let _ = linor_win::process::restrict_dll_search();
    std::process::exit(start());
}

/// Returns the exit code.
fn start() -> i32 {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            // clap would use 2, which means "no administrator rights" here.
            return if e.use_stderr() { fail::OTHER } else { 0 };
        }
    };
    run(cli.cmd)
}

#[cfg(windows)]
fn run(cmd: Option<Cmd>) -> i32 {
    if matches!(cmd, Some(Cmd::Help)) {
        println!("{}", fail::text("setup.help", &[]));
        return 0;
    }
    let mut pause = cmd.is_none();
    // The window of the copy that removes the programs closes at once.
    let copy = matches!(
        cmd,
        Some(Cmd::Uninstall {
            from_temp: true,
            ..
        })
    );
    let code = match win::run(cmd) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("\n{}", color::error(&e.text));
            tracing::error!(code = e.code, "{}", e.text);
            pause |= copy;
            e.code
        }
    };
    if pause {
        println!("\n{}", fail::text("setup.press_enter", &[]));
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    code
}

#[cfg(not(windows))]
fn run(_cmd: Option<Cmd>) -> i32 {
    eprintln!("this program runs only on Windows");
    fail::BAD_WINDOWS
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn help_names_every_command_and_code() {
        let help = fail::text("setup.help", &[]);
        for cmd in Cli::command().get_subcommands() {
            let line = format!("\n  {}", cmd.get_name());
            assert!(help.contains(&line), "{line}");
        }
        for code in [0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 3010] {
            assert!(help.contains(&format!("\n  {code} ")), "{code}");
        }
    }
}
