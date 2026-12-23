//! Pictures of the student's screen for the owner of the lesson (4.2, 4.4).

use crate::app::{lock, App, Inner};
use crate::commands::{check, check_caller, owned_lesson, parse, CmdError};
use crate::conn::ConnCtx;
use crate::ops::Via;
use linor_core::consts::{THUMB_WAIT_MS, VIEW_WRITE_MS};
use linor_core::proto::{ErrCode, HelperMsg, ThumbArgs, ThumbEvent, ThumbFrame, ViewArgs, ViewCmd};
use linor_core::time::now_ms;
use linor_net::frame::{read_json, write_bin, write_json, FrameError};
use linor_net::iroh::endpoint::{RecvStream, SendStream};
use linor_net::rpc::reply_ok;
use linor_net::tiles::{write_tile_frame, TileFrame, TileSender, TileStore};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{oneshot, watch, Notify};
use tokio::time::{sleep_until, timeout, Instant};
use uuid::Uuid;
use xxhash_rust::xxh3::xxh3_64;

/// Average time of a picture that makes the pictures rarer, and the one that ends it (4.6.1).
const SLOW: Duration = Duration::from_millis(200);
const FAST: Duration = Duration::from_millis(80);
const MAX_INTERVAL: Duration = Duration::from_millis(5000);
const MEASURED: usize = 10;

/// Answer of the helper to `cap.thumb`.
#[derive(Debug, PartialEq, Eq)]
pub enum Thumb {
    Picture {
        w: u32,
        h: u32,
        jpeg: Vec<u8>,
    },
    Locked,
    /// No picture this time, for example during `Ctrl+Alt+Del`.
    Failed,
    NoUser,
}

struct View {
    id: Uuid,
    store: TileStore,
}

pub struct Screen {
    /// One request to the helper at a time.
    gate: tokio::sync::Mutex<()>,
    waiting: Mutex<Option<(Uuid, oneshot::Sender<Thumb>)>>,
    /// The only `screen.view` of this computer.
    view: Mutex<Option<View>>,
    /// The view has a new picture or has ended.
    view_wake: Notify,
    /// Changes when a lesson ends; every stream ends then.
    over: watch::Sender<()>,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            gate: tokio::sync::Mutex::default(),
            waiting: Mutex::default(),
            view: Mutex::default(),
            view_wake: Notify::new(),
            over: watch::Sender::new(()),
        }
    }
}

impl Screen {
    pub fn lesson_over(&self) {
        self.over.send_replace(());
    }
}

/// The student sees the orange tray icon while this value lives (4.2.4).
struct Watching {
    app: Arc<App>,
    over: watch::Receiver<()>,
}

impl Watching {
    /// The caller has checked the owner under the same lock, so a lesson that ends now also
    /// ends the stream.
    fn new(app: &Arc<App>, inner: &mut Inner) -> Self {
        inner.watchers += 1;
        app.send_tray(inner);
        Self {
            app: app.clone(),
            over: app.screen.over.subscribe(),
        }
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        let mut inner = self.app.inner();
        inner.watchers -= 1;
        self.app.send_tray(&inner);
    }
}

/// Interval of the pictures. A slow computer gets fewer of them.
struct Pace {
    asked: Duration,
    now: Duration,
    times: VecDeque<Duration>,
}

impl Pace {
    fn new(asked: Duration) -> Self {
        Self {
            asked,
            now: asked,
            times: VecDeque::new(),
        }
    }

    fn took(&mut self, time: Duration) {
        self.times.push_back(time);
        if self.times.len() < MEASURED {
            return;
        }
        let average = self.times.iter().sum::<Duration>() / 10;
        let new = if average > SLOW {
            (self.now * 2).min(MAX_INTERVAL)
        } else if average < FAST {
            self.asked
        } else {
            self.now
        };
        if new == self.now {
            self.times.pop_front();
        } else {
            tracing::info!(?average, interval = ?new, "interval of the pictures");
            self.now = new;
            self.times.clear();
        }
    }
}

impl App {
    /// Asks the helper for one small picture.
    pub async fn thumb(&self, max_w: u32, quality: u8) -> Thumb {
        let _one = self.screen.gate.lock().await;
        let (answer, wait) = oneshot::channel();
        let rid = Uuid::new_v4();
        *lock(&self.screen.waiting) = Some((rid, answer));
        let sent = self.helper.send(HelperMsg::CapThumb {
            rid,
            max_w,
            quality,
        });
        if !sent {
            return Thumb::NoUser;
        }
        match timeout(Duration::from_millis(THUMB_WAIT_MS), wait).await {
            Ok(Ok(thumb)) => thumb,
            // The helper has gone.
            Ok(Err(_)) => Thumb::NoUser,
            Err(_) => Thumb::Failed,
        }
    }

    /// `re` of the helper with its picture.
    pub(crate) fn thumb_answer(&self, rid: Uuid, thumb: Thumb) {
        let mut waiting = lock(&self.screen.waiting);
        // A late answer belongs to nobody.
        if let Some((_, answer)) = waiting.take_if(|(id, _)| *id == rid) {
            let _ = answer.send(thumb);
        }
    }

    /// New tiles of the running view.
    pub(crate) fn view_tiles(&self, frame: &TileFrame) {
        if let Some(view) = lock(&self.screen.view).as_mut() {
            view.store.apply_remote(frame);
            self.screen.view_wake.notify_one();
        }
    }

    /// The helper has changed or gone: it knows nothing about earlier requests.
    pub(crate) fn screen_lost(&self) {
        lock(&self.screen.waiting).take();
        lock(&self.screen.view).take();
        self.screen.view_wake.notify_one();
    }
}

