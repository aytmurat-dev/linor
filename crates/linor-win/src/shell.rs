//! Opening things the way a double click does.

use crate::error::{Result, WinError};
use crate::util::wide;
use std::ffi::OsStr;
use windows::core::{w, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Opens a folder in Explorer or an address in the default browser.
pub fn open(target: impl AsRef<OsStr>) -> Result<()> {
    let target = wide(target);
    // SAFETY: both texts are zero-terminated and live until the call returns.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // By its contract the value is a number, and more than 32 means success.
    match result.0 as usize {
        0..=32 => Err(WinError::Other(format!("ShellExecuteW: {:?}", result.0))),
        _ => Ok(()),
    }
}
