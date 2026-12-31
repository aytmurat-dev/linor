//! The windows of the student UI. They are created on demand and destroyed when closed.

use crate::login::Asked;
use crate::state::{PollState, UiState};
use linor_core::i18n::t;
use linor_core::proto::DemoMode;
use tauri::window::Color;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

pub use Kind::{About, Assign, Audio, Demo, Install, Login, Msg, Notice, Pending, Poll};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    About,
    /// The words of the teacher.
    Msg,
    /// Everything else, in the corner.
    Notice,
    Pending,
    Demo,
    /// Who are you? Over the whole screen (7.3.3).
    Login,
    /// Is it you? (7.3.4)
    Assign,
    /// A question of the teacher (7.6.1).
    Poll,
    /// A program that the student wants to install (12.2).
    Install,
    /// Never visible: plays the voice of the teacher (6.7.4).
    Audio,
}

const PENDING_SIZE: LogicalSize<f64> = LogicalSize::new(420.0, 230.0);
const ASSIGN_SIZE: LogicalSize<f64> = LogicalSize::new(380.0, 230.0);
const NOTICE_SIZE: LogicalSize<f64> = LogicalSize::new(372.0, 140.0);
const MARGIN: f64 = 12.0;

impl Kind {
    fn label(self) -> &'static str {
        match self {
            About => "about",
            Msg => "msg",
            Notice => "notice",
            Pending => "pending",
            Demo => "demo",
            Login => "login",
            Assign => "assign",
            Poll => "poll",
            Install => "install",
            Audio => "audio",
        }
    }
}

/// Opens the window, or brings the open one to the front.
pub fn open(app: &AppHandle, kind: Kind) {
    if let Some(window) = app.get_webview_window(kind.label()) {
        if kind == Demo {
            let _ = window.show();
            let _ = window.unminimize();
        }
        if ![Pending, Assign, Audio, Notice].contains(&kind) {
            let _ = window.set_focus();
        }
        return;
    }
    if let Err(e) = create(app, kind) {
        tracing::error!("window {}: {e}", kind.label());
    }
}

fn create(app: &AppHandle, kind: Kind) -> tauri::Result<()> {
    let lang = app.state::<UiState>().lock().lang().to_owned();
    let url = WebviewUrl::App("index.html".into());
    let base = WebviewWindowBuilder::new(app, kind.label(), url)
        .resizable(false)
        .maximizable(false)
        .minimizable(false);
    match kind {
        About => {
            base.title(t(&lang, "tray.about", &[]))
                .inner_size(440.0, 560.0)
                .center()
                .build()?;
        }
        Msg => {
            base.title(t(&lang, "msg.title", &[]))
                .inner_size(440.0, 270.0)
                .center()
                .always_on_top(true)
                .skip_taskbar(true)
                .build()?;
        }
        Pending => corner(base, &t(&lang, "pending.title", &[]), PENDING_SIZE, false)?,
        Notice => corner(base, &t(&lang, "app.name", &[]), NOTICE_SIZE, false)?,
        Assign => corner(base, &t(&lang, "login.title", &[]), ASSIGN_SIZE, true)?,
        Poll => {
            base.title(t(&lang, "poll.title", &[]))
                .inner_size(500.0, 500.0)
                .center()
                .always_on_top(true)
                .skip_taskbar(true)
                .build()?;
        }
        Install => {
            base.title(t(&lang, "install.title", &[]))
                .inner_size(460.0, 380.0)
                .center()
                .build()?;
        }
        Audio => {
            base.visible(false)
                .focused(false)
                .skip_taskbar(true)
                .build()?;
        }
        Login => cover_screen(base.title(t(&lang, "login.title", &[])))?,
        Demo => create_demo(app, base, &t(&lang, "tray.demo", &[]))?,
    }
    Ok(())
}

/// The teacher's screen: over the whole primary monitor, or in a window of the student.
fn create_demo(
    app: &AppHandle,
    base: WebviewWindowBuilder<tauri::Wry, AppHandle>,
    title: &str,
) -> tauri::Result<()> {
    let base = base.title(title).background_color(Color(0, 0, 0, 255));
    let mode = app.state::<UiState>().lock().demo_mode();
    if mode != Some(DemoMode::Full) {
        base.resizable(true)
            .maximizable(true)
            .minimizable(true)
            .inner_size(960.0, 586.0)
            .center()
            .build()?;
        return Ok(());
    }
    cover_screen(base)
}

/// Builds the window over the whole primary monitor.
fn cover_screen(base: WebviewWindowBuilder<tauri::Wry, AppHandle>) -> tauri::Result<()> {
    let window = base
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()?;
    if let Some(monitor) = window.primary_monitor()? {
        window.set_position(*monitor.position())?;
        window.set_size(*monitor.size())?;
    }
    window.show()?;
    window.set_focus()
}

