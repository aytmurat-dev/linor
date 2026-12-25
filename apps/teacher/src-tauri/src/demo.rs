//! The teacher's screen on the students' computers (4.5).

use crate::app::App;
use crate::error::{AppError, Result};
use crate::lesson::{lock_gate, lock_set, ActionResult, AllWord, Targets};
use crate::pace::Pace;
use crate::screens::{demo_budget, lock, Stream, RETRY};
use crate::share::{self, on_internet, Share};
use linor_core::crypto::Pk;
use linor_core::proto::{DemoArgs, DemoMode, DemoStartArgs, Request};
use linor_core::screen::{scale_cursor, Frame};
use linor_core::time::now_ms;
use linor_net::frame::{read_json, write_json};
use linor_net::img::resize_bgra;
use linor_net::rpc::RpcClient;
use linor_net::tiles::{write_tile_frame, TileError, TileFrame, TileSender, TileStore};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::future::{poll_fn, Future};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::{Duration, Instant};
use tokio::io::AsyncWrite;
use tokio::sync::{oneshot, watch};
use uuid::Uuid;

/// A complete picture is due every ten seconds also when nothing changes.
const LOOK_EVERY: Duration = Duration::from_secs(1);
const FIRST_WAIT: Duration = Duration::from_secs(10);

/// Source of the pictures; stays on its thread. Tests have their own.
pub trait Screen {
    fn capture(&mut self) -> anyhow::Result<Frame>;
    /// `None`: not known.
    fn cursor(&self) -> Option<(i32, i32)>;
}

pub type OpenScreen = Box<dyn Fn() -> anyhow::Result<Box<dyn Screen>> + Send + Sync>;

#[cfg(windows)]
impl Screen for linor_win::capture::Capturer {
    fn capture(&mut self) -> anyhow::Result<Frame> {
        Ok(linor_win::capture::Capturer::capture(self)?)
    }

    fn cursor(&self) -> Option<(i32, i32)> {
        linor_win::capture::cursor_pos()
    }
}

/// The primary monitor. Tauri has made this process aware of the scaling already.
#[cfg(windows)]
fn primary_monitor() -> anyhow::Result<Box<dyn Screen>> {
    Ok(Box::new(linor_win::capture::Capturer::new()?))
}

#[cfg(not(windows))]
fn primary_monitor() -> anyhow::Result<Box<dyn Screen>> {
    anyhow::bail!("only on Windows")
}

/// The demonstration that the lesson wants (4.5.9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedDemo {
    pub demo_id: Uuid,
    pub mode: DemoMode,
    /// `None`: every computer of the lesson.
    pub targets: Option<Vec<Pk>>,
}

impl WantedDemo {
    pub fn is_for(&self, pk: &Pk) -> bool {
        self.targets.as_ref().is_none_or(|list| list.contains(pk))
    }
}

/// What the room page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DemoInfo {
    pub mode: DemoMode,
    /// Computers that get the pictures now, and all wanted ones.
    pub shown: usize,
    pub targets: usize,
    pub level: usize,
    pub kbps: u64,
}

/// The running capture. Pictures are encoded once for all computers.
pub struct Cast {
    /// Held while a picture is encoded, so the tasks must not block on it.
    store: tokio::sync::Mutex<TileStore>,
    changed: watch::Sender<()>,
    pace: Mutex<Pace>,
    /// Pictures wait until then (level 4).
    hold: Mutex<Instant>,
    bits: Mutex<u64>,
    over: AtomicBool,
}

impl Cast {
    fn new(budget: u64) -> Self {
        Self {
            store: tokio::sync::Mutex::default(),
            changed: watch::Sender::new(()),
            pace: Mutex::new(Pace::new(budget)),
            hold: Mutex::new(Instant::now()),
            bits: Mutex::default(),
            over: AtomicBool::new(false),
        }
    }

    fn second(&self, bits: u64) {
        *lock(&self.bits) = bits;
        // Nothing is sent during a pause, which says nothing about the pictures.
        if *lock(&self.hold) > Instant::now() {
            return;
        }
        let mut pace = lock(&self.pace);
        let before = pace.number();
        if let Some(pause) = pace.second(bits) {
            *lock(&self.hold) = Instant::now() + pause;
        }
        if pace.number() != before {
            tracing::info!(level = pace.number(), bits, "level of the demonstration");
        }
    }

