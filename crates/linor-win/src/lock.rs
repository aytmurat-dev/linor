//! The lock screen: a separate desktop with one full-screen window (1.5.8).
//!
//! The window only paints. It is created disabled, so it receives no keyboard or mouse input,
//! and it has no controls. The desktop can be opened by SYSTEM alone, and its name is a new
//! random one every time: `CreateDesktopW` opens a desktop that exists already, so a fixed name
//! would let a student prepare one of their own. Programs of the student go on running and may
//! switch back to `Default`; therefore the mouse and the keyboard are blocked too.

use crate::capture::Capturer;
use crate::error::{Ctx, Result};
use crate::pipe::SecurityDescriptor;
use crate::util::{from_wide, wide};
use linor_core::consts::LOCK_DESKTOP;
use linor_core::crypto::random_bytes;
use linor_core::lock_screen::{draw, Area, Ground};
use linor_core::screen::Frame;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, SetDIBitsToDevice, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HDC, PAINTSTRUCT,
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
use windows::Win32::UI::Input::KeyboardAndMouse::BlockInput;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetSystemMetrics, IsWindow,
    LoadCursorW, MsgWaitForMultipleObjects, PeekMessageW, RegisterClassW, SetWindowPos,
    HWND_TOPMOST, IDC_ARROW, MSG, PM_REMOVE, QS_ALLINPUT, SM_CXSCREEN, SM_CXVIRTUALSCREEN,
    SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE,
    WM_ERASEBKGND, WM_PAINT, WNDCLASSW, WS_DISABLED, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

/// How fast an unlock request and a switch to another desktop are noticed.
const WAIT_MS: u32 = 20;
/// So many returns to the lock desktop in this time are the work of a program.
const FIGHT: (u32, Duration) = (10, Duration::from_secs(10));
const RETRY: Duration = Duration::from_secs(1);
const GENERIC_ALL: u32 = 0x1000_0000;
const CLASS: PCWSTR = w!("LinorLockWindow");

/// Number of the newest lock. An older lock thread that is still leaving gives way to it.
static NEWEST: AtomicU64 = AtomicU64::new(0);
/// Lock threads that have not returned to the user desktop yet.
static RUNNING: AtomicUsize = AtomicUsize::new(0);

/// What the newest lock has reached.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LockState {
    /// The student sees the lock screen or the secure desktop of Windows.
    pub shown: bool,
    /// Why the lock does not hold.
    pub error: String,
}

static STATE: Mutex<LockState> = Mutex::new(LockState {
    shown: false,
    error: String::new(),
});

