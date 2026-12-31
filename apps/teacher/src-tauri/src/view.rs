//! One student's screen in a window of its own (4.4.5–4.4.7). The window can turn to another
//! student. Nobody sets the quality of the picture: it follows the network.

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
use linor_net::tiles::{pack_for_ui, read_timed_frame, TileSender, TileStore};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, Window};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

/// Windows open at the same time (4.4.7).
pub const MAX_VIEWS: usize = 4;
/// The computer frees its only place when the stream ends.
const END_WAIT: Duration = Duration::from_secs(5);
const REST: usize = 64 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    /// The first one over the internet (6.5.1).
    Economy,
    Fast,
    Sharp,
}

impl Level {
    fn lower(self) -> Self {
        match self {
            Self::Sharp => Self::Fast,
            _ => Self::Economy,
        }
    }

    /// The next level, and how many times more bytes the same picture has there.
    fn higher(self) -> Option<(Self, u32)> {
        match self {
            Self::Economy => Some((Self::Fast, 2)),
            Self::Fast => Some((Self::Sharp, 6)),
            Self::Sharp => None,
        }
    }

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

/// A smaller picture tells more about the distance than about the speed.
const MEASURED: usize = 32 << 10;
/// Pictures that agree before the level changes.
const AGREE: u32 = 3;
/// Pictures slower than this come too late at five in a second.
const SLOW: Duration = Duration::from_millis(400);
const VERY_SLOW: Duration = Duration::from_millis(1_500);
/// A better level must still be this fast.
const QUICK: Duration = Duration::from_millis(200);
/// How long a level that was too much is not tried again; it doubles every time.
const REST_FIRST: Duration = Duration::from_secs(30);
const REST_MAX: Duration = Duration::from_secs(300);

/// Chooses the level by how fast the last pictures came.
struct Pace {
    level: Level,
    slow: u32,
    quick: u32,
    /// Not up before this.
    up_at: Option<Instant>,
    rest: Duration,
}

impl Pace {
    fn new(over_net: bool) -> Self {
        Self {
            level: if over_net {
                Level::Economy
            } else {
                Level::Fast
            },
            slow: 0,
            quick: 0,
            up_at: None,
            rest: REST_FIRST,
        }
    }

    fn down(&mut self, now: Instant) {
        self.level = self.level.lower();
        (self.slow, self.quick) = (0, 0);
        self.up_at = Some(now + self.rest);
        self.rest = (self.rest * 2).min(REST_MAX);
    }

    /// One picture has come. `true`: the level has changed.
    fn seen(&mut self, bytes: usize, took: Duration, now: Instant) -> bool {
        // Even a small picture that needs so long shows a bad network.
        if bytes < MEASURED && took < VERY_SLOW {
            return false;
        }
        let before = self.level;
        if took > SLOW {
            self.quick = 0;
            self.slow += 1;
            if before != Level::Economy && (self.slow >= AGREE || took >= VERY_SLOW) {
                self.down(now);
            }
        } else {
            self.slow = 0;
            let next = before.higher().filter(|(_, more)| took * *more <= QUICK);
            self.quick = next.map_or(0, |_| self.quick + 1);
            let rested = self.up_at.is_none_or(|at| now >= at);
            if let Some((level, _)) = next.filter(|_| rested && self.quick >= AGREE) {
                self.level = level;
                self.quick = 0;
            }
        }
        self.level != before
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
    /// Gives back what is known of the network, for the next stream.
    task: JoinHandle<Pace>,
}

#[derive(Default)]
struct State {
    /// Labels of the windows, and the computer that each shows.
    windows: HashMap<String, Pk>,
    /// Number of the last window: a label is not used again.
    last: u64,
    views: HashMap<Pk, View>,
}

impl State {
    fn label_of(&self, pk: &Pk) -> Option<String> {
        let mut windows = self.windows.iter();
        windows.find_map(|(label, shown)| (shown == pk).then(|| label.clone()))
    }
}

#[derive(Default)]
pub struct Views(Mutex<State>);

impl Views {
    /// Takes a place for a window and gives its label. `None`: the computer has one already.
    pub fn add_window(&self, pk: &Pk) -> Result<Option<String>> {
        let mut state = lock(&self.0);
        if state.label_of(pk).is_some() {
            return Ok(None);
        }
        if state.windows.len() >= MAX_VIEWS {
            return Err(AppError::new("view_limit").with("max", MAX_VIEWS));
        }
        state.last += 1;
        let label = format!("{LABEL}{}", state.last);
        state.windows.insert(label.clone(), pk.clone());
        Ok(Some(label))
    }

