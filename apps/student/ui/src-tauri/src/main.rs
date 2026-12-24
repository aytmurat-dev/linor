#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]
//! Student UI: tray icon, messages and the pairing code. Runs as the logged-on user.

mod audio;
mod demo;
mod files;
mod link;
mod login;
mod state;
mod tray;
mod windows;

use linor_core::logging::keep_lines;
use linor_core::proto::{PollAnswer, UiMsg};
use state::{UiInfo, UiState};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindow, WindowEvent};
use uuid::Uuid;

#[tauri::command]
fn ui_info(state: tauri::State<UiState>) -> UiInfo {
    state.info()
}

#[tauri::command]
fn close_message(window: WebviewWindow, state: tauri::State<UiState>, seq: u32) {
    {
        let mut state = state.lock();
        if !state.finish_message(seq) {
            return;
        }
        if state.has_message() {
            drop(state);
            let _ = window.emit("changed", ());
            return;
        }
    }
    if let Err(e) = window.destroy() {
        tracing::error!("close: {e}");
    }
}

/// Async: a window cannot be destroyed inside its own request on the main thread.
#[tauri::command]
async fn poll_answer(app: AppHandle, poll_id: Uuid, option: u32) {
    {
        let state = app.state::<UiState>();
        let mut inner = state.lock();
        if inner.poll.take_if(|p| p.poll_id == poll_id).is_some() {
            inner.send(UiMsg::PollAnswer(PollAnswer { poll_id, option }));
        }
    }
    windows::update_poll(&app);
}

fn pipe_name() -> Option<String> {
    let mut args = std::env::args().skip(1);
    (args.next()? == "--pipe").then(|| args.next())?
}

fn main() -> anyhow::Result<()> {
    let Some(pipe) = pipe_name() else {
        anyhow::bail!("started without --pipe");
    };
    let lines = keep_lines();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(UiState::default())
        .invoke_handler(tauri::generate_handler![
            ui_info,
            close_message,
            poll_answer,
            demo::demo_open,
            demo::demo_refresh,
            audio::audio_open,
            login::login_try,
            login::login_confirm,
            files::open_folder
        ])
        .on_window_event(windows::on_event)
        .setup(move |app| {
            tray::create(app.handle())?;
            tauri::async_runtime::spawn(link::run(app.handle().clone(), pipe, lines));
            Ok(())
        })
        .build(tauri::generate_context!())?
        .run(|app, event| match event {
            // Closing the last window must not end the program: the tray icon stays.
            RunEvent::ExitRequested {
                code: None, api, ..
            } => api.prevent_exit(),
            RunEvent::WindowEvent {
                label,
                event: WindowEvent::Destroyed,
                ..
            } => windows::on_destroyed(app, &label),
            _ => {}
        });
    Ok(())
}
