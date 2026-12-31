#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]
//! Student UI: tray icon, messages and the pairing code. Runs as the logged-on user.

mod audio;
mod demo;
mod files;
mod installs;
mod link;
mod login;
mod state;
mod tray;
mod windows;

use linor_core::logging::keep_lines;
use linor_core::proto::{PollAnswer, UiMsg};
use state::{Poll, PollState, UiInfo, UiState};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindow, WindowEvent};
use uuid::Uuid;

#[tauri::command]
fn ui_info(state: tauri::State<UiState>) -> UiInfo {
    state.info()
}

#[tauri::command]
fn close_message(window: WebviewWindow, state: tauri::State<UiState>, seq: u32) {
    if state.lock().finish_message(seq) {
        if let Err(e) = window.destroy() {
            tracing::error!("close: {e}");
        }
    }
}

#[tauri::command]
fn close_notice(window: WebviewWindow, state: tauri::State<UiState>, seq: u32) {
    let more = {
        let mut state = state.lock();
        if !state.finish_notice(seq) {
            return;
        }
        state.has_notice()
    };
    if more {
        let _ = window.emit("changed", ());
    } else if let Err(e) = window.destroy() {
        tracing::error!("close: {e}");
    }
}

#[tauri::command]
fn poll_answer(app: AppHandle, state: tauri::State<UiState>, poll_id: Uuid, option: u32) {
    let mut inner = state.lock();
    let open = |p: &&mut Poll| p.poll_id == poll_id && p.state == PollState::Open;
    let Some(poll) = inner.poll.as_mut().filter(open) else {
        return;
    };
    poll.state = PollState::Sent;
    poll.answer = Some(option);
    inner.send(UiMsg::PollAnswer(PollAnswer { poll_id, option }));
    drop(inner);
    let _ = app.emit("changed", ());
}

/// Async: a window cannot be destroyed inside its own request on the main thread.
#[tauri::command]
async fn poll_close(app: AppHandle, poll_id: Uuid) {
    let done = |p: &mut Poll| p.poll_id == poll_id && p.state != PollState::Open;
    app.state::<UiState>().lock().poll.take_if(done);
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
            close_notice,
            poll_answer,
            poll_close,
            tray::menu_do,
            windows::menu_fit,
            windows::control_show,
            demo::demo_open,
            demo::demo_refresh,
            audio::audio_open,
            login::login_try,
            login::login_confirm,
            files::open_folder,
            installs::install_ask,
            installs::install_code,
            installs::install_cancel,
            installs::install_close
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
