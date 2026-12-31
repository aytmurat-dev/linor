//! A program that the student wants to install (12.2): the file goes to the agent and the
//! administrator decides.

use crate::state::UiState;
use crate::windows;
use linor_core::installs::{InstallState, InstallStep};
use linor_core::proto::UiMsg;
use linor_core::time::now_ms;
use serde::Serialize;
use std::fs::File;
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;
use uuid::Uuid;

/// What the agent says about the request.
#[derive(Debug, Clone, Serialize)]
pub struct Install {
    #[serde(flatten)]
    state: InstallState,
    /// The end of `left_s`.
    ends_ms: i64,
}

impl Install {
    /// Nothing more comes; the window only has to be read.
    pub fn is_over(&self) -> bool {
        use InstallStep::{Code, Installing, Waiting};
        ![Waiting, Code, Installing].contains(&self.state.step)
    }
}

/// An installer that the agent will ask for.
pub struct Upload {
    pub rid: Uuid,
    pub file: File,
}

/// `install.state`.
pub fn state(app: &AppHandle, new: InstallState) {
    let step = new.step;
    let state = app.state::<UiState>();
    let ends_ms = now_ms() + i64::from(new.left_s) * 1000;
    let install = Install {
        state: new,
        ends_ms,
    };
    let is_new = {
        let mut state = state.lock();
        let before = state.install.take().map(|i| i.state.step);
        if step != InstallStep::Cancelled {
            state.install = Some(install);
        }
        before != Some(step)
    };
    match step {
        InstallStep::Cancelled => windows::close(app, windows::Install),
        // The student has sent it a moment ago.
        InstallStep::Waiting => {}
        _ if is_new => windows::open(app, windows::Install),
        _ => {}
    }
}

/// The name that the agent gets, and the size.
fn open_file(path: &Path) -> Option<(File, String, u64)> {
    let name = path.file_name()?.to_str()?.to_owned();
    let file = File::open(path).ok()?;
    let meta = file.metadata().ok().filter(std::fs::Metadata::is_file)?;
    Some((file, name, meta.len()))
}

/// Lets the student choose an installer and sends it. Fails with the reason of the agent, for
/// example `pause 40` (seconds), or with `offline`.
#[tauri::command]
pub async fn install_ask(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, UiState>,
) -> Result<(), String> {
    let (tx, rx) = oneshot::channel();
    let dialog = app.dialog().file().set_parent(&window);
    dialog
        .add_filter("exe, msi", &["exe", "msi"])
        .pick_file(move |path| {
            let _ = tx.send(path);
        });
    let Some(path) = rx.await.ok().flatten().and_then(|p| p.into_path().ok()) else {
        return Ok(());
    };
    // The file may be on a slow disk.
    let opened = tauri::async_runtime::spawn_blocking(move || open_file(&path));
    let (file, name, size) = opened.await.ok().flatten().ok_or("disk")?;
    let rid = Uuid::new_v4();
    let answer = {
        let mut state = state.lock();
        state.sending = Some(name.clone());
        state.upload = Some(Upload { rid, file });
        state.request(rid, UiMsg::InstallAsk { rid, name, size })
    };
    let _ = app.emit("changed", ());
    let result = answer.await.unwrap_or_else(|_| Err("offline".into()));
    {
        let mut state = state.lock();
        state.sending = None;
        state.upload = None;
    }
    let _ = app.emit("changed", ());
    result
}

/// Fails like `install_ask`; `wrong_code 3`: so many attempts are left.
#[tauri::command]
pub async fn install_code(state: State<'_, UiState>, code: String) -> Result<(), String> {
    let rid = Uuid::new_v4();
    let answer = state.lock().request(rid, UiMsg::InstallCode { rid, code });
    answer.await.unwrap_or_else(|_| Err("offline".into()))
}

/// The agent answers with a state, and that closes the window.
#[tauri::command]
pub fn install_cancel(state: State<UiState>) {
    state.lock().send(UiMsg::InstallCancel);
}

/// Closes the window. A request goes on without it; its result opens it again.
#[tauri::command]
pub async fn install_close(app: AppHandle) {
    app.state::<UiState>()
        .lock()
        .install
        .take_if(|i| i.is_over());
    windows::close(&app, windows::Install);
}