    /// The window shows another computer from now on. Returns the one before; `None`: another
    /// window has the new one.
    pub fn turn(&self, label: &str, to: &Pk) -> Option<Pk> {
        let mut state = lock(&self.0);
        if state.label_of(to).is_some() {
            return None;
        }
        let before = state.windows.get_mut(label)?;
        let before = std::mem::replace(before, to.clone());
        state.views.remove(&before);
        Some(before)
    }

    /// The window has gone, and its stream with it. Returns the computer that it showed.
    pub fn close(&self, label: &str) -> Option<Pk> {
        let mut state = lock(&self.0);
        let pk = state.windows.remove(label)?;
        state.views.remove(&pk);
        Some(pk)
    }

    pub fn is_open(&self, pk: &Pk) -> bool {
        lock(&self.0).label_of(pk).is_some()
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

/// Labels of the windows: this and a number (`capabilities/view.json`).
const LABEL: &str = "view-";

pub fn is_view(label: &str) -> bool {
    label.starts_with(LABEL)
}

fn bring_forward(handle: &AppHandle, label: &str) {
    // Without it the window is just being opened.
    if let Some(window) = handle.get_webview_window(label) {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn name_of(app: &App, pk: &Pk) -> Result<String> {
    let known = app.db.agents()?.into_iter().find(|r| r.agent_pk == *pk);
    Ok(known.ok_or_else(|| AppError::new("not_found"))?.pc_name)
}

/// Opens a window for the screen of one computer, or shows the open one. `control`: the page
/// takes the mouse and the keyboard of the computer too.
pub fn window(app: &App, handle: &AppHandle, pk: &Pk, control: bool) -> Result<()> {
    let shown = lock(&app.views.0).label_of(pk);
    if let Some(label) = shown {
        bring_forward(handle, &label);
        if control {
            let _ = handle.emit_to(&label, "control_asked", ());
        }
        return Ok(());
    }
    rpc_of(app, pk)?;
    let name = name_of(app, pk)?;
    let Some(label) = app.views.add_window(pk)? else {
        return Ok(());
    };
    // The page reads there what it shows.
    let wish = if control { "+control" } else { "" };
    let page = WebviewUrl::App(format!("index.html#{pk}{wish}").into());
    let window = WebviewWindowBuilder::new(handle, &label, page)
        .title(name)
        .inner_size(1100.0, 700.0)
        .min_inner_size(640.0, 480.0)
        .build();
    if let Err(e) = window {
        app.views.close(&label);
        return Err(e.into());
    }
    Ok(())
}

/// Shows another computer in this window. `false`: it has a window, which comes forward.
pub fn turn(app: &App, window: &Window, pk: &Pk) -> Result<bool> {
    let name = name_of(app, pk)?;
    let Some(before) = app.views.turn(window.label(), pk) else {
        let other = lock(&app.views.0).label_of(pk);
        bring_forward(window.app_handle(), &other.unwrap_or_default());
        return Ok(false);
    };
    app.inputs.stop(&before);
    let _ = window.set_title(&name);
    Ok(true)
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
    channel: Channel,
    ended: Channel<&'static str>,
) -> Result<()> {
    let rpc = rpc_of(app, pk)?;
    let (opened, wait) = oneshot::channel();
    let mut pace = Pace::new(app.engine.over_internet(pk));
    loop {
        let old = {
            let mut state = lock(&app.views.0);
            if state.label_of(pk).is_none() {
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
                let task = tokio::spawn(stream.run(rpc, pace, opened, ended));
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
        if let Ok(known) = old.task.await {
            pace = known;
        }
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

/// Why a stream has ended.
enum End {
    /// The window has gone or wants a new one.
    Closed,
    /// A new stream with another quality comes; the page keeps its picture meanwhile.
    Level,
    Told(&'static str),
}

impl ViewStream {
    async fn run(
        mut self,
        rpc: RpcClient,
        mut pace: Pace,
        opened: oneshot::Sender<Result<()>>,
        ended: Channel<&'static str>,
    ) -> Pace {
        let mut opened = Some(opened);
        let reason = loop {
            match self.stream(&rpc, &mut pace, &mut opened).await {
                Ok(End::Level) => {}
                Ok(End::Closed) => return pace,
                Ok(End::Told(reason)) => break reason,
                Err(e) => match opened.take() {
                    Some(opened) => {
                        let _ = opened.send(Err(e));
                        return pace;
                    }
                    None => break "view_lost",
                },
            }
        };
        let over = !self.app.engine.lesson_active();
        let _ = ended.send(if over { "no_lesson" } else { reason });
        pace
    }

    async fn stream(
        &mut self,
        rpc: &RpcClient,
        pace: &mut Pace,
        opened: &mut Option<oneshot::Sender<Result<()>>>,
    ) -> Result<End> {
        let args = pace.level.args();
        let open = tokio::select! {
            open = rpc.open_stream::<Value>("screen.view", &args) => open,
            () = async { while self.asked.recv().await.is_some() {} } => return Ok(End::Closed),
        };
        let (_, mut send, mut recv) = open.map_err(view_error)?;
        if let Some(opened) = opened.take() {
            let _ = opened.send(Ok(()));
        }
        let read = async {
            loop {
                let (frame, took) = match read_timed_frame(&mut recv).await {
                    Ok(read) => read,
                    Err(e) => {
                        tracing::debug!("view: {e}");
                        // The next try asks for less.
                        pace.down(Instant::now());
                        return End::Told("view_lost");
                    }
                };
                self.app.traffic.add(Stream::View, &self.pk, frame.bytes());
                {
                    let mut page = lock(&self.page);
                    page.store.apply_remote(&frame);
                    page.push();
                }
                if pace.seen(frame.bytes(), took, Instant::now()) {
                    tracing::debug!("view: {:?}", pace.level);
                    return End::Level;
                }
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
        let end = tokio::select! {
            end = read => end,
            () = write => End::Closed,
            () = engine.until(|| !engine.lesson_active()) => End::Told("no_lesson"),
        };
        let _ = send.finish();
        // The end of the other side means that its place is free.
        let _ = tokio::time::timeout(END_WAIT, recv.read_to_end(REST)).await;
        Ok(end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIG: usize = 200 << 10;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_level_follows_the_network() {
        let now = Instant::now();
        let mut pace = Pace::new(true);
        assert_eq!(pace.level, Level::Economy);
        // Two quick pictures are not enough, and small ones do not count.
        for _ in 0..2 {
            assert!(!pace.seen(BIG, ms(20), now));
        }
        assert!(!pace.seen(1_000, ms(1), now));
        assert!(pace.seen(BIG, ms(20), now));
        assert_eq!(pace.level, Level::Fast);
        for _ in 0..AGREE {
            pace.seen(BIG, ms(20), now);
        }
        assert_eq!(pace.level, Level::Sharp);
        // Good enough to stay, too slow for more.
        for _ in 0..10 {
            assert!(!pace.seen(BIG, ms(300), now));
        }
        for _ in 0..AGREE {
            pace.seen(BIG, ms(500), now);
        }
        assert_eq!(pace.level, Level::Fast);
        // One very late picture is enough.
        assert!(pace.seen(BIG, ms(2_000), now));
        assert_eq!(pace.level, Level::Economy);
        assert!(!pace.seen(BIG, ms(9_000), now));
        assert_eq!(pace.level, Level::Economy);
    }

    #[test]
    fn a_level_that_was_too_much_waits() {
        let now = Instant::now();
        let quick = |pace: &mut Pace, now| (0..AGREE).any(|_| pace.seen(BIG, ms(5), now));
        let mut pace = Pace::new(false);
        assert_eq!(pace.level, Level::Fast);
        pace.down(now);
        assert!(!quick(&mut pace, now + REST_FIRST - ms(1)));
        assert!(pace.seen(BIG, ms(5), now + REST_FIRST));
        // The second time it waits longer.
        let now = now + REST_FIRST;
        pace.down(now);
        assert!(!quick(&mut pace, now + REST_FIRST));
        assert!(quick(&mut pace, now + REST_FIRST * 2));
        for _ in 0..9 {
            pace.down(now);
        }
        assert_eq!(pace.rest, REST_MAX);
    }
}
