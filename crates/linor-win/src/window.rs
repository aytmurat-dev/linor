//! The window in use and the time since the last input.

use crate::error::Result;
use crate::process::{kill_named, process_exe_path, session_of, session_programs};
use crate::util::from_wide;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetForegroundWindow, GetWindowDisplayAffinity,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    PostMessageW, WDA_NONE, WM_CLOSE,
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
    let mut exe = exe_name(pid)?;
    // The frame of a Store program belongs to Windows, the window in it to the program. While
    // it is still loading there is only the frame.
    if exe == STORE_FRAME {
        // SAFETY: as above.
        let inside = below(unsafe { GetForegroundWindow() })
            .into_iter()
            .map(pid_of)
            .find(|inside| ![0, pid].contains(inside));
        if let Some((name, inside)) = inside.and_then(|p| Some((exe_name(p)?, p))) {
            (exe, pid) = (name, inside);
        }
    }
    Some(ActiveWindow {
        exe,
        title: from_wide(&text),
        pid,
    })
}

const STORE_FRAME: &str = "applicationframehost.exe";

fn exe_name(pid: u32) -> Option<String> {
    let path = process_exe_path(pid).ok()?;
    Some(path.file_name()?.to_string_lossy().to_lowercase())
}

/// 0 when the window has closed.
fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: a window that closes meanwhile only makes the call fail.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

/// Program with a visible window that no picture of the screen shows (V04S-04). Its owner asked
/// Windows for that, and nobody else can take it back.
pub fn hidden_from_pictures() -> Option<String> {
    top_windows().into_iter().find_map(|window| {
        let mut affinity = 0;
        // SAFETY: a window that closes meanwhile only makes the calls fail; `affinity` receives
        // the result.
        let hidden = unsafe {
            IsWindowVisible(window).as_bool()
                && !IsIconic(window).as_bool()
                && GetWindowDisplayAffinity(window, &mut affinity).is_ok()
                && affinity != WDA_NONE.0
        };
        hidden.then(|| exe_name(pid_of(window)))?
    })
}

/// Programs with a window that the user can go to, in small letters.
/// shortcut: a Store program is not in it while it is behind, only its frame; look inside the
/// frame as `active_window` does when teachers miss them.
pub fn open_programs() -> BTreeSet<String> {
    let shown = |window: &HWND| {
        let mut cloaked = 0u32;
        // SAFETY: a window that closes meanwhile only makes the calls fail; `cloaked` receives
        // four bytes.
        unsafe {
            let _ = DwmGetWindowAttribute(*window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            IsWindowVisible(*window).as_bool() && GetWindowTextLengthW(*window) > 0 && cloaked == 0
        }
    };
    let pids: BTreeSet<u32> = top_windows()
        .into_iter()
        .filter(shown)
        .map(pid_of)
        .collect();
    pids.into_iter().filter_map(exe_name).collect()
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
        let pid = pid_of(window);
        // SAFETY: a window that closes meanwhile only makes the calls fail.
        unsafe {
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
    windows_of(None)
}

fn below(parent: HWND) -> Vec<HWND> {
    windows_of(Some(parent))
}

fn windows_of(parent: Option<HWND>) -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which outlives `EnumWindows`.
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
        true.into()
    }
    let mut list: Vec<HWND> = Vec::new();
    let to = LPARAM(&raw mut list as isize);
    // SAFETY: the callback runs only during the calls and gets a valid pointer.
    unsafe {
        let _ = match parent {
            Some(_) => EnumChildWindows(parent, Some(add), to).ok(),
            None => EnumWindows(Some(add), to),
        };
    }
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
    fn a_window_that_hides_from_pictures_is_found() {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
            WS_EX_NOACTIVATE, WS_POPUP, WS_VISIBLE,
        };
        let style = WS_POPUP | WS_VISIBLE;
        let (class, extra) = (w!("STATIC"), WS_EX_NOACTIVATE);
        // SAFETY: a plain window of this thread with a class of Windows, destroyed below.
        unsafe {
            let window = CreateWindowExW(
                extra, class, None, style, 0, 0, 4, 4, None, None, None, None,
            )
            .unwrap();
            let hidden = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
            let found = hidden_from_pictures();
            let children = below(window);
            DestroyWindow(window).unwrap();
            assert!(children.is_empty());
            if hidden.is_err() {
                eprintln!("skipped: this Windows cannot hide a window");
                return;
            }
            assert!(found.is_some());
        }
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
