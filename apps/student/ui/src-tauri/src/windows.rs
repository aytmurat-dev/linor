//! All windows. They are created on demand and destroyed when closed.

use crate::state::{Inner, UiState};
use linor_core::i18n::t;
use linor_core::proto::DemoMode;
use tauri::window::Color;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

pub use Kind::{About, Assign, Demo, Login, Msg, Pending, Poll};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    About,
    Msg,
    Pending,
    Demo,
    Login,
    Assign,
    Poll,
}

const PENDING_SIZE: LogicalSize<f64> = LogicalSize::new(320.0, 130.0);
const ASSIGN_SIZE: LogicalSize<f64> = LogicalSize::new(360.0, 150.0);
const MARGIN: f64 = 12.0;

impl Kind {
    fn label(self) -> &'static str {
        match self {
            About => "about",
            Msg => "msg",
            Pending => "pending",
            Demo => "demo",
            Login => "login",
            Assign => "assign",
            Poll => "poll",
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
        if kind != Pending {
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
                .inner_size(420.0, 300.0)
                .center()
                .build()?;
        }
        Msg => {
            base.title(t(&lang, "msg.title", &[]))
                .inner_size(420.0, 220.0)
                .center()
                .always_on_top(true)
                .skip_taskbar(true)
                .build()?;
        }
        Pending => {
            let window = base
                .title(t(&lang, "pending.title", &[]))
                .inner_size(PENDING_SIZE.width, PENDING_SIZE.height)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focused(false)
                .visible(false)
                .build()?;
            move_to_corner(&window, true)?;
            window.show()?;
        }
        Assign => {
            let window = base
                .title(t(&lang, "login.title", &[]))
                .inner_size(ASSIGN_SIZE.width, ASSIGN_SIZE.height)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .build()?;
            move_to_corner(&window, false)?;
            window.show()?;
        }
        Poll => {
            base.title(t(&lang, "poll.title", &[]))
                .inner_size(480.0, 360.0)
                .center()
                .always_on_top(true)
                .skip_taskbar(true)
                .build()?;
        }
        Login => full_screen(base.title(t(&lang, "login.title", &[])))?,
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
            .inner_size(960.0, 540.0)
            .center()
            .build()?;
        return Ok(());
    }
    full_screen(base)
}

/// Over the whole primary monitor.
fn full_screen(base: WebviewWindowBuilder<tauri::Wry, AppHandle>) -> tauri::Result<()> {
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

/// A right corner of the primary monitor, above the taskbar.
fn move_to_corner(window: &WebviewWindow, bottom: bool) -> tauri::Result<()> {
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
            + if bottom {
                offset(area.size.height, size.height)
            } else {
                margin
            },
    ))
}

/// Windows that are visible exactly while the state asks for them.
fn wanted(state: &Inner) -> [(Kind, bool); 4] {
    [
        (Pending, state.is_pending()),
        (Login, state.login.is_some()),
        (Assign, state.assign.is_some()),
        (Poll, state.poll.is_some()),
    ]
}

pub fn update(app: &AppHandle) {
    let wanted = wanted(&app.state::<UiState>().lock());
    for (kind, wanted) in wanted {
        if wanted {
            open(app, kind);
        } else if let Some(window) = app.get_webview_window(kind.label()) {
            let _ = window.destroy();
        }
    }
}

pub fn on_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        if [Pending, Login, Assign]
            .map(Kind::label)
            .contains(&window.label())
        {
            api.prevent_close();
        } else if window.label() == Poll.label() {
            // The student does not want to answer.
            window.state::<UiState>().lock().poll = None;
        } else if window.label() == Msg.label() {
            window.state::<UiState>().lock().drop_message();
        } else if window.label() == Demo.label() {
            // The teacher ends a full screen; a window hides and the tray menu opens it.
            api.prevent_close();
            let mode = window.state::<UiState>().lock().demo_mode();
            if mode != Some(DemoMode::Full) {
                let _ = window.hide();
            }
        }
    }
}

pub fn close_demo(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(Demo.label()) {
        let _ = window.destroy();
    }
}

/// What began while the old window was closing still has to be shown.
pub fn on_destroyed(app: &AppHandle, label: &str) {
    let wanted = {
        let state = app.state::<UiState>();
        let state = state.lock();
        let list = [
            (Msg, state.has_message()),
            (Demo, state.demo_mode().is_some()),
        ];
        list.into_iter()
            .chain(self::wanted(&state))
            .find(|(kind, wanted)| *wanted && kind.label() == label)
    };
    if let Some((kind, _)) = wanted {
        let app = app.clone();
        // Windows cannot be created inside an event handler.
        tauri::async_runtime::spawn(async move { open(&app, kind) });
    }
}
