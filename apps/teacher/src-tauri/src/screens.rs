//! Small live pictures of the students' screens (4.2) and the speed of all pictures (4.6.2).
//! Pictures stay in memory only (4.2.10).

use crate::app::App;
use crate::db::{M_DEMO_MBPS, M_NET_MBPS};
use crate::engine::active_rows;
use crate::error::{AppError, Result};
use crate::pace::{self, NET_MBPS};
use crate::way::Path;
use base64::prelude::{Engine, BASE64_STANDARD};
use linor_core::consts::{
    CHANNEL_BASE64, THUMB_DEFAULT_INTERVAL_MS, THUMB_MANY, THUMB_SLOW_INTERVAL_MS,
};
use linor_core::crypto::Pk;
use linor_core::proto::{ThumbArgs, ThumbEvent};
use linor_net::frame::{read_bin_up_to, read_json};
use linor_net::img::jpeg_size;
use linor_net::rpc::RpcClient;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::ipc::{Channel, InvokeResponseBody};
use tokio::time::MissedTickBehavior;

const MAX_W: u32 = 320;
/// A thumbnail is far smaller; the rest comes from no agent of ours.
const THUMB_MAX_BYTES: usize = 512 * 1024;
const THUMB_MAX_SIDE: u16 = 1280;
const QUALITY: u8 = 60;
/// Smaller pictures over the internet (6.5.1).
const NET_MAX_W: u32 = 240;
const NET_QUALITY: u8 = 45;
/// A card that is out of sight for this time gets no pictures over the internet (6.5.2).
const HIDDEN: Duration = Duration::from_secs(5);
/// Without news for this time the card fades (4.2.8).
const OLD: Duration = Duration::from_secs(10);
/// Pause after a stream that could not be opened or was lost.
pub const RETRY: Duration = Duration::from_secs(2);

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct State {
    pictures: HashMap<Pk, Vec<u8>>,
    /// Last news of every screen, or the time of the first question.
    news: HashMap<Pk, Instant>,
    page: Option<Channel>,
    /// Cards on the page; the time is there since a card went out of sight. `None` until the
    /// page has told it.
    cards: Option<HashMap<Pk, Option<Instant>>>,
}

impl State {
    /// A message without a picture removes the old one from the page.
    fn send(&self, pk: &Pk, jpeg: &[u8]) {
        if let Some(page) = &self.page {
            // Fails only when the page has gone; a new page opens its own channel.
            let _ = page.send(message(pk, jpeg));
        }
    }
}

/// 32 bytes of the key and the JPEG, or both as text (4.2.6).
fn message(pk: &Pk, jpeg: &[u8]) -> InvokeResponseBody {
    if CHANNEL_BASE64 {
        let jpeg = BASE64_STANDARD.encode(jpeg);
        let text = json!({"agent_pk": pk, "jpeg_b64": jpeg}).to_string();
        return InvokeResponseBody::Json(text);
    }
    InvokeResponseBody::Raw([&pk.to_bytes(), jpeg].concat())
}

#[derive(Default)]
pub struct Screens(Mutex<State>);

impl Screens {
    /// The page is ready for pictures. The newest caller gets them.
    pub fn open(&self, page: Channel) {
        let mut state = lock(&self.0);
        state.page = Some(page);
        for (pk, picture) in &state.pictures {
            state.send(pk, picture);
        }
    }

    fn put(&self, pk: &Pk, jpeg: Vec<u8>) {
        let mut state = lock(&self.0);
        state.send(pk, &jpeg);
        state.pictures.insert(pk.clone(), jpeg);
        state.news.insert(pk.clone(), Instant::now());
    }

    fn same(&self, pk: &Pk) {
        lock(&self.0).news.insert(pk.clone(), Instant::now());
    }

    fn asked(&self, pk: &Pk) {
        let mut state = lock(&self.0);
        state.news.entry(pk.clone()).or_insert_with(Instant::now);
    }

    pub fn forget(&self, pk: &Pk) {
        let mut state = lock(&self.0);
        state.news.remove(pk);
        if state.pictures.remove(pk).is_some() {
            state.send(pk, &[]);
        }
    }

