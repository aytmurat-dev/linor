//! One student's screen in a window of its own (4.4.5–4.4.7).

use crate::app::App;
use crate::error::{AppError, Result};
use crate::lesson::rpc_of;
use crate::screens::{lock, Stream};
use base64::prelude::{Engine, BASE64_STANDARD};
use linor_core::consts::CHANNEL_BASE64;
use linor_core::crypto::Pk;
use linor_core::proto::{ErrCode, ViewArgs, ViewCmd};
use linor_net::frame::write_json;
use linor_net::rpc::{RpcClient, RpcError};
use linor_net::tiles::{pack_for_ui, read_tile_frame, TileSender, TileStore};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

/// Windows open at the same time (4.4.7).
pub const MAX_VIEWS: usize = 4;
/// The computer frees its only place when the stream ends.
const END_WAIT: Duration = Duration::from_secs(5);
const REST: usize = 64 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// The usual one over the internet (6.5.1).
    Economy,
    Fast,
    Sharp,
}

impl Preset {
    fn args(self) -> ViewArgs {
        let (max_w, fps, quality) = match self {
            Self::Economy => (960, 3, 45),
            Self::Fast => (960, 5, 50),
            Self::Sharp => (1920, 5, 75),
        };
        ViewArgs {
            max_w,
            fps,
            quality,
        }
    }
}

/// What the page of a window has got.
struct Page {
    store: TileStore,
    sender: TileSender,
    channel: Channel,
}

impl Page {
    fn push(&mut self) {
        if let Some(frame) = self.sender.next_frame(&self.store) {
            let bytes = pack_for_ui(&frame);
            let body = if CHANNEL_BASE64 {
                InvokeResponseBody::Json(format!("\"{}\"", BASE64_STANDARD.encode(bytes)))
            } else {
                InvokeResponseBody::Raw(bytes)
            };
            // Fails only when the page has gone; the window closes the view then.
            let _ = self.channel.send(body);
        }
    }
}

struct View {
    page: Arc<Mutex<Page>>,
    /// Asks the computer for a complete picture. The view ends when this is dropped.
    refresh: mpsc::UnboundedSender<()>,
    task: JoinHandle<()>,
}

#[derive(Default)]
struct State {
    windows: HashSet<Pk>,
    views: HashMap<Pk, View>,
}

#[derive(Default)]
pub struct Views(Mutex<State>);

impl Views {
    /// Takes a place for a window. `false`: it has one, the window is just being opened.
    pub fn add_window(&self, pk: &Pk) -> Result<bool> {
        let mut state = lock(&self.0);
        if !state.windows.contains(pk) && state.windows.len() >= MAX_VIEWS {
            return Err(AppError::new("view_limit").with("max", MAX_VIEWS));
        }
        Ok(state.windows.insert(pk.clone()))
    }

    /// The window has gone, and its stream with it.
    pub fn close(&self, pk: &Pk) {
        let mut state = lock(&self.0);
        state.windows.remove(pk);
        state.views.remove(pk);
    }

    pub fn is_open(&self, pk: &Pk) -> bool {
        lock(&self.0).windows.contains(pk)
    }

    /// The person or the page needs a complete picture.
    pub fn refresh(&self, pk: &Pk) {
        if let Some(view) = lock(&self.0).views.get(pk) {
            let mut page = lock(&view.page);
            page.sender.refresh();
            page.push();
            let _ = view.refresh.send(());
        }
    }
}

/// Labels of the windows: this and the key of the computer in hexadecimal digits.
const LABEL: &str = "view-";

pub fn shown_in(label: &str) -> Option<Pk> {
    Pk::new(label.strip_prefix(LABEL)?).ok()
}

/// Opens a window for the screen of one computer, or shows the open one. `control`: the page
/// takes the mouse and the keyboard of the computer too.
pub fn window(app: &App, handle: &AppHandle, pk: &Pk, control: bool) -> Result<()> {
    let label = format!("{LABEL}{}", pk.as_str());
    if let Some(window) = handle.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        if control {
            let _ = handle.emit_to(&label, "control_asked", ());
        }
        return Ok(());
    }
    rpc_of(app, pk)?;
    let name = app.db.agents()?.into_iter().find(|r| r.agent_pk == *pk);
    let name = name.ok_or_else(|| AppError::new("not_found"))?.pc_name;
    if !app.views.add_window(pk)? {
        return Ok(());
    }
    let page = WebviewUrl::App(
        if control {
            "index.html#control"
        } else {
            "index.html"
        }
        .into(),
    );
    let window = WebviewWindowBuilder::new(handle, label, page)
        .title(name)
        .inner_size(1100.0, 700.0)
        .min_inner_size(640.0, 420.0)
        .build();
    if let Err(e) = window {
        app.views.close(pk);
        return Err(e.into());
    }
    Ok(())
}

