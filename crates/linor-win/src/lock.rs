//! The lock screen: a separate desktop with one full-screen window (1.5.8).
//!
//! The window only paints. It is created disabled, so it receives no keyboard or mouse input,
//! and it has no controls. The desktop can be opened by SYSTEM alone.

use crate::error::{Ctx, Result};
use crate::pipe::SecurityDescriptor;
use crate::util::{from_wide, wide};
use linor_core::consts::LOCK_DESKTOP;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, DeleteObject, DrawTextW, EndPaint, FillRect, GetStockObject,
    InvalidateRect, SelectObject, SetBkMode, SetTextColor, BLACK_BRUSH, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DRAW_TEXT_FORMAT, DT_BOTTOM, DT_CALCRECT, DT_CENTER,
    DT_NOPREFIX, DT_SINGLELINE, DT_WORDBREAK, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HDC,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, CreateDesktopW, GetThreadDesktop, GetUserObjectInformationW, OpenDesktopW,
    OpenInputDesktop, SetThreadDesktop, SwitchDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS,
    DESKTOP_SWITCHDESKTOP, HDESK, UOI_NAME,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetSystemMetrics, IsWindow,
    LoadCursorW, MsgWaitForMultipleObjects, PeekMessageW, RegisterClassW, SetWindowPos,
    HWND_TOPMOST, IDC_ARROW, MSG, PM_REMOVE, QS_ALLINPUT, SM_CXSCREEN, SM_CXVIRTUALSCREEN,
    SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE,
    WM_ERASEBKGND, WM_PAINT, WNDCLASSW, WS_DISABLED, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const RESTORE_EVERY: Duration = Duration::from_millis(250);
/// How fast an unlock request is noticed.
const WAIT_MS: u32 = 50;
const RETRY: Duration = Duration::from_secs(1);
const GENERIC_ALL: u32 = 0x1000_0000;
const CLASS: PCWSTR = w!("LinorLockWindow");
const WHITE: COLORREF = COLORREF(0x00FF_FFFF);
const GRAY: COLORREF = COLORREF(0x00A0_A0A0);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LockText {
    pub title: String,
    pub text: String,
    pub pc_name: String,
}

/// Number of the newest lock. An older lock thread that is still leaving gives way to it.
static NEWEST: AtomicU64 = AtomicU64::new(0);
/// Lock threads that have not returned to the user desktop yet.
static RUNNING: AtomicUsize = AtomicUsize::new(0);

struct Shared {
    id: u64,
    stop: AtomicBool,
    text: Mutex<LockText>,
}

impl Shared {
    fn replaced(&self) -> bool {
        NEWEST.load(Ordering::SeqCst) != self.id
    }
}

/// Counts a lock thread until it ends in any way.
struct Running;