    /// The lesson is over or the teacher has switched the pictures off.
    pub fn clear(&self) {
        let mut state = lock(&self.0);
        state.news.clear();
        for pk in std::mem::take(&mut state.pictures).keys() {
            state.send(pk, &[]);
        }
    }

    /// The card is out of sight: silence says nothing, and the last picture stays.
    fn rest(&self, pk: &Pk) {
        lock(&self.0).news.remove(pk);
    }

    /// Computers whose cards are on the screen now.
    pub fn set_visible(&self, visible: &[Pk]) {
        let mut state = lock(&self.0);
        let mut cards = state.cards.take().unwrap_or_default();
        for since in cards.values_mut() {
            since.get_or_insert_with(Instant::now);
        }
        cards.extend(visible.iter().map(|pk| (pk.clone(), None)));
        state.cards = Some(cards);
    }

    /// Forgets the cards that are out of sight for long. True when there were such.
    fn hide_old(&self, limit: Duration) -> bool {
        let mut state = lock(&self.0);
        let Some(cards) = &mut state.cards else {
            return false;
        };
        let before = cards.len();
        cards.retain(|_, since| since.is_none_or(|at| at.elapsed() < limit));
        cards.len() != before
    }

    fn in_sight(&self, pk: &Pk) -> bool {
        let state = lock(&self.0);
        state.cards.as_ref().is_none_or(|c| c.contains_key(pk))
    }

    /// Pictures are wanted and there was no news for too long.
    pub fn is_old(&self, pk: &Pk) -> bool {
        let state = lock(&self.0);
        state.news.get(pk).is_some_and(|at| at.elapsed() > OLD)
    }
}

fn wanted(app: &App, pk: &Pk) -> bool {
    in_lesson(app, pk) && (app.screens.in_sight(pk) || !app.engine.over_internet(pk))
}

fn in_lesson(app: &App, pk: &Pk) -> bool {
    let state = app.engine.state();
    let lesson = state.lesson.as_ref().filter(|l| l.desired.thumbs);
    lesson.is_some_and(|l| state.owns(pk, l.lesson_id))
}

fn interval_ms(computers: usize) -> u64 {
    if computers > THUMB_MANY {
        THUMB_SLOW_INTERVAL_MS
    } else {
        THUMB_DEFAULT_INTERVAL_MS
    }
}

fn net_args(interval_ms: u64) -> ThumbArgs {
    ThumbArgs {
        interval_ms: interval_ms.try_into().unwrap_or(u32::MAX),
        max_w: NET_MAX_W,
        quality: NET_QUALITY,
    }
}

fn thumb_args(app: &App, pk: &Pk) -> ThumbArgs {
    if app.engine.over_internet(pk) {
        return net_args(lock(&app.net_pace).interval_ms());
    }
    let room = app.engine.state().selected;
    let rows = room.and_then(|room| active_rows(app, room).ok());
    let interval_ms = interval_ms(rows.map_or(0, |r| r.len()));
    ThumbArgs {
        interval_ms: interval_ms.try_into().unwrap_or(u32::MAX),
        max_w: MAX_W,
        quality: QUALITY,
    }
}

async fn pictures(app: &App, pk: &Pk, rpc: &RpcClient, args: ThumbArgs) -> anyhow::Result<()> {
    app.screens.asked(pk);
    let (_, _send, mut recv) = rpc.open_stream::<Value>("screen.thumb", &args).await?;
    loop {
        match read_json(&mut recv).await? {
            ThumbEvent::Frame(_) => {
                let jpeg = read_bin_up_to(&mut recv, THUMB_MAX_BYTES).await?;
                let fits = |(w, h): (u16, u16)| w.max(h) <= THUMB_MAX_SIDE;
                anyhow::ensure!(jpeg_size(&jpeg).is_some_and(fits), "a strange picture");
                app.traffic.add(Stream::Thumb, pk, jpeg.len());
                app.screens.put(pk, jpeg);
            }
            ThumbEvent::Same => app.screens.same(pk),
            ThumbEvent::Nouser => {
                app.screens.forget(pk);
                app.screens.asked(pk);
            }
        }
    }
}

