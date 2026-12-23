//! The window in use and the time since the last input.

use crate::error::Result;
use crate::process::{kill_named, process_exe_path, session_of, session_programs};
use crate::util::from_wide;
use std::time::{Duration, Instant};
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

/// Asks the programs of this session with this file name to close and ends the ones that are
/// still running after `wait`.
pub fn close_programs(name: &str, wait: Duration) -> Result<()> {
    let session = session_of(std::process::id())?;
    let running = || -> Result<Vec<u32>> {
        let list = session_programs(session)?.into_iter();
        let same = list.filter(|p| p.name.eq_ignore_ascii_case(name));
        Ok(same.map(|p| p.pid).collect())
    };
    let first = running()?;
    for window in top_windows() {
        let mut pid = 0;
        // SAFETY: a window that closes meanwhile only makes the calls fail.
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut pid));
            if first.contains(&pid) && IsWindowVisible(window).as_bool() {
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
    let started = Instant::now();
    loop {
        let mut left = running()?;
        // A program that was started later may stay.
        left.retain(|pid| first.contains(pid));
        if left.is_empty() {
            return Ok(());
        }
        if started.elapsed() >= wait {
            for pid in left {
                // It may have ended by itself.
                let _ = kill_named(pid, name);
            }
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn top_windows() -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which outlives `EnumWindows`.
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
        true.into()
    }
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: the callback runs only during the call and gets a valid pointer.
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut list as isize)) };
    list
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
    fn a_program_without_windows_is_ended() {
        // A copy with its own name, so nothing else on this computer is closed.
        let name = format!("linor-close-{}.exe", std::process::id());
        let exe = std::env::temp_dir().join(&name);
        std::fs::copy(crate::proc::system_exe("ping.exe"), &exe).unwrap();
        let mut child = std::process::Command::new(&exe)
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        close_programs("linor-missing.exe", Duration::ZERO).unwrap();
        assert!(child.try_wait().unwrap().is_none());
        close_programs(&name.to_uppercase(), Duration::from_millis(200)).unwrap();
        child.wait().unwrap();
        std::fs::remove_file(&exe).unwrap();
    }

    #[test]
    fn calls_do_not_fail() {
        if let Some(window) = active_window() {
            assert_eq!(window.exe, window.exe.to_lowercase());
            assert!(window.pid != 0);
        }
        let _ = idle_ms();
    }
}
