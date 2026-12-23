//! The three small windows. They are created on demand and destroyed when closed.

use crate::state::UiState;
use linor_core::i18n::t;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

pub use Kind::{About, Msg, Pending};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    About,
    Msg,
    Pending,
}

const PENDING_SIZE: LogicalSize<f64> = LogicalSize::new(320.0, 130.0);
const MARGIN: f64 = 12.0;

impl Kind {
    fn label(self) -> &'static str {
        match self {
            About => "about",
            Msg => "msg",
            Pending => "pending",
        }
    }
}

/// Opens the window, or brings the open one to the front.
pub fn open(app: &AppHandle, kind: Kind) {
    if let Some(window) = app.get_webview_window(kind.label()) {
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
            move_to_corner(&window)?;
            window.show()?;
        }
    }
    Ok(())
}

/// Bottom right corner of the primary monitor, above the taskbar.
fn move_to_corner(window: &WebviewWindow) -> tauri::Result<()> {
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
        area.position.y + offset(area.size.height, size.height),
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

pub fn on_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        if window.label() == Pending.label() {
            api.prevent_close();
        } else if window.label() == Msg.label() {
            window.state::<UiState>().lock().drop_message();
        }
    }
}

/// A message that arrived while the window was closing still has to be shown.
pub fn on_destroyed(app: &AppHandle, label: &str) {
    if label == Msg.label() && app.state::<UiState>().lock().has_message() {
        let app = app.clone();
        // Windows cannot be created inside an event handler.
        tauri::async_runtime::spawn(async move { open(&app, Msg) });
    }
}
