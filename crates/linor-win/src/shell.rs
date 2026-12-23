//! Opening sites, programs and folders for the user who runs this process.

use crate::error::{Result, WinError};
use crate::util::wide;
use std::path::Path;
use windows::core::{w, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn execute(file: &str, args: Option<&str>, dir: Option<&Path>) -> Result<()> {
    let file = wide(file);
    let args = args.map(wide);
    let dir = dir.map(wide);
    let text = |t: &Option<Vec<u16>>| t.as_ref().map_or(PCWSTR::null(), |t| PCWSTR(t.as_ptr()));
    // SAFETY: all strings are zero-terminated and live until the call returns.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(file.as_ptr()),
            text(&args),
            text(&dir),
            SW_SHOWNORMAL,
        )
    };
    // Up to 32 it is an error code and not a handle.
    match result.0 as usize {
        code @ 0..=32 => Err(WinError::Other(format!("ShellExecuteW: {code}"))),
        _ => Ok(()),
    }
}

/// Opens a site in the default browser. Anything but `http` and `https` is refused: the shell
/// would run programs, too.
pub fn open_url(url: &str) -> Result<()> {
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("https://") && !lower.starts_with("http://") {
        return Err(WinError::Other("not a site".into()));
    }
    execute(url, None, None)
}

/// Starts a program in its own folder.
pub fn run_program(path: &Path, args: &str) -> Result<()> {
    if !path.is_file() {
        return Err(WinError::Other(format!("{} is missing", path.display())));
    }
    let args = (!args.is_empty()).then_some(args);
    execute(&path.to_string_lossy(), args, path.parent())
}

/// Shows a folder in Explorer.
pub fn open_dir(path: &Path) -> Result<()> {
    if !path.is_dir() {
        return Err(WinError::Other(format!("{} is missing", path.display())));
    }
    execute(&path.to_string_lossy(), None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sites_and_existing_files() {
        for bad in [
            "calc.exe",
            "file:///c:/windows",
            r"C:\Windows",
            "ms-settings:",
        ] {
            assert!(open_url(bad).is_err(), "{bad}");
        }
        assert!(run_program(Path::new(r"C:\no\such.exe"), "").is_err());
        assert!(run_program(&std::env::temp_dir(), "").is_err());
        assert!(open_dir(Path::new(r"C:\no\such")).is_err());
    }
}
