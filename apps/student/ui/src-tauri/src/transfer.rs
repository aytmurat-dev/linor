//! Files between the agent and the folders of the student, and what the teacher opens here.

use crate::files::Work;
use crate::state::{lock, UiState};
use crate::windows;
use anyhow::ensure;
use linor_core::i18n::t;
use linor_core::proto::UiMsg;
use linor_core::tools::CollectDone;
use linor_net::frame::{write_bin, write_json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tokio::io::AsyncWrite;
use tokio::sync::Mutex;
use uuid::Uuid;

const NOTICE_S: u32 = 8;

fn re(rid: Uuid, result: Result<CollectDone, String>) -> UiMsg {
    let ok = result.is_ok();
    let (done, msg) = match result {
        Ok(done) => (done, String::new()),
        Err(msg) => (CollectDone::default(), msg),
    };
    UiMsg::Re {
        rid,
        ok,
        msg,
        count: done.count,
        skipped: done.skipped,
    }
}

fn notice(app: &AppHandle, key: &str, params: &[(&str, &str)], folder: Option<PathBuf>) {
    {
        let state = app.state::<UiState>();
        let mut state = state.lock();
        let text = t(state.lang(), key, params);
        state.set_message(text, NOTICE_S);
        if let Some(folder) = folder {
            state.set_folder(folder);
        }
    }
    windows::open(app, windows::Msg);
    let _ = app.emit("changed", ());
}

pub fn save(app: &AppHandle, rid: Uuid, folder: &str, name: &str) {
    let state = app.state::<UiState>();
    let result = lock(&state.files).save(rid, folder, name);
    state.send(re(rid, result.map(|()| CollectDone::default())));
}

pub fn chunk(app: &AppHandle, rid: Uuid, bytes: &[u8]) {
    lock(&app.state::<UiState>().files).chunk(rid, bytes);
}

pub fn end(app: &AppHandle, rid: Uuid, commit: bool) {
    let state = app.state::<UiState>();
    let result = lock(&state.files).end(rid, commit);
    let path = match result {
        Ok(Some(path)) => path,
        // The agent does not wait for an answer to a cancelled file.
        Ok(None) => return,
        Err(e) => {
            state.send(re(rid, Err(e)));
            return;
        }
    };
    state.send(re(rid, Ok(CollectDone::default())));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let folder = path.parent().map(Path::to_owned);
    notice(app, "file.received", &[("name", &name)], folder);
}

/// Sends the works in a task of its own, so other messages are read meanwhile.
pub async fn collect<W: AsyncWrite + Send + Unpin>(
    app: AppHandle,
    writer: Arc<Mutex<W>>,
    rid: Uuid,
    folder: String,
) {
    let works = lock(&app.state::<UiState>().files).collect(&folder);
    let result = match works {
        Ok(mut works) => {
            let mut count = 0;
            while let Some(work) = works.next() {
                count += 1;
                if let Err(e) = send(&writer, rid, work).await {
                    // The agent waits for bytes that will not come, and gives up by itself.
                    return tracing::error!("collecting: {e}");
                }
            }
            Ok(works.done(count))
        }
        Err(e) => Err(e),
    };
    if let Err(e) = write_json(&mut *writer.lock().await, &re(rid, result)).await {
        tracing::error!("collecting: {e}");
    }
}

async fn send<W: AsyncWrite + Unpin>(
    writer: &Mutex<W>,
    rid: Uuid,
    mut work: Work,
) -> anyhow::Result<()> {
    let mut writer = writer.lock().await;
    let header = UiMsg::FileData {
        rid,
        rel_path: work.rel_path.clone(),
        size: work.size,
    };
    write_json(&mut *writer, &header).await?;
    let mut left = work.size;
    for _ in 0..work.chunks() {
        // Nobody can change the file, so only a failing disk gives fewer bytes. The next
        // message then ends the connection, because the agent expects bytes.
        let bytes = work.read()?;
        write_bin(&mut *writer, &bytes).await?;
        left = left.saturating_sub(bytes.len() as u64);
    }
    ensure!(left == 0, "{} cannot be read", work.rel_path);
    Ok(())
}

// ---- the student hands a work in ----

pub fn choose_work(app: &AppHandle) {
    let app = app.clone();
    let title = {
        let state = app.state::<UiState>();
        let state = state.lock();
        t(state.lang(), "tray.submit", &[])
    };
    let dialog = app.dialog().file().set_title(title);
    dialog.pick_file(move |file| {
        // The callback must not wait for a long copy.
        let path = file.and_then(|f| f.into_path().ok());
        if let Some(path) = path {
            std::thread::spawn(move || submit(&app, &path));
        }
    });
}

fn submit(app: &AppHandle, path: &Path) {
    let result = lock(&app.state::<UiState>().files).submit(path);
    match result {
        Ok(name) => notice(app, "file.submitted", &[("name", &name)], None),
        Err(e) if e == "too_large" => notice(app, "file.too_large", &[], None),
        Err(e) => {
            tracing::error!("submit: {e}");
            notice(app, "file.submit_failed", &[], None);
        }
    }
}

// ---- sites, programs and folders ----

#[cfg(windows)]
fn open(what: linor_win::error::Result<()>) {
    if let Err(e) = what {
        tracing::error!("open: {e}");
    }
}

#[cfg(windows)]
pub fn open_url(url: &str) {
    open(linor_win::shell::open_url(url));
}

#[cfg(windows)]
pub fn run(path: &str, args: &str) {
    open(linor_win::shell::run_program(Path::new(path), args));
}

#[cfg(not(windows))]
pub fn open_url(_url: &str) {}

#[cfg(not(windows))]
pub fn run(_path: &str, _args: &str) {}

/// The folder of the current message.
#[tauri::command]
pub fn open_folder(state: tauri::State<UiState>) {
    let folder = state.lock().folder();
    #[cfg(windows)]
    if let Some(folder) = folder {
        open(linor_win::shell::open_dir(&folder));
    }
    #[cfg(not(windows))]
    drop(folder);
}
