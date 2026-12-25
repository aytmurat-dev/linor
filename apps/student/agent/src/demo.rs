//! The teacher's screen on this computer (4.5.4, 4.5.5).

use crate::app::{lock, App, Inner};
use crate::commands::{check_caller, empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use linor_core::proto::{DemoArgs, DemoMode, DemoStartArgs, ErrCode, UiMsg};
use linor_net::iroh::endpoint::RecvStream;
use linor_net::tiles::{read_tile_frame, TileFrame, TileSender, TileStore, MAX_SIDE};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use uuid::Uuid;

/// A demonstration without a frame for this time is over: a complete frame comes every ten
/// seconds, so the teacher has gone (4.5.7).
const SILENCE: Duration = Duration::from_secs(30);

struct Running {
    id: Uuid,
    mode: DemoMode,
    size: (u32, u32),
    /// The newest picture, also for a student UI that connects later.
    store: TileStore,
    last: Instant,
}

pub struct Demo {
    running: Mutex<Option<Running>>,
    changed: watch::Sender<()>,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            running: Mutex::default(),
            changed: watch::Sender::new(()),
        }
    }
}

impl Demo {
    pub fn watch(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    /// A demonstration that covers the whole screen.
    pub fn is_full(&self) -> bool {
        lock(&self.running)
            .as_ref()
            .is_some_and(|d| d.mode == DemoMode::Full)
    }

    pub(crate) fn is(&self, id: Uuid) -> bool {
        self.id() == Some(id)
    }

    pub(crate) fn id(&self) -> Option<Uuid> {
        lock(&self.running).as_ref().map(|d| d.id)
    }
}

/// What one computer behind this one has got (6.6.4).
#[derive(Default)]
pub struct PeerOutput {
    shown: Option<Uuid>,
    sender: TileSender,
}

/// The next thing to do for a computer behind this one.
pub enum PeerOut {
    Start(DemoStartArgs),
    Stop(DemoArgs),
    Tiles(TileFrame),
}

impl PeerOutput {
    pub fn next(&mut self, demo: &Demo, wanted: Uuid) -> Option<PeerOut> {
        let running = lock(&demo.running);
        let running = running.as_ref().filter(|d| d.id == wanted);
        let Some(running) = running else {
            let demo_id = self.shown.take()?;
            return Some(PeerOut::Stop(DemoArgs { demo_id }));
        };
        if self.shown.is_none() {
            self.shown = Some(wanted);
            self.sender = TileSender::default();
            return Some(PeerOut::Start(DemoStartArgs {
                demo_id: wanted,
                mode: running.mode,
                w: running.size.0,
                h: running.size.1,
            }));
        }
        self.sender.next_frame(&running.store).map(PeerOut::Tiles)
    }
}

/// What one connected student UI has got.
#[derive(Default)]
pub struct DemoOutput {
    shown: Option<Uuid>,
    sender: TileSender,
}

/// The next thing to write to the student UI.
#[derive(Debug, PartialEq, Eq)]
pub enum DemoOut {
    Msg(UiMsg),
    Tiles(TileFrame),
}

impl DemoOutput {
    pub fn next(&mut self, demo: &Demo) -> Option<DemoOut> {
        let running = lock(&demo.running);
        let id = running.as_ref().map(|d| d.id);
        if self.shown.is_some() && self.shown != id {
            self.shown = None;
            return Some(DemoOut::Msg(UiMsg::DemoStop));
        }
        let running = running.as_ref()?;
        if self.shown.is_none() {
            self.shown = id;
            self.sender = TileSender::default();
            return Some(DemoOut::Msg(UiMsg::DemoStart {
                mode: running.mode,
                w: running.size.0,
                h: running.size.1,
            }));
        }
        self.sender.next_frame(&running.store).map(DemoOut::Tiles)
    }
}

impl App {
    /// Ends the demonstration, whichever it is. Later calls do nothing.
    pub(crate) fn stop_demo(&self, inner: &Inner) {
        if lock(&self.demo.running).take().is_some() {
            self.demo.changed.send_replace(());
            self.apply_focus_keys(inner);
            self.changed();
        }
    }