/// A small window that does not take the keyboard.
fn corner(
    base: WebviewWindowBuilder<tauri::Wry, AppHandle>,
    title: &str,
    size: LogicalSize<f64>,
    top: bool,
) -> tauri::Result<()> {
    let window = base
        .title(title)
        .inner_size(size.width, size.height)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()?;
    move_to_corner(&window, top)?;
    window.show()
}

/// Right corner of the primary monitor: the upper one, or the lower one above the taskbar.
fn move_to_corner(window: &WebviewWindow, top: bool) -> tauri::Result<()> {
    let Some(monitor) = window.primary_monitor()? else {
        return Ok(());
    };
    let area = monitor.work_area();
    // The real size: the system may have changed the requested one.
    let size = window.outer_size()?;
    #[expect(clippy::cast_possible_truncation)]
    let margin = (MARGIN * monitor.scale_factor()).round() as i32;
    let offset =
        |area: u32, own: u32| i32::try_from(i64::from(area) - i64::from(own)).unwrap_or(0) - margin;
    window.set_position(PhysicalPosition::new(
        area.position.x + offset(area.size.width, size.width),
        area.position.y
            + if top {
                margin
            } else {
                offset(area.size.height, size.height)
            },
    ))
}

/// The pairing code is visible exactly while the computer waits for approval.
pub fn update_pending(app: &AppHandle) {
    let pending = app.state::<UiState>().lock().is_pending();
    if pending {
        open(app, Pending);
    } else if let Some(window) = app.get_webview_window(Pending.label()) {
        let _ = window.destroy();
    }
}

fn asked_window(app: &AppHandle) -> Option<Kind> {
    match app.state::<UiState>().lock().asked {
        Some(Asked::Login { .. }) => Some(Login),
        Some(Asked::Confirm { .. } | Asked::Told { .. }) => Some(Assign),
        None => None,
    }
}

/// Shows exactly the window that the agent asks for.
pub fn update_login(app: &AppHandle) {
    let wanted = asked_window(app);
    for kind in [Login, Assign] {
        if wanted == Some(kind) {
            open(app, kind);
        } else if let Some(window) = app.get_webview_window(kind.label()) {
            let _ = window.destroy();
        }
    }
}

/// The notice window is there exactly while there are notices.
pub fn update_notice(app: &AppHandle) {
    if app.state::<UiState>().lock().has_notice() {
        open(app, Notice);
    } else {
        close(app, Notice);
    }
}

/// The question, and for a moment what became of it.
pub fn update_poll(app: &AppHandle) {
    if app.state::<UiState>().lock().poll.is_some() {
        open(app, Poll);
    } else if let Some(window) = app.get_webview_window(Poll.label()) {
        let _ = window.destroy();
    }
}

pub fn on_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        let state = window.state::<UiState>();
        if [Pending, Login, Assign, Notice]
            .iter()
            .any(|k| k.label() == window.label())
        {
            api.prevent_close();
        } else if window.label() == Poll.label() {
            let mut state = state.lock();
            state.poll.take_if(|p| p.state != PollState::Open);
            if state.poll.is_some() {
                api.prevent_close();
            }
        } else if window.label() == Msg.label() {
            state.lock().message = None;
        } else if window.label() == Install.label() {
            state.lock().install.take_if(|i| i.is_over());
        } else if window.label() == Demo.label() {
            // The teacher ends a full screen; a window hides and the tray menu opens it.
            api.prevent_close();
            let mode = state.lock().demo_mode();
            if mode != Some(DemoMode::Full) {
                let _ = window.hide();
            }
        }
    }
}

pub fn close(app: &AppHandle, kind: Kind) {
    if let Some(window) = app.get_webview_window(kind.label()) {
        let _ = window.destroy();
    }
}

/// What began while the old window was closing still has to be shown.
pub fn on_destroyed(app: &AppHandle, label: &str) {
    let asked = asked_window(app);
    let wanted = {
        let state = app.state::<UiState>();
        let state = state.lock();
        let list = [
            (Msg, state.message.is_some()),
            (Notice, state.has_notice()),
            (Demo, state.demo_mode().is_some()),
            (Login, asked == Some(Login)),
            (Assign, asked == Some(Assign)),
            (Poll, state.poll.is_some()),
            (Audio, state.audio.is_some()),
        ];
        list.into_iter()
            .find(|(kind, wanted)| *wanted && kind.label() == label)
    };
    if let Some((kind, _)) = wanted {
        let app = app.clone();
        // Windows cannot be created inside an event handler.
        tauri::async_runtime::spawn(async move { open(&app, kind) });
    }
}