pub fn lock_state() -> LockState {
    STATE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

struct Shared {
    id: u64,
    stop: AtomicBool,
    ground: Mutex<Arc<Ground>>,
}

impl Shared {
    fn ground(&self) -> Arc<Ground> {
        self.ground
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn replaced(&self) -> bool {
        NEWEST.load(Ordering::SeqCst) != self.id
    }

    fn report(&self, shown: bool, error: String) {
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.replaced() {
            *state = LockState { shown, error };
        }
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
    pub fn show(ground: Ground) -> Result<Self> {
        let shared = Arc::new(Shared {
            id: NEWEST.fetch_add(1, Ordering::SeqCst) + 1,
            stop: AtomicBool::new(false),
            ground: Mutex::new(Arc::new(ground)),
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

    /// Replaces what is under the lock of a visible lock screen.
    pub fn set_ground(&self, ground: Ground) {
        *self
            .shared
            .ground
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(ground);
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
            shared.report(false, e.to_string());
            std::thread::sleep(RETRY);
        }
    }
    // An older lock leaves the screen to this one, so it goes back even if this one never
    // managed to lock. Does nothing when the user has the screen already.
    match open_user_desktop() {
        Ok(user) => leave(shared, &user),
        Err(e) => tracing::error!("user desktop: {e}"),
    }
    shared.report(false, String::new());
}

/// Returns to the user when a lock of a helper that was ended is still on the screen. Call
/// before the first lock.
pub fn open_abandoned() -> Result<()> {
    if input_desktop_name().is_ok_and(|name| name.starts_with(LOCK_DESKTOP)) {
        let user = open_user_desktop()?;
        // SAFETY: the desktop is open.
        unsafe { SwitchDesktop(user.0) }.ctx("SwitchDesktop")?;
    }
    Ok(())
}

/// Brings the student back from a desktop of a program, which nobody can see from here
/// (V04S-03), and returns its name. Does nothing during a lock: that one keeps its own screen.
pub fn leave_strange_desktop() -> Option<String> {
    let locked = || RUNNING.load(Ordering::SeqCst) > 0;
    let before = locked();
    let name = input_desktop_name().ok()?;
    if before || locked() || ["Default", "Winlogon", "Screen-saver"].contains(&&*name) {
        return None;
    }
    let back = open_user_desktop().and_then(|user| {
        // SAFETY: the desktop is open.
        unsafe { SwitchDesktop(user.0) }.ctx("SwitchDesktop")
    });
    if let Err(e) = back {
        tracing::warn!("cannot leave the desktop {name:?}: {e}");
    }
    Some(name)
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

fn lock_name() -> Result<String> {
    let random = random_bytes::<16>().map_err(std::io::Error::other)?;
    let hex: String = random.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{LOCK_DESKTOP}-{hex}"))
}

/// Locks until `stop`. Everything created here is released on every path.
fn run_lock(shared: &Shared) -> Result<()> {
    // SAFETY: the thread desktop is owned by the system and must not be closed.
    let own = unsafe { GetThreadDesktop(GetCurrentThreadId()) }.ctx("GetThreadDesktop")?;
    // Now, because Windows shows no picture of the desktop later. Without one the colour is plain.
    let desktop =
        (shared.ground().transparency > 0).then(|| Capturer::new().and_then(|mut c| c.capture()));
    let desktop = desktop.and_then(|frame| {
        frame
            .inspect_err(|e| tracing::warn!("desktop under the lock: {e}"))
            .ok()
    });
    let user = open_user_desktop()?;

    let sd = SecurityDescriptor::from_sddl("D:P(A;;GA;;;SY)")?;
    let attributes = sd.attributes();
    let own_name = lock_name()?;
    let name = wide(&own_name);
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
    let result = lock_loop(shared, &locked, &own_name, &user, desktop.as_ref());
    block_input(false);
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
    desktop.is_none_or(|name| {
        name.starts_with(LOCK_DESKTOP) || ["Winlogon", "Screen-saver"].contains(&name)
    })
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
    /// Covers every monitor; the lock is drawn on the primary one.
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
    /// What the window shows.
    static PICTURE: RefCell<Frame> = RefCell::new(Frame::default());
}

/// Prepares the picture for monitors of this size.
fn prepare(ground: &Ground, [vx, vy, vcx, vcy]: [i32; 4], desktop: Option<&Frame>) {
    let side = |v: i32| u32::try_from(v).unwrap_or(0);
    // SAFETY: plain calls without pointers.
    let (cx, cy) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    // The primary monitor starts at (0, 0) of the screen, which is (-vx, -vy) here.
    let main = Area {
        x: side(-vx),
        y: side(-vy),
        w: side(cx),
        h: side(cy),
    };
    let picture = draw(ground, (side(vcx), side(vcy)), main, desktop);
    PICTURE.set(picture);
}

fn lock_loop(
    shared: &Shared,
    desktop: &Desktop,
    own: &str,
    user: &Desktop,
    seen: Option<&Frame>,
) -> Result<()> {
    let mut size = metrics();
    let mut ground = shared.ground();
    prepare(&ground, size, seen);
    let mut window = Window::create()?;
    // SAFETY: the desktop is open. A failure (secure desktop) is repaired by the loop below.
    if let Err(e) = unsafe { SwitchDesktop(desktop.0) } {
        tracing::warn!("SwitchDesktop: {e}");
    }
    let mut fight = (0, Instant::now());
    let mut held = true;
    while !shared.stop.load(Ordering::SeqCst) {
        pump_messages();
        if !window.alive() {
            window = Window::create()?;
        }
        let new = shared.ground();
        if !Arc::ptr_eq(&new, &ground) {
            // The same comes again with every message of the agent.
            if new != ground {
                prepare(&new, size, seen);
                window.repaint();
            }
            ground = new;
        }
        let place = keep_input(desktop, own);
        // Ctrl+Alt+Del gives the input back, so it is blocked again and again. The thread that
        // blocks must be on the desktop with the input.
        if place == Place::Locked {
            block_input(true);
        }
        fight.0 += u32::from(place == Place::Elsewhere);
        if fight.0 >= FIGHT.0 {
            held = false;
        }
        if fight.1.elapsed() >= FIGHT.1 {
            held = fight.0 < FIGHT.0;
            fight = (0, Instant::now());
        }
        let error = if held {
            ""
        } else {
            "a program leaves the lock screen"
        };
        shared.report(held && place != Place::Elsewhere, error.into());
        let now = metrics();
        if now != size {
            size = now;
            prepare(&ground, size, seen);
            window.move_to(now);
            window.repaint();
        }
    }
    block_input(false);
    // The user sees the desktop at once, before the window is destroyed.
    leave(shared, user);
    Ok(())
}

/// Takes the input back when something switched to another desktop. The secure desktop
/// (`Ctrl+Alt+Del`, elevation prompts) is left alone.
fn keep_input(desktop: &Desktop, own: &str) -> Place {
    let name = input_desktop_name().unwrap_or_default();
    let place = place_of(&name, own);
    if place == Place::Elsewhere {
        // SAFETY: the desktop is open.
        if let Err(e) = unsafe { SwitchDesktop(desktop.0) } {
            tracing::warn!("SwitchDesktop from {name:?}: {e}");
        }
    }
    place
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Locked,
    Secure,
    Elsewhere,
}

/// Another desktop with a similar name is not ours.
fn place_of(name: &str, own: &str) -> Place {
    match name {
        "Winlogon" => Place::Secure,
        _ if name == own => Place::Locked,
        _ => Place::Elsewhere,
    }
}

/// Fails when the input is blocked already, also by the remote control of the teacher.
fn block_input(on: bool) {
    // SAFETY: a plain call; the end of the thread gives the input back in any case.
    let _ = unsafe { BlockInput(on) };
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
                    PICTURE.with_borrow(|picture| paint(dc, picture));
                }
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        // SAFETY: arguments are passed on unchanged.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// # Safety
/// `dc` must be the device context of the lock window.
unsafe fn paint(dc: HDC, picture: &Frame) {
    let side = |v: u32| i32::try_from(v).unwrap_or(0);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
            biWidth: side(picture.w),
            // Negative: the first row is the top one.
            biHeight: -side(picture.h),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: the caller guarantees `dc`; `bgra` holds `w * h` pixels of 4 bytes, as `info` says.
    unsafe {
        SetDIBitsToDevice(
            dc,
            0,
            0,
            picture.w,
            picture.h,
            0,
            0,
            0,
            picture.h,
            picture.bgra.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlock_waits_for_system_desktops() {
        let own = lock_name().unwrap();
        for name in [&own, "Winlogon", "Screen-saver"] {
            assert!(still_away(Some(name)), "{name}");
        }
        assert!(still_away(None));
        assert!(!still_away(Some("Default")));
    }

    #[test]
    fn a_prepared_desktop_is_not_the_lock() {
        let own = lock_name().unwrap();
        assert_ne!(own, lock_name().unwrap());
        assert_eq!(place_of(&own, &own), Place::Locked);
        assert_eq!(place_of("Winlogon", &own), Place::Secure);
        for name in [LOCK_DESKTOP, &lock_name().unwrap(), "Default", ""] {
            assert_eq!(place_of(name, &own), Place::Elsewhere, "{name}");
        }
    }

    #[test]
    fn the_picture_is_not_upside_down() {
        use windows::Win32::Graphics::Gdi::{
            CreateBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetPixel, SelectObject,
        };
        // Red and green over blue and white.
        let bgra = [
            [0, 0, 255, 0],
            [0, 255, 0, 0],
            [255, 0, 0, 0],
            [255, 255, 255, 0],
        ];
        let picture = Frame {
            w: 2,
            h: 2,
            bgra: bgra.concat(),
        };
        // SAFETY: the context and the bitmap are made here and released once.
        let seen = unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap = CreateBitmap(2, 2, 1, 32, None);
            let old = SelectObject(dc, bitmap.into());
            paint(dc, &picture);
            let seen = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| GetPixel(dc, x, y).0);
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            seen
        };
        assert_eq!(seen, [0x00_00FF, 0x00_FF00, 0xFF_0000, 0xFF_FFFF]);
    }

    /// Locks the screen, so it runs only on a disposable computer. Needs an interactive window
    /// station, so it is skipped where there is none.
    #[test]
    fn locks_and_returns() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("skipped: locks the screen of this computer");
            return;
        }
        let _screen = crate::screen_test();
        let Ok(before) = input_desktop_name() else {
            eprintln!("skipped: no input desktop");
            return;
        };
        let screen = LockScreen::show(Ground {
            transparency: 40,
            ..Ground::default()
        })
        .unwrap();
        // The picture is drawn first, which takes a second or more in a debug build.
        let start = Instant::now();
        let mut during = input_desktop_name();
        while during.as_ref().ok() == Some(&before) && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(WAIT_MS.into()));
            during = input_desktop_name();
        }
        let (took, reached) = (start.elapsed(), lock_state());
        screen.set_ground(Ground::default());
        // A new lock right after an unlock is not undone by the old one.
        drop(screen);
        let screen = LockScreen::show(Ground::default()).unwrap();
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
        assert_ne!(during.as_ref().ok(), Some(&before), "{reached:?}");
        if let Ok(name) = &during {
            assert!(name.starts_with(LOCK_DESKTOP), "{name}");
            assert!(again.is_ok_and(|again| again != *name));
        }
        assert_eq!(lock_state(), LockState::default());
        eprintln!("input desktop during the lock: {during:?}, after {took:?}");
    }
}