    /// Called once a second.
    pub(crate) fn expire_demo(&self, inner: &Inner) {
        let last = lock(&self.demo.running).as_ref().map(|d| d.last);
        if last.is_some_and(|last| last.elapsed() > SILENCE) {
            tracing::warn!("the demonstration has stopped without a message");
            self.stop_demo(inner);
        }
    }

    /// Returns false when this demonstration is over.
    fn demo_frame(&self, id: Uuid, frame: &TileFrame) -> bool {
        let mut running = lock(&self.demo.running);
        let Some(demo) = running.as_mut().filter(|d| d.id == id) else {
            return false;
        };
        demo.store.apply_remote(frame);
        demo.last = Instant::now();
        self.demo.changed.send_replace(());
        true
    }
}

/// The grant of a distributor is for one demonstration.
fn check_grant(ctx: &ConnCtx, demo_id: Uuid) -> Result<(), CmdError> {
    if ctx.demo_id.is_none_or(|id| id == demo_id) {
        return Ok(());
    }
    Err(CmdError::new(ErrCode::Forbidden, "another demonstration"))
}

pub fn start(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: DemoStartArgs = parse(args)?;
    check_grant(ctx, args.demo_id)?;
    if !(1..=MAX_SIDE).contains(&args.w) || !(1..=MAX_SIDE).contains(&args.h) {
        return Err(CmdError::new(ErrCode::BadRequest, "size"));
    }
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "demo.start")?;
    if inner.locked {
        return Err(CmdError::new(ErrCode::Conflict, "the screen is locked"));
    }
    tracing::info!(mode = ?args.mode, "demonstration");
    // Another one is replaced.
    *lock(&app.demo.running) = Some(Running {
        id: args.demo_id,
        mode: args.mode,
        size: (args.w, args.h),
        store: TileStore::default(),
        last: Instant::now(),
    });
    app.demo.changed.send_replace(());
    app.apply_focus_keys(&inner);
    app.changed();
    empty()
}

pub fn stop(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: DemoArgs = parse(args)?;
    check_grant(ctx, args.demo_id)?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "demo.stop")?;
    // A late message must not end a newer demonstration.
    if app.demo.is(args.demo_id) {
        app.stop_demo(&inner);
    }
    empty()
}

/// Receives `demo.frames` until the teacher ends the stream or the demonstration is over.
pub async fn frames(app: &Arc<App>, ctx: &ConnCtx, args: Value, recv: &mut RecvStream) -> Reply {
    check_caller(app, ctx, "demo.frames")?;
    let args: DemoArgs = parse(args)?;
    check_grant(ctx, args.demo_id)?;
    let over = || CmdError::new(ErrCode::NotFound, "no such demonstration");
    if !app.demo.is(args.demo_id) {
        return Err(over());
    }
    let mut changed = app.demo.watch();
    loop {
        let read = read_tile_frame(recv);
        tokio::pin!(read);
        let frame = loop {
            tokio::select! {
                frame = &mut read => break frame,
                _ = changed.changed() => {
                    if !app.demo.is(args.demo_id) {
                        return Err(over());
                    }
                }
            }
        };
        // The distributor is one of the students' computers: it shows nothing of its own.
        if let (Some(_), Ok(frame)) = (ctx.demo_id, &frame) {
            if !frame.is_sealed_by(&ctx.peer_pk, args.demo_id) {
                tracing::warn!("a picture without the seal of the teacher");
                return Err(CmdError::new(ErrCode::Forbidden, "seal"));
            }
        }
        match frame {
            Ok(frame) if app.demo_frame(args.demo_id, &frame) => {}
            Ok(_) => return Err(over()),
            // The end of the stream; `demo.stop` or the silence ends the demonstration.
            Err(e) => {
                tracing::debug!("demonstration: {e}");
                return empty();
            }
        }
    }
}
