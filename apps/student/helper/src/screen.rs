//! The thread that takes pictures of the screen (4.1.4, 4.4.1).

use crate::client::Out;
use linor_core::consts::SCREEN_VIEW_MAX_FPS;
use linor_core::proto::{HelperMsg, ViewArgs};
use linor_core::screen::scale_cursor;
use linor_core::time::now_ms;
use linor_net::img::{resize_bgra, thumbnail};
use linor_net::tiles::{TileSender, TileStore};
use linor_win::capture::{cursor_pos, Capturer};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::Sender;
use uuid::Uuid;

/// The picture memory is freed after this time without a picture.
const KEEP: Duration = Duration::from_secs(10);

pub enum Job {
    Thumb { rid: Uuid, max_w: u32, quality: u8 },
    ViewStart(ViewArgs),
    ViewRefresh,
    ViewStop,
}

struct View {
    args: ViewArgs,
    store: TileStore,
    sender: TileSender,
    next: Instant,
}

impl View {
    fn new(args: ViewArgs) -> Self {
        Self {
            args,
            store: TileStore::default(),
            sender: TileSender::default(),
            next: Instant::now(),
        }
    }

    fn period(&self) -> Duration {
        Duration::from_secs(1) / self.args.fps.clamp(1, SCREEN_VIEW_MAX_FPS)
    }
}

/// Pictures of the screen; nothing is taken during a lock.
pub struct Camera {
    locked: Arc<AtomicBool>,
    capturer: Option<Capturer>,
}

impl Camera {
    pub fn new(locked: Arc<AtomicBool>) -> Self {
        Self {
            locked,
            capturer: None,
        }
    }

    fn frame(&mut self) -> Result<linor_core::screen::Frame, String> {
        if self.locked.load(Ordering::SeqCst) {
            return Err("locked".into());
        }
        let taken = match self.capturer.take() {
            Some(old) => Ok(old),
            None => Capturer::new(),
        };
        let mut capturer = taken.map_err(|e| e.to_string())?;
        // After an error the next picture begins with new resources.
        let frame = capturer.capture().map_err(|e| e.to_string())?;
        self.capturer = Some(capturer);
        Ok(frame)
    }

    pub fn thumb(&mut self, max_w: u32, quality: u8) -> Result<(u32, u32, Vec<u8>), String> {
        thumbnail(self.frame()?, max_w, quality).map_err(|e| e.to_string())
    }

    fn update(&mut self, view: &mut View) -> Result<(), String> {
        let frame = self.frame()?;
        let from = (frame.w, frame.h);
        let small = resize_bgra(frame, view.args.max_w).map_err(|e| e.to_string())?;
        let cursor = scale_cursor(cursor_pos(), from, (small.w, small.h));
        let quality = view.args.quality;
        let done = view.store.update(&small, cursor, now_ms(), quality);
        done.map_err(|e| e.to_string())
    }
}

/// Ends when the pipe is closed.
pub fn run(locked: Arc<AtomicBool>, jobs: &Receiver<Job>, out: &Sender<Out>) {
    let mut camera = Camera::new(locked);
    let mut view: Option<View> = None;
    loop {
        let wait = view.as_ref().map_or(KEEP, |v| {
            v.next.saturating_duration_since(Instant::now()).min(KEEP)
        });
        let sent = match jobs.recv_timeout(wait) {
            Ok(Job::Thumb {
                rid,
                max_w,
                quality,
            }) => {
                let answer = match camera.thumb(max_w, quality) {
                    Ok((w, h, jpeg)) => Out::Thumb(re(rid, None, w, h), jpeg),
                    Err(msg) => Out::Json(re(rid, Some(msg), 0, 0)),
                };
                out.blocking_send(answer)
            }
            Ok(Job::ViewStart(args)) => {
                view = Some(View::new(args));
                continue;
            }
            Ok(Job::ViewRefresh) => {
                if let Some(view) = &mut view {
                    view.sender.refresh();
                }
                continue;
            }
            Ok(Job::ViewStop) => {
                view = None;
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {
                let Some(view) = &mut view else {
                    camera.capturer = None;
                    continue;
                };
                view.next = Instant::now() + view.period();
                // A locked or secure screen gives no picture; the last one stays.
                if camera.update(view).is_err() {
                    continue;
                }
                match view.sender.next_frame(&view.store) {
                    Some(frame) => out.blocking_send(Out::Tiles(frame)),
                    None => continue,
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if sent.is_err() {
            return;
        }
    }
}

fn re(rid: Uuid, msg: Option<String>, w: u32, h: u32) -> HelperMsg {
    HelperMsg::Re {
        rid,
        ok: msg.is_none(),
        msg: msg.unwrap_or_default(),
        w,
        h,
    }
}