    /// Writes the pictures for one computer. A slow one skips pictures and holds up nobody.
    async fn feed<W>(
        &self,
        to: &mut W,
        seal: impl Fn(&mut TileFrame, u64),
        sent: impl Fn(usize),
    ) -> std::result::Result<(), TileError>
    where
        W: AsyncWrite + Unpin,
    {
        let mut changed = self.changed.subscribe();
        let mut sender = TileSender::default();
        loop {
            changed.borrow_and_update();
            let hold = *lock(&self.hold);
            tokio::time::sleep_until(hold.into()).await;
            let next = sender.next_frame(&*self.store.lock().await);
            if let Some(mut frame) = next {
                seal(&mut frame, sender.version());
                write_tile_frame(to, &frame).await?;
                sent(frame.bytes());
            } else {
                let _ = tokio::time::timeout(LOOK_EVERY, changed.changed()).await;
            }
        }
    }
}

/// Body of the capture thread. `first` gets the size of the first picture.
fn capture(open: &OpenScreen, cast: &Cast, first: oneshot::Sender<anyhow::Result<()>>) {
    let mut first = Some(first);
    let mut screen = match open() {
        Ok(screen) => screen,
        Err(e) => {
            let _ = first.take().map(|f| f.send(Err(e)));
            return;
        }
    };
    while !cast.over.load(Ordering::Relaxed) {
        let start = Instant::now();
        let level = lock(&cast.pace).level();
        let mut picture = || -> anyhow::Result<()> {
            let frame = screen.capture()?;
            let from = (frame.w, frame.h);
            let small = resize_bgra(frame, level.max_w)?;
            let cursor = scale_cursor(screen.cursor(), from, (small.w, small.h));
            let mut store = cast.store.blocking_lock();
            store.update(&small, cursor, now_ms(), level.quality)?;
            drop(store);
            cast.changed.send_replace(());
            Ok(())
        };
        let result = picture();
        if let Some(first) = first.take() {
            let failed = result.is_err();
            let _ = first.send(result);
            if failed {
                return;
            }
        } else if let Err(e) = result {
            // The secure desktop is shown: the last picture stays.
            tracing::debug!("capture: {e:#}");
        }
        let period = Duration::from_secs(1) / level.fps;
        std::thread::sleep(period.saturating_sub(start.elapsed()));
    }
}

pub struct Demo {
    /// Start and stop never overlap.
    gate: tokio::sync::Mutex<()>,
    cast: Mutex<Option<(Uuid, Arc<Cast>)>>,
    pub share: Mutex<Share>,
    /// Computers that may still pass this demonstration on, although nobody wants it.
    pub stale: Mutex<HashMap<Pk, Uuid>>,
    /// Tests change it.
    pub screen: Mutex<Arc<OpenScreen>>,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            gate: tokio::sync::Mutex::default(),
            cast: Mutex::default(),
            share: Mutex::default(),
            stale: Mutex::default(),
            screen: Mutex::new(Arc::new(Box::new(primary_monitor))),
        }
    }
}

impl Demo {
    fn cast(&self, id: Uuid) -> Option<Arc<Cast>> {
        let cast = lock(&self.cast);
        cast.as_ref().filter(|(i, _)| *i == id).map(|c| c.1.clone())
    }

    /// Stops the capture.
    pub fn end(&self) {
        if let Some((_, cast)) = lock(&self.cast).take() {
            cast.over.store(true, Ordering::Relaxed);
        }
    }

    pub fn is_on(&self) -> bool {
        lock(&self.cast).is_some()
    }

    pub fn set_budget(&self, budget: u64) {
        if let Some((_, cast)) = &*lock(&self.cast) {
            lock(&cast.pace).set_budget(budget);
        }
    }

    pub fn second(&self, bits: u64) {
        if let Some((_, cast)) = &*lock(&self.cast) {
            cast.second(bits);
        }
    }

    /// Level and speed.
    pub fn speed(&self) -> (usize, u64) {
        let cast = lock(&self.cast);
        cast.as_ref().map_or((0, 0), |(_, cast)| {
            let kbps = (*lock(&cast.bits) + 50_000) / 100_000 * 100;
            (lock(&cast.pace).number(), kbps)
        })
    }
}

/// Starts the capture and waits for the first picture.
async fn begin(app: &App) -> Result<Arc<Cast>> {
    let no_screen = |e: &dyn std::fmt::Display| {
        tracing::error!("capture: {e}");
        AppError::new("demo_screen")
    };
    let cast = Arc::new(Cast::new(demo_budget(app)?));
    let (first, wait) = oneshot::channel();
    let (open, for_thread) = (lock(&app.demo.screen).clone(), cast.clone());
    std::thread::Builder::new()
        .name("demo-capture".into())
        .spawn(move || capture(&open, &for_thread, first))
        .map_err(AppError::internal)?;
    match tokio::time::timeout(FIRST_WAIT, wait).await {
        Ok(Ok(Ok(()))) => Ok(cast),
        Ok(Ok(Err(e))) => Err(no_screen(&format!("{e:#}"))),
        Ok(Err(e)) => Err(no_screen(&e)),
        Err(e) => {
            cast.over.store(true, Ordering::Relaxed);
            Err(no_screen(&e))
        }
    }
}