/// Runs beside one connection and keeps its stream open while the lesson wants pictures.
pub async fn run(app: Arc<App>, pk: Pk, rpc: RpcClient) {
    loop {
        app.engine.until(|| wanted(&app, &pk)).await;
        let args = thumb_args(&app, &pk);
        let interval = u64::from(args.interval_ms);
        // Another interval over the internet needs a new stream.
        let other =
            || app.engine.over_internet(&pk) && lock(&app.net_pace).interval_ms() != interval;
        tokio::select! {
            result = pictures(&app, &pk, &rpc, args) => {
                if let Err(e) = result {
                    tracing::debug!(agent = %pk, "small pictures: {e}");
                }
                tokio::time::sleep(RETRY).await;
            }
            // Dropping the stream ends it on the other side.
            () = app.engine.until(|| !wanted(&app, &pk)) => {
                if in_lesson(&app, &pk) {
                    app.screens.rest(&pk);
                } else {
                    app.screens.forget(&pk);
                }
            }
            () = app.engine.until(other) => {}
        }
    }
}

pub fn thumbs_set(app: &App, on: bool) -> Result<()> {
    {
        let mut state = app.engine.state();
        let lesson = state.lesson.as_mut();
        let lesson = lesson.ok_or_else(|| AppError::new("no_lesson"))?;
        lesson.desired.thumbs = on;
    }
    app.engine.changed.send_replace(());
    if !on {
        app.screens.clear();
    }
    Ok(())
}

// ---- speed (4.6.2) ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stream {
    Thumb,
    View,
    Demo,
    Audio,
}

#[derive(Debug, PartialEq, Eq)]
struct Speeds {
    demo: u64,
    /// Received over the internet.
    from_net: u64,
}

/// Bytes of every picture stream since the last second.
#[derive(Default)]
pub struct Traffic {
    bytes: Mutex<HashMap<(Stream, Pk), usize>>,
    /// Bits of the last second, all streams together.
    total: Mutex<u64>,
}

impl Traffic {
    pub fn add(&self, stream: Stream, pk: &Pk, bytes: usize) {
        *lock(&self.bytes).entry((stream, pk.clone())).or_default() += bytes;
    }

    /// Bits per second. `net`: computers on the internet.
    fn take(&self, passed: Duration, net: &HashSet<Pk>) -> Speeds {
        let bytes = std::mem::take(&mut *lock(&self.bytes));
        let millis = u64::try_from(passed.as_millis()).unwrap_or(u64::MAX).max(1);
        let speed = |bytes: usize| bytes as u64 * 8000 / millis;
        let (mut all, mut demo, mut from_net) = (0, 0, 0);
        for ((stream, pk), bytes) in bytes {
            tracing::trace!(agent = %pk, ?stream, bits = speed(bytes), "speed");
            all += bytes;
            if stream == Stream::Demo {
                demo += bytes;
            } else if net.contains(&pk) {
                from_net += bytes;
            }
        }
        *lock(&self.total) = speed(all);
        Speeds {
            demo: speed(demo),
            from_net: speed(from_net),
        }
    }

    /// Rounded, so that the page does not change without a reason.
    pub fn shown_kbps(&self) -> u64 {
        (*lock(&self.total) + 50_000) / 100_000 * 100
    }
}

/// Counts the speed once a second.
pub async fn speed_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_secs(1));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut last = Instant::now();
    loop {
        every.tick().await;
        let net: HashSet<Pk> = {
            let state = app.engine.state();
            let links = state.links.iter().filter(|(_, l)| l.path() == Path::Net);
            links.map(|(pk, _)| pk.clone()).collect()
        };
        let speeds = app.traffic.take(last.elapsed(), &net);
        last = Instant::now();
        if app.demo.is_on() {
            match demo_budget(&app) {
                Ok(budget) => app.demo.set_budget(budget),
                Err(e) => tracing::error!("speed of the demonstration: {e}"),
            }
        }
        app.demo.second(speeds.demo);
        let slower = lock(&app.net_pace).second(speeds.from_net, net_limit(&app));
        if app.screens.hide_old(HIDDEN) || slower {
            app.engine.changed.send_replace(());
        }
    }
}

