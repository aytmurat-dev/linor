//! The teacher's screen in a window of this program (4.5.6, 4.5.7).

use crate::state::UiState;
use crate::{tray, windows};
use base64::prelude::{Engine, BASE64_STANDARD};
use linor_core::consts::CHANNEL_BASE64;
use linor_core::proto::DemoMode;
use linor_net::tiles::{pack_for_ui, TileFrame, TileSender, TileStore};
use std::time::{Duration, Instant};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State};

/// Without a frame for this time the window closes.
const SILENCE: Duration = Duration::from_secs(30);
const CHECK: Duration = Duration::from_secs(1);

pub struct Demo {
    mode: DemoMode,
    /// The newest picture: the page is ready later than the first frame.
    store: TileStore,
    page: Option<(Channel, TileSender)>,
    last: Instant,
}

impl Demo {
    pub fn new(mode: DemoMode) -> Self {
        Self {
            mode,
            store: TileStore::default(),
            page: None,
            last: Instant::now(),
        }
    }

    pub fn mode(&self) -> DemoMode {
        self.mode
    }

    fn push(&mut self) {
        let Some((channel, sender)) = &mut self.page else {
            return;
        };
        if let Some(frame) = sender.next_frame(&self.store) {
            // Fails only when the page has gone; a new page opens its own channel.
            let _ = channel.send(body(pack_for_ui(&frame)));
        }
    }
}

pub fn body(bytes: Vec<u8>) -> InvokeResponseBody {
    if CHANNEL_BASE64 {
        InvokeResponseBody::Json(format!("\"{}\"", BASE64_STANDARD.encode(bytes)))
    } else {
        InvokeResponseBody::Raw(bytes)
    }
}

pub fn start(app: &AppHandle, mode: DemoMode) {
    app.state::<UiState>().lock().demo = Some(Demo::new(mode));
    windows::open(app, windows::Demo);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(CHECK).await;
            let last = app.state::<UiState>().lock().demo.as_ref().map(|d| d.last);
            match last {
                Some(last) if last.elapsed() > SILENCE => {
                    tracing::warn!("no pictures, the demonstration is closed");
                    stop(&app);
                    if let Err(e) = tray::update(&app) {
                        tracing::error!("tray: {e}");
                    }
                    let _ = app.emit("changed", ());
                }
                Some(_) => {}
                None => return,
            }
        }
    });
}

pub fn show(app: &AppHandle, frame: &TileFrame) {
    if let Some(demo) = &mut app.state::<UiState>().lock().demo {
        demo.store.apply_remote(frame);
        demo.last = Instant::now();
        demo.push();
    }
}

pub fn stop(app: &AppHandle) {
    let ended = app.state::<UiState>().lock().demo.take();
    if ended.is_some() {
        windows::close(app, windows::Demo);
    }
}

/// The page is ready for pictures.
#[tauri::command]
pub fn demo_open(state: State<UiState>, channel: Channel) {
    if let Some(demo) = &mut state.lock().demo {
        demo.page = Some((channel, TileSender::default()));
        demo.push();
    }
}

/// The page needs a complete picture.
#[tauri::command]
pub fn demo_refresh(state: State<UiState>) {
    if let Some(demo) = &mut state.lock().demo {
        if let Some((_, sender)) = &mut demo.page {
            sender.refresh();
        }
        demo.push();
    }
}