/// Opens every screen of the lesson and shows the teacher's one. The results are those of
/// the opening; the snapshot tells how many computers show the pictures.
pub async fn start(app: &App, targets: &Targets, mode: DemoMode) -> Result<Vec<ActionResult>> {
    let _gate = app.demo.gate.lock().await;
    let lesson_id = {
        let state = app.engine.state();
        let lesson = state.lesson.as_ref();
        let lesson = lesson.ok_or_else(|| AppError::new("no_lesson"))?;
        if lesson.desired.demo.is_some() {
            return Err(AppError::new("demo_active"));
        }
        lesson.lesson_id
    };
    let cast = begin(app).await?;
    let all = Targets::All(AllWord::All);
    let mut opening = pin!(lock_set(app, &all, false, String::new()));
    // After one poll the opening is the next command for every computer, so the pictures come
    // after it. One computer that does not answer keeps the others waiting no longer.
    let first = poll_fn(|cx| Poll::Ready(opening.as_mut().poll(cx))).await;
    let demo_id = Uuid::new_v4();
    let started = (|| {
        let mut state = app.engine.state();
        let lesson = state.lesson.as_mut().filter(|l| l.lesson_id == lesson_id);
        let lesson = lesson.ok_or_else(|| AppError::new("no_lesson"))?;
        lesson.desired.demo = Some(WantedDemo {
            demo_id,
            mode,
            targets: match targets {
                Targets::All(_) => None,
                Targets::Some(list) => Some(list.clone()),
            },
        });
        // Under the same lock: the end of the lesson finds all of this.
        *lock(&app.demo.share) = Share::new(demo_id, on_internet(&state, demo_id).len());
        *lock(&app.demo.cast) = Some((demo_id, cast.clone()));
        Ok(())
    })();
    if started.is_err() {
        cast.over.store(true, Ordering::Relaxed);
    }
    app.engine.changed.send_replace(());
    let opened = match first {
        Poll::Ready(results) => results,
        Poll::Pending => opening.await,
    };
    started.and(opened)
}

pub async fn stop(app: &App) {
    let _gate = app.demo.gate.lock().await;
    if let Some(lesson) = &mut app.engine.state().lesson {
        lesson.desired.demo = None;
    }
    app.demo.end();
    app.engine.changed.send_replace(());
}

// ---- one computer ----

fn wanted(app: &App, pk: &Pk) -> Option<WantedDemo> {
    let state = app.engine.state();
    let lesson = state.lesson.as_ref()?;
    let demo = lesson.desired.demo.as_ref().filter(|d| d.is_for(pk))?;
    let path = state.links.get(pk)?.path();
    let allowed = lock(&app.demo.share).allows(pk, path);
    (allowed && state.owns(pk, lesson.lesson_id)).then(|| demo.clone())
}

fn mark(app: &App, pk: &Pk, shown: bool) {
    if let Some(link) = app.engine.state().links.get_mut(pk) {
        link.demo = shown;
    }
}

async fn show(app: &App, pk: &Pk, rpc: &RpcClient, cast: &Cast, id: Uuid) -> anyhow::Result<()> {
    let (mut send, mut recv) = rpc.connection().open_bi().await?;
    let request = Request {
        id: Uuid::new_v4(),
        op: "demo.frames".into(),
        args: serde_json::to_value(DemoArgs { demo_id: id })?,
    };
    write_json(&mut send, &request).await?;
    mark(app, pk, true);
    let through = lock(&app.demo.share).seals(pk);
    let seal = |frame: &mut TileFrame, version| {
        if through {
            frame.seal(&app.teacher, id, version);
        }
    };
    tokio::select! {
        result = cast.feed(&mut send, seal, |bytes| app.traffic.add(Stream::Demo, pk, bytes)) => {
            Ok(result?)
        }
        // The computer answers only when it wants no more.
        answer = read_json::<_, Value>(&mut recv) => {
            anyhow::bail!("answer: {}", answer?)
        }
    }
}

