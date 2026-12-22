#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]
//! Student UI: tray icon, messages and the pairing code. Runs as the logged-on user.

mod link;
mod state;
mod tray;
mod windows;

use state::{UiInfo, UiState};
use tauri::{RunEvent, WebviewWindow};

#[tauri::command]
fn ui_info(state: tauri::State<UiState>) -> UiInfo {
    state.info()
}

#[tauri::command]
fn close_window(window: WebviewWindow) {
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
        .plugin(tauri_plugin_single_instance::init(|_, _, _| {}))
        .manage(UiState::default())
        .invoke_handler(tauri::generate_handler![ui_info, close_window])
        .on_window_event(windows::on_event)
        .setup(move |app| {
            tray::create(app.handle())?;
            tauri::async_runtime::spawn(link::run(app.handle().clone(), pipe));
            Ok(())
        })
        .build(tauri::generate_context!())?
        .run(|_, event| {
            // Closing the last window must not end the program: the tray icon stays.
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
    Ok(())
}