/// Runs `screen.thumb` until the client leaves, the lesson ends or the client asks again.
pub async fn thumb_stream(
    app: &Arc<App>,
    ctx: &ConnCtx,
    id: Uuid,
    args: Value,
    send: &mut SendStream,
) -> Result<(), CmdError> {
    const OP: &str = "screen.thumb";
    check_caller(app, ctx, OP)?;
    let mut args: ThumbArgs = parse(args)?;
    check(args.check())?;
    if ctx.via == Via::Net {
        args.limit_for_net();
    }
    let mut watching = {
        let mut inner = app.inner();
        owned_lesson(app, &mut inner, ctx, OP)?;
        Watching::new(app, &mut inner)
    };
    // The newest stream of the connection wins (4.2.3).
    ctx.thumbs.send_replace(id);
    let mut newest = ctx.thumbs.subscribe();
    let stopped = send.stopped();
    let run = async {
        reply_ok(send, id, &json!({})).await?;
        let mut pace = Pace::new(Duration::from_millis(args.interval_ms.into()));
        let mut last = None;
        loop {
            let start = Instant::now();
            let thumb = app.thumb(args.max_w, args.quality).await;
            let took = start.elapsed();
            match thumb {
                Thumb::Picture { w, h, jpeg } => {
                    tracing::debug!(?took, bytes = jpeg.len(), "small picture");
                    pace.took(took);
                    let hash = Some(xxh3_64(&jpeg));
                    if hash == last {
                        write_json(send, &ThumbEvent::Same).await?;
                    } else {
                        last = hash;
                        let ts_ms = now_ms();
                        let frame = ThumbEvent::Frame(ThumbFrame { w, h, ts_ms });
                        write_json(send, &frame).await?;
                        write_bin(send, &jpeg).await?;
                    }
                }
                Thumb::Locked => write_json(send, &ThumbEvent::Same).await?,
                Thumb::NoUser => {
                    last = None;
                    write_json(send, &ThumbEvent::Nouser).await?;
                }
                // Without a message the teacher sees that the picture is old (4.2.8).
                Thumb::Failed => {}
            }
            sleep_until(start + pace.now).await;
        }
    };
    tokio::select! {
        result = run => {
            let result: Result<(), FrameError> = result;
            if let Err(e) = result {
                tracing::debug!("small pictures: {e}");
            }
        }
        _ = stopped => {}
        _ = watching.over.changed() => {}
        _ = newest.wait_for(|newest| *newest != id) => {}
    }
    Ok(())
}

/// Frees the place of the view and stops the helper.
struct ViewSlot<'a> {
    app: &'a App,
    id: Uuid,
}

impl ViewSlot<'_> {
    fn running(&self) -> bool {
        let view = lock(&self.app.screen.view);
        view.as_ref().is_some_and(|v| v.id == self.id)
    }
}

impl Drop for ViewSlot<'_> {
    fn drop(&mut self) {
        let mut view = lock(&self.app.screen.view);
        if view.take_if(|v| v.id == self.id).is_some() {
            self.app.helper.send(HelperMsg::CapViewStop);
        }
    }
}

/// Runs `screen.view`.
pub async fn view_stream(
    app: &Arc<App>,
    ctx: &ConnCtx,
    id: Uuid,
    args: Value,
    send: &mut SendStream,
    recv: &mut RecvStream,
) -> Result<(), CmdError> {
    const OP: &str = "screen.view";
    check_caller(app, ctx, OP)?;
    let mut args: ViewArgs = parse(args)?;
    check(args.check())?;
    if ctx.via == Via::Net {
        args.limit_for_net();
    }
    let (mut watching, slot) = {
        let mut inner = app.inner();
        owned_lesson(app, &mut inner, ctx, OP)?;
        let mut view = lock(&app.screen.view);
        if view.is_some() {
            return Err(CmdError::new(ErrCode::Busy, "the screen is being watched"));
        }
        if !app.helper.send(HelperMsg::CapViewStart(args)) {
            return Err(CmdError::new(ErrCode::NotFound, "no user"));
        }
        let store = TileStore::default();
        *view = Some(View { id, store });
        drop(view);
        (Watching::new(app, &mut inner), ViewSlot { app, id })
    };
    if reply_ok(send, id, &json!({})).await.is_err() {
        return Ok(());
    }
    let sender = Mutex::new(TileSender::default());
    let write = async {
        loop {
            app.screen.view_wake.notified().await;
            if !slot.running() {
                return "the helper has gone";
            }
            let next = lock(&app.screen.view)
                .as_ref()
                .and_then(|v| lock(&sender).next_frame(&v.store));
            let Some(frame) = next else { continue };
            let limit = Duration::from_millis(VIEW_WRITE_MS);
            match timeout(limit, write_tile_frame(send, &frame)).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => return "the client has gone",
                Err(_) => return "the network is too slow",
            }
        }
    };
    let read = async {
        while let Ok(ViewCmd::Refresh) = read_json(recv).await {
            lock(&sender).refresh();
            app.helper.send(HelperMsg::CapViewRefresh);
        }
        "closed by the client"
    };
    let reason = tokio::select! {
        reason = write => reason,
        reason = read => reason,
        _ = watching.over.changed() => "the lesson is over",
    };
    tracing::info!(reason, "view of the screen has ended");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_computers_get_fewer_pictures() {
        let ms = Duration::from_millis;
        let mut pace = Pace::new(ms(1000));
        let mut ten = |time| {
            for _ in 0..MEASURED {
                pace.took(ms(time));
            }
            pace.now
        };
        assert_eq!(ten(100), ms(1000));
        assert_eq!(ten(300), ms(2000));
        assert_eq!(ten(300), ms(4000));
        assert_eq!(ten(300), ms(5000));
        assert_eq!(ten(150), ms(5000));
        assert_eq!(ten(20), ms(1000));
    }
}