/// Runs beside one connection; a computer that comes late gets the running demonstration.
pub async fn run(app: Arc<App>, pk: Pk, rpc: RpcClient) {
    share::quiet(&app, &pk, &rpc).await;
    loop {
        app.engine.until(|| wanted(&app, &pk).is_some()).await;
        let Some(demo) = wanted(&app, &pk) else {
            continue;
        };
        let id = demo.demo_id;
        let Some(cast) = app.demo.cast(id) else {
            tokio::time::sleep(LOOK_EVERY).await;
            continue;
        };
        let (w, h) = cast.store.lock().await.size();
        let args = DemoStartArgs {
            demo_id: id,
            mode: demo.mode,
            w,
            h,
        };
        lock(&app.demo.share).started(&pk);
        // After the lock state: a locked computer refuses. Never cut off, so that `demo.stop`
        // cannot overtake it.
        let started = match lock_gate(&app, &pk) {
            Ok(gate) => {
                let _sending = gate.lock().await;
                rpc.call::<Value>("demo.start", &args).await
            }
            Err(_) => return lock(&app.demo.share).ended(&pk),
        };
        let result = match started {
            Ok(_) => tokio::select! {
                result = show(&app, &pk, &rpc, &cast, id) => result,
                () = app.engine.until(|| wanted(&app, &pk).is_none_or(|d| d.demo_id != id)) => Ok(()),
            },
            Err(e) => Err(e.into()),
        };
        mark(&app, &pk, false);
        // The computer that did not answer may have started it all the same.
        let stopped = rpc
            .call::<Value>("demo.stop", &DemoArgs { demo_id: id })
            .await;
        lock(&app.demo.share).ended(&pk);
        // A choice of a distributor may wait for this.
        app.engine.changed.send_replace(());
        if let Err(e) = result {
            tracing::info!(agent = %pk, "demonstration: {e:#}");
            tokio::time::sleep(RETRY).await;
        } else if let Err(e) = stopped {
            // The end of the lesson has stopped it already.
            tracing::debug!(agent = %pk, "demo.stop: {e}");
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use linor_net::tiles::{read_tile_frame, TileFrame};
    use std::sync::atomic::AtomicU8;

    /// A screen of one colour.
    struct Fake(Arc<AtomicU8>);

    impl Screen for Fake {
        fn capture(&mut self) -> anyhow::Result<Frame> {
            let colour = self.0.load(Ordering::Relaxed);
            anyhow::ensure!(colour != 0, "no screen");
            let (w, h) = (300, 200);
            let bgra = vec![colour; (w * h * 4) as usize];
            Ok(Frame { w, h, bgra })
        }

        fn cursor(&self) -> Option<(i32, i32)> {
            None
        }
    }

    pub fn fake(colour: Arc<AtomicU8>) -> Arc<OpenScreen> {
        Arc::new(Box::new(move || Ok(Box::new(Fake(colour.clone())))))
    }

    /// Everything that a store shows.
    pub fn shown(store: &TileStore) -> Option<TileFrame> {
        TileSender::default().next_frame(store)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_slow_receiver_holds_up_nobody() {
        let cast = Arc::new(Cast::new(u64::MAX));
        let colour = Arc::new(AtomicU8::new(1));
        let (first, wait) = oneshot::channel();
        let (open, for_thread) = (fake(colour.clone()), cast.clone());
        let thread = std::thread::spawn(move || capture(&open, &for_thread, first));
        wait.await.unwrap().unwrap();

        let mut stores = Vec::new();
        for (buffer, pause) in [(1 << 20, 0), (1 << 20, 0), (64, 300)] {
            let (mut to, mut from) = tokio::io::duplex(buffer);
            let feeding = cast.clone();
            tokio::spawn(async move {
                feeding
                    .feed(&mut to, |_, _| {}, |_| {})
                    .await
                    .map_err(|_| ())
            });
            let got = Arc::new((Mutex::new(TileStore::default()), AtomicU8::new(0)));
            stores.push(got.clone());
            tokio::spawn(async move {
                while let Ok(frame) = read_tile_frame(&mut from).await {
                    lock(&got.0).apply_remote(&frame);
                    got.1.fetch_add(1, Ordering::Relaxed);
                    tokio::time::sleep(Duration::from_millis(pause)).await;
                }
            });
        }
        for step in 2..=10 {
            colour.store(step * 20, Ordering::Relaxed);
            tokio::time::sleep(Duration::from_millis(210)).await;
        }
        let mut last = TileStore::default();
        let (w, h) = (300, 200);
        let bgra = vec![200; w * h * 4];
        let frame = Frame {
            w: 300,
            h: 200,
            bgra,
        };
        last.update(&frame, (-1, -1), 0, 70).unwrap();
        let last = shown(&last).unwrap().tiles;
        for got in &stores {
            let mut left = 200;
            while shown(&lock(&got.0)).is_none_or(|f| f.tiles != last) {
                left -= 1;
                assert!(left > 0, "the last picture has not come");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        cast.over.store(true, Ordering::Relaxed);
        thread.join().unwrap();
        // It has skipped pictures instead of queuing them.
        let count = |i: usize| stores[i].1.load(Ordering::Relaxed);
        assert!(count(2) <= count(0), "{} {}", count(2), count(0));
    }
}
