//! The window in use and the time since the last input.

use crate::process::process_exe_path;
use crate::util::from_wide;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    PostMessageW, WM_CLOSE,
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

/// Asks the windows of a program on this desktop to close.
pub fn close_windows(pids: &[u32]) {
    unsafe extern "system" fn visit(window: HWND, pids: LPARAM) -> BOOL {
        let mut pid = 0u32;
        // SAFETY: `pids` points to the slice below, which outlives the enumeration. A window
        // that closes meanwhile only makes the calls fail.
        unsafe {
            let pids = &*(pids.0 as *const &[u32]);
            GetWindowThreadProcessId(window, Some(&mut pid));
            // Hidden windows belong to the program itself and are not meant to be closed.
            if pids.contains(&pid) && IsWindowVisible(window).as_bool() {
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        true.into()
    }
    let data = std::ptr::from_ref(&pids) as isize;
    // SAFETY: `visit` is called only during this call, while `pids` lives.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(data)) };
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
        close_windows(&[]);
    }
}
