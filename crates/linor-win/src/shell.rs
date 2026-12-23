//! Opening things the way a double click does.

use crate::error::{Ctx, Result, WinError};
use crate::util::{wide, ComThread};
use std::ffi::{OsStr, OsString};
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Opens a folder in Explorer.
pub fn open(target: impl AsRef<OsStr>) -> Result<()> {
    execute(target.as_ref(), None, None)
}

/// Opens an address in the default browser.
pub fn open_url(url: &str) -> Result<()> {
    open(url)
}

/// Starts a program in its own folder; `args` is the rest of the command line.
pub fn run(program: &Path, args: &str) -> Result<()> {
    execute(program.as_os_str(), Some(args), program.parent())
}

fn execute(target: &OsStr, args: Option<&str>, dir: Option<&Path>) -> Result<()> {
    let target: OsString = target.to_owned();
    let (args, dir) = (args.map(wide), dir.map(wide));
    // Extensions of the shell want a COM thread, which the callers do not have.
    let call = move || {
        let _com = ComThread::new();
        let target = wide(target);
        let text = |t: &Option<Vec<u16>>| t.as_ref().map_or(PCWSTR::null(), |t| PCWSTR(t.as_ptr()));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: u32::try_from(size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0),
            // The thread ends right after the call, and nobody could answer an error window.
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpFile: PCWSTR(target.as_ptr()),
            lpParameters: text(&args),
            lpDirectory: text(&dir),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: `cbSize` is set; the texts are zero-terminated and live until the end.
        unsafe { ShellExecuteExW(&mut info) }.ctx("ShellExecuteExW")
    };
    let done = std::thread::spawn(call).join();
    done.map_err(|_| WinError::Other("the shell thread has failed".into()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_runs_and_a_missing_one_is_an_error() {
        let file = std::env::temp_dir().join(format!("linor shell {}", std::process::id()));
        let cmd = crate::proc::system_exe("cmd.exe");
        run(&cmd, &format!("/c echo 1> \"{}\"", file.display())).unwrap();
        for _ in 0..100 {
            if file.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        std::fs::remove_file(&file).unwrap();
        assert!(run(Path::new(r"C:\no\such.exe"), "").is_err());
        assert!(open(r"C:\no\such\folder").is_err());
    }
}