impl Running {
    fn new() -> Self {
        RUNNING.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The screen stays locked while this value lives. Dropping it does not wait: the thread
/// returns to the user desktop by itself, however long the secure desktop is in the way.
pub struct LockScreen {
    shared: Arc<Shared>,
}

/// Waits until no lock thread holds the screen. Call before the process ends.
pub fn wait_unlocked() {
    while RUNNING.load(Ordering::SeqCst) > 0 {
        std::thread::sleep(Duration::from_millis(u64::from(WAIT_MS)));
    }
}

impl LockScreen {
    pub fn show(text: LockText) -> Result<Self> {
        let shared = Arc::new(Shared {
            id: NEWEST.fetch_add(1, Ordering::SeqCst) + 1,
            stop: AtomicBool::new(false),
            text: Mutex::new(text),
        });
        let inner = shared.clone();
        let running = Running::new();
        std::thread::Builder::new()
            .name("lock-screen".into())
            .spawn(move || {
                let _running = running;
                lock_thread(&inner);
            })?;
        Ok(Self { shared })
    }

    /// Replaces the text of a visible lock screen.
    pub fn set_text(&self, text: LockText) {
        *self
            .shared
            .text
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = text;
    }
}

impl Drop for LockScreen {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
    }
}

/// Call once at start, before any window exists.
pub fn enable_dpi_awareness() {
    // SAFETY: plain call. It fails harmlessly when the awareness is already set.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn lock_thread(shared: &Shared) {
    while !shared.stop.load(Ordering::SeqCst) {
        if let Err(e) = run_lock(shared) {
            tracing::error!("lock screen: {e}, trying again");
            std::thread::sleep(RETRY);
        }
    }
    // An older lock leaves the screen to this one, so it goes back even if this one never
    // managed to lock. Does nothing when the user has the screen already.
    match open_user_desktop() {
        Ok(user) => leave(shared, &user),
        Err(e) => tracing::error!("user desktop: {e}"),
    }
}

struct Desktop(HDESK);

impl Drop for Desktop {
    fn drop(&mut self) {
        // SAFETY: opened by this module and closed once.
        unsafe {
            let _ = CloseDesktop(self.0);
        }
    }
}

/// Name of the desktop that receives input, for example `Default` or `Winlogon`.
pub fn input_desktop_name() -> Result<String> {
    // SAFETY: the handle is closed by the wrapper.
    let desk = unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) }
        .ctx("OpenInputDesktop")?;
    let desk = Desktop(desk);
    let mut buf = [0u16; 128];
    // SAFETY: the byte length of the buffer is passed.
    unsafe {
        GetUserObjectInformationW(
            HANDLE(desk.0 .0),
            UOI_NAME,
            Some(buf.as_mut_ptr().cast()),
            256,
            None,
        )
    }
    .ctx("GetUserObjectInformationW")?;
    Ok(from_wide(&buf))
}

fn open_user_desktop() -> Result<Desktop> {
    let name = wide("Default");
    // SAFETY: `name` is zero-terminated; the handle is closed by the wrapper.
    let user = unsafe {
        OpenDesktopW(
            PCWSTR(name.as_ptr()),
            DESKTOP_CONTROL_FLAGS(0),
            false,
            DESKTOP_SWITCHDESKTOP.0,
        )
    }
    .ctx("OpenDesktopW")?;
    Ok(Desktop(user))
}

/// Locks until `stop`. Everything created here is released on every path.
fn run_lock(shared: &Shared) -> Result<()> {
    // SAFETY: the thread desktop is owned by the system and must not be closed.
    let own = unsafe { GetThreadDesktop(GetCurrentThreadId()) }.ctx("GetThreadDesktop")?;
    let user = open_user_desktop()?;

    let sd = SecurityDescriptor::from_sddl("D:P(A;;GA;;;SY)")?;
    let attributes = sd.attributes();
    let name = wide(LOCK_DESKTOP);
    // SAFETY: `name` and `attributes` outlive the call; the handle is closed by the wrapper.
    let locked = unsafe {
        CreateDesktopW(
            PCWSTR(name.as_ptr()),
            PCWSTR::null(),
            None,
            DESKTOP_CONTROL_FLAGS(0),
            GENERIC_ALL,
            Some(&attributes),
        )
    }
    .ctx("CreateDesktopW")?;
    let locked = Desktop(locked);

    // SAFETY: this thread has no windows yet, so its desktop may change.
    unsafe { SetThreadDesktop(locked.0) }.ctx("SetThreadDesktop")?;
    let result = lock_loop(shared, &locked, &user);
    if result.is_err() {
        leave(shared, &user);
    }
    // SAFETY: the window is already destroyed, so the thread may change its desktop.
    unsafe {
        let _ = SetThreadDesktop(own);
    }
    result
}

/// The user does not have the screen yet: the lock desktop is shown, or a system desktop
/// that returns to it when it closes. An unknown desktop counts as not left.
fn still_away(desktop: Option<&str>) -> bool {
    desktop.is_none_or(|name| [LOCK_DESKTOP, "Winlogon", "Screen-saver"].contains(&name))
}

/// Returns to the user desktop. Windows refuses to switch while the secure desktop is shown,
/// so this repeats until it works or a newer lock takes the screen over.
fn leave(shared: &Shared, user: &Desktop) {
    let mut refused = false;
    while !shared.replaced() && still_away(input_desktop_name().ok().as_deref()) {
        // SAFETY: the desktop is open.
        if let Err(e) = unsafe { SwitchDesktop(user.0) } {
            if !refused {
                tracing::warn!("cannot return to the user desktop yet: {e}");
            }
            refused = true;
        }
        pump_messages();
    }
}