/// Bits per second that the pictures may take over the internet (6.5.3).
fn net_limit(app: &App) -> u64 {
    let setting = app.db.meta(M_NET_MBPS).ok().flatten();
    let mbps = setting.and_then(|v| v.parse().ok()).unwrap_or(NET_MBPS);
    u64::from(mbps) * 1_000_000
}

/// Address of the first computer of the room that answers now; the demonstration goes there.
pub fn demo_budget(app: &App) -> Result<u64> {
    let room = app.engine.state().selected;
    let rows = room.map_or_else(|| Ok(Vec::new()), |room| active_rows(app, room))?;
    // The way out of the school or of the home is the narrow place.
    let internet = rows.iter().any(|r| app.engine.over_internet(&r.agent_pk));
    let limit = if internet { net_limit(app) } else { u64::MAX };
    let mut online = rows
        .iter()
        .filter_map(|r| app.engine.address(&r.agent_pk).ok());
    let student = online.find_map(|addr| match addr.ip() {
        std::net::IpAddr::V4(ip) => Some(ip),
        std::net::IpAddr::V6(_) => None,
    });
    let setting = app.db.meta(M_DEMO_MBPS)?.and_then(|v| v.parse().ok());
    Ok(pace::budget(&pace::interfaces(), student, setting).min(limit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use linor_core::crypto::KeyPair;

    #[test]
    fn many_computers_send_fewer_pictures() {
        assert_eq!((interval_ms(20), interval_ms(21)), (1000, 2000));
    }

    #[test]
    fn pictures_over_the_internet() {
        let args = net_args(3000);
        assert_eq!(
            (args.interval_ms, args.max_w, args.quality),
            (3000, 240, 45)
        );
    }

    #[test]
    fn cards_out_of_sight() {
        let pk = |n| KeyPair::from_seed(&[n; 32]).public();
        let screens = Screens::default();
        assert!(screens.in_sight(&pk(1)) && !screens.hide_old(Duration::ZERO));
        screens.set_visible(&[pk(1), pk(2)]);
        screens.set_visible(&[pk(2)]);
        // It may come back at once.
        assert!(!screens.hide_old(HIDDEN) && screens.in_sight(&pk(1)));
        assert!(screens.hide_old(Duration::ZERO));
        assert!(!screens.in_sight(&pk(1)) && screens.in_sight(&pk(2)));
        screens.set_visible(&[pk(1)]);
        assert!(screens.in_sight(&pk(1)));
    }

    #[test]
    fn speed_of_a_second() {
        let pk = |n| KeyPair::from_seed(&[n; 32]).public();
        let traffic = Traffic::default();
        traffic.add(Stream::Thumb, &pk(1), 10_000);
        traffic.add(Stream::Thumb, &pk(2), 15_000);
        traffic.add(Stream::Demo, &pk(1), 100_000);
        let two = Duration::from_secs(2);
        let net = HashSet::from([pk(1)]);
        let speeds = |demo, from_net| Speeds { demo, from_net };
        assert_eq!(traffic.take(two, &net), speeds(400_000, 40_000));
        assert_eq!(traffic.shown_kbps(), 500);
        assert_eq!(traffic.take(two, &net), speeds(0, 0));
        assert_eq!(traffic.shown_kbps(), 0);
    }

    #[test]
    fn a_new_page_gets_the_last_pictures() {
        let screens = Screens::default();
        let pk = KeyPair::from_seed(&[1; 32]).public();
        screens.put(&pk, b"one".to_vec());
        let got = Arc::new(Mutex::new(Vec::new()));
        let store = got.clone();
        screens.open(Channel::new(move |body| {
            if let InvokeResponseBody::Raw(bytes) = body {
                assert_eq!(
                    bytes[..32],
                    KeyPair::from_seed(&[1; 32]).public().to_bytes()
                );
                lock(&store).push(bytes[32..].to_vec());
            }
            Ok(())
        }));
        screens.put(&pk, b"two".to_vec());
        screens.clear();
        screens.clear();
        assert_eq!(*lock(&got), [b"one".to_vec(), b"two".to_vec(), Vec::new()]);
    }
}
