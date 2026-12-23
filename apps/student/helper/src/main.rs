#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]
//! The only SYSTEM process inside the user session. Rules (1.5.14):
//!
//! - It creates no window, dialog or tray icon on the `Default` desktop. Its only window is
//!   on the `LinorLock` desktop.
//! - The window procedure only paints; everything else goes to `DefWindowProcW`. The window
//!   has no buttons and no text fields.
//! - Commands come only from the `linor-helper` pipe.
//! - It opens no files (therefore it has no log), starts no programs and uses no network.
//! - DLLs are loaded only from System32; the current directory is System32; the environment
//!   is inherited from the agent, not from the user.
//! - Text that a user controls (window titles, program names) is only passed on as data and
//!   is cut to 260 characters.

#[cfg(windows)]
mod client;
#[cfg(windows)]
mod screen;
#[cfg(windows)]
mod tools;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let mut args = std::env::args().skip(1);
    #[cfg(feature = "dev-tools")]
    if let (Some("--dump-thumb"), Some(file)) =
        (std::env::args().nth(1).as_deref(), std::env::args().nth(2))
    {
        return match client::dump_thumb(&file) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        };
    }
    let (Some("--pipe"), Some(pipe)) = (args.next().as_deref(), args.next()) else {
        return std::process::ExitCode::from(2);
    };
    match client::run(&pipe) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(_) => std::process::ExitCode::FAILURE,
    }
}

#[cfg(not(windows))]
fn main() {}