fn metrics() -> [i32; 4] {
    // SAFETY: plain calls without pointers.
    unsafe {
        [
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        ]
    }
}

struct Window(HWND);

impl Window {
    /// Covers every monitor; the text is drawn on the primary one.
    fn create() -> Result<Self> {
        let [x, y, cx, cy] = metrics();
        // SAFETY: the class structure and names are valid for the calls; `wnd_proc` has the
        // required signature. Registering the class again is a harmless error.
        unsafe {
            let instance = GetModuleHandleW(None).ctx("GetModuleHandleW")?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: CLASS,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST,
                CLASS,
                w!("Linor"),
                WS_POPUP | WS_VISIBLE | WS_DISABLED,
                x,
                y,
                cx,
                cy,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .ctx("CreateWindowExW")?;
            Ok(Self(hwnd))
        }
    }

    fn repaint(&self) {
        // SAFETY: the window belongs to this thread.
        unsafe {
            let _ = InvalidateRect(Some(self.0), None, true);
        }
    }

    fn move_to(&self, [x, y, cx, cy]: [i32; 4]) {
        // SAFETY: the window belongs to this thread.
        unsafe {
            let _ = SetWindowPos(self.0, Some(HWND_TOPMOST), x, y, cx, cy, SWP_NOACTIVATE);
        }
    }

