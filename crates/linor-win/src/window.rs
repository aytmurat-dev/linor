//! The window in use and the time since the last input.

use crate::process::process_exe_path;
use crate::util::from_wide;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveWindow {
    /// File name of the program in small letters.
    pub exe: String,
    pub title: String,
    pub pid: u32,
}

/// `None` when no window of this desktop is in use, for example during a lock.
pub fn active_window() -> Option<ActiveWindow> {
    let mut pid = 0u32;
    let mut text = [0u16; 512];
    // SAFETY: a window that closes meanwhile only makes the calls fail; both buffers are
    // valid for the whole call.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() || GetWindowThreadProcessId(window, Some(&mut pid)) == 0 {
            return None;
        }
        GetWindowTextW(window, &mut text);
    }
    let path = process_exe_path(pid).ok()?;
    Some(ActiveWindow {
        exe: path.file_name()?.to_string_lossy().to_lowercase(),
        title: from_wide(&text),
        pid,
    })
}

/// Milliseconds since the last key or mouse event of this session.
pub fn idle_ms() -> Option<u32> {
    let mut info = LASTINPUTINFO {
        cbSize: u32::try_from(size_of::<LASTINPUTINFO>()).unwrap_or(8),
        dwTime: 0,
    };
    // SAFETY: `cbSize` is set and `info` receives the result.
    let now = unsafe {
        if !GetLastInputInfo(&mut info).as_bool() {
            return None;
        }
        GetTickCount()
    };
    // Both counters start again after 49 days.
    Some(now.wrapping_sub(info.dwTime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_do_not_fail() {
        if let Some(window) = active_window() {
            assert_eq!(window.exe, window.exe.to_lowercase());
            assert!(window.pid != 0);
        }
        let _ = idle_ms();
    }
}
