//! The voice of the teacher (6.7): an invisible window plays it.

use crate::demo::body;
use crate::state::UiState;
use crate::windows;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

/// The running voice.
#[derive(Default)]
pub struct Audio {
    /// The page, when it is ready; what comes earlier is lost.
    page: Option<Channel>,
}

pub fn start(app: &AppHandle) {
    app.state::<UiState>().lock().audio = Some(Audio::default());
    windows::open(app, windows::Audio);
}

/// One Opus packet.
pub fn play(app: &AppHandle, packet: Vec<u8>) {
    if let Some(Audio { page: Some(page) }) = &app.state::<UiState>().lock().audio {
        // Fails only when the page has gone.
        let _ = page.send(body(packet));
    }
}

pub fn stop(app: &AppHandle) {
    let ended = app.state::<UiState>().lock().audio.take();
    if ended.is_some() {
        windows::close(app, windows::Audio);
    }
}

/// The page is ready for packets.
#[tauri::command]
pub fn audio_open(state: State<UiState>, channel: Channel) {
    if let Some(audio) = &mut state.lock().audio {
        audio.page = Some(channel);
    }
}