    fn alive(&self) -> bool {
        // SAFETY: any handle value may be checked.
        unsafe { IsWindow(Some(self.0)).as_bool() }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: created by this thread; destroying it twice only returns an error.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

thread_local! {
    static TEXT: RefCell<LockText> = RefCell::new(LockText::default());
}

fn lock_loop(shared: &Shared, desktop: &Desktop, user: &Desktop) -> Result<()> {
    let update_text = || {
        let new = shared.text.lock().unwrap_or_else(PoisonError::into_inner);
        TEXT.with_borrow_mut(|old| {
            let changed = *old != *new;
            if changed {
                old.clone_from(&new);
            }
            changed
        })
    };
    update_text();
    let mut window = Window::create()?;
    let mut size = metrics();
    // SAFETY: the desktop is open. A failure (secure desktop) is repaired by the loop below.
    if let Err(e) = unsafe { SwitchDesktop(desktop.0) } {
        tracing::warn!("SwitchDesktop: {e}");
    }
    let mut checked = Instant::now();
    while !shared.stop.load(Ordering::SeqCst) {
        pump_messages();
        if !window.alive() {
            window = Window::create()?;
        }
        if update_text() {
            window.repaint();
        }
        if checked.elapsed() >= RESTORE_EVERY {
            checked = Instant::now();
            keep_input(desktop);
            let now = metrics();
            if now != size {
                size = now;
                window.move_to(now);
                window.repaint();
            }
        }
    }
    // The user sees the desktop at once, before the window is destroyed.
    leave(shared, user);
    Ok(())
}

/// Takes the input back when something switched to another desktop. The secure desktop
/// (`Ctrl+Alt+Del`, elevation prompts) is left alone.
fn keep_input(desktop: &Desktop) {
    let name = input_desktop_name().unwrap_or_default();
    if name != LOCK_DESKTOP && name != "Winlogon" {
        // SAFETY: the desktop is open.
        if let Err(e) = unsafe { SwitchDesktop(desktop.0) } {
            tracing::warn!("SwitchDesktop from {name:?}: {e}");
        }
    }
}

fn pump_messages() {
    let mut msg = MSG::default();
    // SAFETY: `msg` is valid; messages belong to this thread.
    unsafe {
        MsgWaitForMultipleObjects(None, false, WAIT_MS, QS_ALLINPUT);
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: called by the system for this window; Begin and End are paired.
            unsafe {
                let dc = BeginPaint(hwnd, &mut ps);
                if !dc.is_invalid() {
                    TEXT.with_borrow(|text| paint(dc, text));
                }
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        // SAFETY: arguments are passed on unchanged.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Draws one block of text and returns its height.
///
/// # Safety
/// `dc` must be a valid device context.
unsafe fn draw(
    dc: HDC,
    text: &str,
    area: RECT,
    px: i32,
    bold: bool,
    color: COLORREF,
    flags: DRAW_TEXT_FORMAT,
) -> i32 {
    let mut chars: Vec<u16> = text.encode_utf16().collect();
    if chars.is_empty() {
        return 0;
    }
    let weight = if bold { FW_SEMIBOLD } else { FW_NORMAL };
    // SAFETY: the caller guarantees `dc`; the font is selected out before it is deleted.
    unsafe {
        let font = CreateFontW(
            -px,
            0,
            0,
            0,
            i32::try_from(weight.0).unwrap_or(400),
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(dc, font.into());
        SetTextColor(dc, color);
        let mut size = area;
        let height = DrawTextW(dc, &mut chars, &mut size, flags | DT_CALCRECT);
        let mut target = area;
        DrawTextW(dc, &mut chars, &mut target, flags);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        height
    }
}

/// # Safety
/// `dc` must be the device context of the lock window.
unsafe fn paint(dc: HDC, text: &LockText) {
    let [vx, vy, vcx, vcy] = metrics();
    // SAFETY: the caller guarantees `dc`; the stock brush needs no deletion.
    unsafe {
        let (cx, cy) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let all = RECT {
            left: 0,
            top: 0,
            right: vcx,
            bottom: vcy,
        };
        FillRect(dc, &all, HBRUSH(GetStockObject(BLACK_BRUSH).0));
        SetBkMode(dc, TRANSPARENT);
        // The primary monitor starts at (0, 0) of the screen, which is (-vx, -vy) here.
        let area = |top: i32| RECT {
            left: cx / 10 - vx,
            top: top - vy,
            right: cx - cx / 10 - vx,
            bottom: cy - cy / 20 - vy,
        };
        let block = DT_CENTER | DT_WORDBREAK | DT_NOPREFIX;
        let title = area(cy / 3);
        let used = draw(dc, &text.title, title, cy / 16, true, WHITE, block);
        let body = area(cy / 3 + used + cy / 30);
        draw(dc, &text.text, body, cy / 30, false, WHITE, block);
        let line = DT_CENTER | DT_SINGLELINE | DT_BOTTOM | DT_NOPREFIX;
        draw(dc, &text.pc_name, area(0), cy / 54, false, GRAY, line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlock_waits_for_system_desktops() {
        for name in [LOCK_DESKTOP, "Winlogon", "Screen-saver"] {
            assert!(still_away(Some(name)), "{name}");
        }
        assert!(still_away(None));
        assert!(!still_away(Some("Default")));
    }

    /// Needs an interactive window station, so it is skipped where there is none.
    #[test]
    fn locks_and_returns() {
        let _screen = crate::screen_test();
        let Ok(before) = input_desktop_name() else {
            eprintln!("skipped: no input desktop");
            return;
        };
        let screen = LockScreen::show(LockText {
            title: "T".into(),
            ..Default::default()
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let during = input_desktop_name();
        screen.set_text(LockText::default());
        // A new lock right after an unlock is not undone by the old one.
        drop(screen);
        let screen = LockScreen::show(LockText::default()).unwrap();
        std::thread::sleep(RETRY + Duration::from_millis(700));
        let again = input_desktop_name();
        let start = Instant::now();
        drop(screen);
        let dropped = start.elapsed();
        wait_unlocked();
        // Checked only now: a failure before this would end the process with a locked screen.
        assert_eq!(input_desktop_name().unwrap(), before);
        assert!(dropped < Duration::from_millis(WAIT_MS.into()));
        // Only SYSTEM can read the name of the lock desktop and surely open it again.
        if during.as_deref().is_ok_and(|name| name == LOCK_DESKTOP) {
            assert_eq!(again.unwrap(), LOCK_DESKTOP);
        }
        eprintln!("input desktop during the lock: {during:?}");
    }
}
