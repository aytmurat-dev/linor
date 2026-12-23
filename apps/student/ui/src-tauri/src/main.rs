#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]
//! Student UI: tray icon, messages, login, polls, files and the pairing code. Runs as the logged-on user.

mod demo;
mod files;
mod link;
mod login;
mod poll;
mod state;
mod transfer;
mod tray;
mod windows;

use state::{UiInfo, UiState};
use tauri::{RunEvent, WebviewWindow, WindowEvent};

#[tauri::command]
fn ui_info(window: WebviewWindow, state: tauri::State<UiState>) -> UiInfo {
    state.info(window.label())
}

#[tauri::command]
fn close_message(window: WebviewWindow, state: tauri::State<UiState>, seq: u32) {
    if !state.lock().finish_message(seq) {
        return;
    }
    if let Err(e) = window.destroy() {
        tracing::error!("close: {e}");
    }
}

fn pipe_name() -> Option<String> {
    let mut args = std::env::args().skip(1);
    (args.next()? == "--pipe").then(|| args.next())?
}

fn main() -> anyhow::Result<()> {
    let Some(pipe) = pipe_name() else {
        anyhow::bail!("started without --pipe");
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|_, _, _| {}))
        .manage(UiState::default())
        .invoke_handler(tauri::generate_handler![
            ui_info,
            close_message,
            login::login_try,
            login::login_confirm,
            poll::poll_answer,
            transfer::open_folder,
            demo::demo_open,
            demo::demo_refresh
        ])
        .on_window_event(windows::on_event)
        .setup(move |app| {
            tray::create(app.handle())?;
            tauri::async_runtime::spawn(link::run(app.handle().clone(), pipe));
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