fn view_error(e: RpcError) -> AppError {
    match e.remote_code() {
        Some(ErrCode::Busy) => AppError::new("view_busy"),
        Some(ErrCode::NotFound) => AppError::new("view_no_user"),
        _ => e.into(),
    }
}

/// Opens the stream for the window of `pk`; an older stream of the window ends first.
/// `ended` gets the reason when the stream stops by itself.
pub async fn open(
    app: &Arc<App>,
    pk: &Pk,
    preset: Preset,
    channel: Channel,
    ended: Channel<&'static str>,
) -> Result<()> {
    let rpc = rpc_of(app, pk)?;
    let (opened, wait) = oneshot::channel();
    loop {
        let old = {
            let mut state = lock(&app.views.0);
            if !state.windows.contains(pk) {
                return Err(AppError::new("not_found"));
            }
            if let Some(old) = state.views.remove(pk) {
                old
            } else {
                let page = Arc::new(Mutex::new(Page {
                    store: TileStore::default(),
                    sender: TileSender::default(),
                    channel,
                }));
                let (refresh, asked) = mpsc::unbounded_channel();
                let stream = ViewStream {
                    app: app.clone(),
                    pk: pk.clone(),
                    page: page.clone(),
                    asked,
                };
                let task = tokio::spawn(stream.run(rpc, preset.args(), opened, ended));
                let view = View {
                    page,
                    refresh,
                    task,
                };
                state.views.insert(pk.clone(), view);
                break;
            }
        };
        drop(old.refresh);
        let _ = old.task.await;
    }
    // Without an answer the window was closed meanwhile.
    wait.await.map_err(|_| AppError::new("not_found"))?
}

struct ViewStream {
    app: Arc<App>,
    pk: Pk,
    page: Arc<Mutex<Page>>,
    asked: mpsc::UnboundedReceiver<()>,
}

impl ViewStream {
    async fn run(
        mut self,
        rpc: RpcClient,
        args: ViewArgs,
        opened: oneshot::Sender<Result<()>>,
        ended: Channel<&'static str>,
    ) {
        let open = tokio::select! {
            open = rpc.open_stream::<Value>("screen.view", &args) => open,
            () = async { while self.asked.recv().await.is_some() {} } => return,
        };
        let (mut send, mut recv) = match open {
            Ok((_, send, recv)) => (send, recv),
            Err(e) => {
                let _ = opened.send(Err(view_error(e)));
                return;
            }
        };
        let _ = opened.send(Ok(()));
        let read = async {
            loop {
                let frame = match read_tile_frame(&mut recv).await {
                    Ok(frame) => frame,
                    Err(e) => return tracing::debug!("view: {e}"),
                };
                let traffic = &self.app.traffic;
                traffic.add(Stream::View, &self.pk, frame.bytes());
                let mut page = lock(&self.page);
                page.store.apply_remote(&frame);
                page.push();
            }
        };
        let write = async {
            while self.asked.recv().await.is_some() {
                if write_json(&mut send, &ViewCmd::Refresh).await.is_err() {
                    // The reader tells that the stream has ended.
                    std::future::pending::<()>().await;
                }
            }
        };
        let engine = &self.app.engine;
        let over = || !engine.lesson_active();
        let reason = tokio::select! {
            () = read => Some("view_lost"),
            () = write => None,
            () = engine.until(over) => Some("no_lesson"),
        };
        let _ = send.finish();
        // The end of the other side means that its place is free.
        let _ = tokio::time::timeout(END_WAIT, recv.read_to_end(REST)).await;
        if let Some(reason) = reason {
            let reason = if over() { "no_lesson" } else { reason };
            let _ = ended.send(reason);
        }
    }
}
