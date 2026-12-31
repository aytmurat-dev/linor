//! Pictures, views and the demonstration with real agent cores and simulated helpers
//! (4.2, 4.4, 4.5).

use crate::demo::tests::{fake, shown};
use crate::lesson::Targets;
use crate::lesson_tests::{Pc, Room, ALL};
use crate::view::MAX_VIEWS;
use crate::{demo, lesson, view};
use linor_agent::pipes::{serve_helper, serve_ui};
use linor_core::crypto::KeyPair;
use linor_core::proto::{DemoMode, HelperMsg, TilesHeader, UiMsg};
use linor_core::screen::Frame;
use linor_net::frame::{read_json, write_bin, write_json};
use linor_net::tiles::{read_tiles, write_tile_frame, TileSender, TileStore};
use serde_json::Value;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::ipc::{Channel, InvokeResponseBody};
use tokio::io::DuplexStream;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(30);

async fn helper(pc: &Pc) -> DuplexStream {
    let (mut ours, theirs) = tokio::io::duplex(1 << 20);
    let app = pc.app.clone();
    let rx = app.helper.attach();
    tokio::spawn(async move {
        if serve_helper(&app, theirs, rx).await.is_err() {
            app.helper_gone();
        }
    });
    let ready = HelperMsg::Ready {
        session_id: 1,
        user: "Student".into(),
    };
    write_json(&mut ours, &ready).await.unwrap();
    ours
}

/// The next message that is not about the lock.
async fn next(helper: &mut DuplexStream) -> HelperMsg {
    let read = async {
        loop {
            let msg = read_json(helper).await.unwrap();
            if !matches!(msg, HelperMsg::Lock { .. } | HelperMsg::SoundMute { .. }) {
                return msg;
            }
        }
    };
    timeout(WAIT, read).await.unwrap()
}

/// The same for a view; small pictures are not answered.
async fn next_view(helper: &mut DuplexStream) -> HelperMsg {
    loop {
        let msg = next(helper).await;
        if !matches!(msg, HelperMsg::CapThumb { .. }) {
            return msg;
        }
    }
}

/// A page that keeps what it gets.
fn page() -> (Channel, UnboundedReceiver<Vec<u8>>) {
    let (to, from) = unbounded_channel();
    let channel = Channel::new(move |body| {
        let bytes = match body {
            InvokeResponseBody::Raw(bytes) => bytes,
            InvokeResponseBody::Json(text) => text.into_bytes(),
        };
        let _ = to.send(bytes);
        Ok(())
    });
    (channel, from)
}

async fn got(page: &mut UnboundedReceiver<Vec<u8>>) -> Vec<u8> {
    timeout(WAIT, page.recv()).await.unwrap().unwrap()
}

/// Runs until the page gets this picture. The helper answers everything with `jpeg`.
async fn picture(helper: &mut DuplexStream, page: &mut UnboundedReceiver<Vec<u8>>, jpeg: &[u8]) {
    let answers = async {
        loop {
            if let HelperMsg::CapThumb { rid, max_w, .. } = next(helper).await {
                assert_eq!(max_w, 320);
                let re = HelperMsg::Re {
                    rid,
                    ok: true,
                    msg: String::new(),
                    w: 320,
                    h: 180,
                };
                write_json(helper, &re).await.unwrap();
                write_bin(helper, jpeg).await.unwrap();
            }
        }
    };
    let seen = async { while got(page).await[32..] != *jpeg {} };
    tokio::select! {
        () = answers => {}
        () = seen => {}
    }
}

fn jpeg(colour: u8) -> Vec<u8> {
    linor_net::img::encode_jpeg(&[colour; 32 * 18 * 3], 32, 18, 60).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn small_pictures() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.add("PC-02").await;
    room.wait_pcs("connected", |p| p.connected).await;
    let mut helper = helper(&pc).await;
    let (channel, mut from) = page();
    app.screens.open(channel);
    lesson::start(app, room.room_id, None).await.unwrap();
    picture(&mut helper, &mut from, &jpeg(1)).await;
    picture(&mut helper, &mut from, &jpeg(99)).await;

    // A message without a picture removes it.
    lesson::end(app).await.unwrap();
    while got(&mut from).await.len() != 32 {}
}

/// Writes one picture of a view.
async fn paint(helper: &mut DuplexStream, colour: u8) {
    paint_as(helper, vec![colour; 300 * 200 * 4]).await;
}

async fn paint_as(helper: &mut DuplexStream, bgra: Vec<u8>) {
    let mut store = TileStore::default();
    let frame = Frame {
        w: 300,
        h: 200,
        bgra,
    };
    store.update(&frame, (-1, -1), 0, 70).unwrap();
    let frame = TileSender::default().next_frame(&store).unwrap();
    write_tile_frame(helper, &frame).await.unwrap();
}

fn ended() -> (Channel<&'static str>, Arc<Mutex<Vec<String>>>) {
    let list = Arc::new(Mutex::new(Vec::new()));
    let store = list.clone();
    let channel = Channel::new(move |body| {
        if let InvokeResponseBody::Json(text) = body {
            store.lock().unwrap().push(text);
        }
        Ok(())
    });
    (channel, list)
}

#[tokio::test(flavor = "multi_thread")]
async fn view_of_one_screen() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    let open = |page| view::open(app, &pc.pk, page, ended().0);
    let error = open(page().0).await.unwrap_err();
    assert_eq!(error.code, "no_lesson");
    lesson::start(app, room.room_id, None).await.unwrap();
    app.views.add_window(&pc.pk).unwrap();
    let error = open(page().0).await.unwrap_err();
    assert_eq!(error.code, "view_no_user");

    let mut helper = helper(&pc).await;
    let (channel, mut from) = page();
    // The agent may not have seen the helper yet.
    let mut result = open(channel.clone()).await;
    for _ in 0..100 {
        if result.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        result = open(channel.clone()).await;
    }
    result.unwrap();
    let start = next_view(&mut helper).await;
    assert!(matches!(start, HelperMsg::CapViewStart(a) if a.max_w == 960 && a.quality == 50));
    paint(&mut helper, 100).await;
    let first = got(&mut from).await;
    assert!(first.windows(11).any(|w| w == b"\"full\":true"));

    // The page asks for a complete picture and gets it at once from the memory.
    app.views.refresh(&pc.pk);
    assert!(got(&mut from)
        .await
        .windows(11)
        .any(|w| w == b"\"full\":true"));
    assert_eq!(next_view(&mut helper).await, HelperMsg::CapViewRefresh);

    // Once more: the computer has only one place, so the old stream ends first.
    let (channel, mut from) = page();
    let (over, reasons) = ended();
    view::open(app, &pc.pk, channel, over).await.unwrap();
    assert_eq!(next_view(&mut helper).await, HelperMsg::CapViewStop);
    let start = next_view(&mut helper).await;
    assert!(matches!(start, HelperMsg::CapViewStart(a) if a.max_w == 960 && a.quality == 50));
    paint(&mut helper, 50).await;
    got(&mut from).await;

    // Large pictures come quickly here, so the quality goes up by itself and the page stays.
    let mut noise = 1_u32;
    let better = loop {
        let mut next_byte = || {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            noise.to_be_bytes()[0]
        };
        let bgra = (0..300 * 200 * 4).map(|_| next_byte()).collect();
        paint_as(&mut helper, bgra).await;
        got(&mut from).await;
        if let Ok(msg) = timeout(Duration::from_millis(300), next_view(&mut helper)).await {
            break msg;
        }
    };
    assert_eq!(better, HelperMsg::CapViewStop);
    let start = next_view(&mut helper).await;
    assert!(matches!(start, HelperMsg::CapViewStart(a) if a.max_w == 1920 && a.quality == 75));
    paint(&mut helper, 60).await;
    got(&mut from).await;
    assert!(reasons.lock().unwrap().is_empty());

    lesson::end(app).await.unwrap();
    assert_eq!(next_view(&mut helper).await, HelperMsg::CapViewStop);
    let told = async {
        while reasons.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(WAIT, told).await.unwrap();
    assert_eq!(*reasons.lock().unwrap(), ["\"no_lesson\""]);
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_the_window_ends_the_view() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    let mut helper = helper(&pc).await;
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    let label = app.views.add_window(&pc.pk).unwrap().unwrap();
    view::open(app, &pc.pk, page().0, ended().0).await.unwrap();
    assert!(matches!(
        next_view(&mut helper).await,
        HelperMsg::CapViewStart(_)
    ));
    assert_eq!(app.views.close(&label).as_ref(), Some(&pc.pk));
    assert_eq!(next_view(&mut helper).await, HelperMsg::CapViewStop);
    // A late question of the closed page opens nothing.
    let late = view::open(app, &pc.pk, page().0, ended().0).await;
    assert_eq!(late.unwrap_err().code, "not_found");
}

#[test]
fn four_windows() {
    let views = view::Views::default();
    let pks: Vec<_> = (0..=4)
        .map(|n| KeyPair::from_seed(&[n; 32]).public())
        .collect();
    let labels: Vec<_> = pks[..MAX_VIEWS]
        .iter()
        .map(|pk| views.add_window(pk).unwrap().unwrap())
        .collect();
    assert!(labels.iter().all(|l| view::is_view(l)) && !view::is_view("main"));
    assert!(views.add_window(&pks[0]).unwrap().is_none());
    let error = views.add_window(&pks[4]).unwrap_err();
    assert_eq!(
        (error.code.as_str(), &error.params["max"]),
        ("view_limit", &4.into())
    );
    assert_eq!(views.close(&labels[1]).as_ref(), Some(&pks[1]));
    assert!(!labels.contains(&views.add_window(&pks[4]).unwrap().unwrap()));
}

#[test]
fn a_window_turns_to_another_computer() {
    let views = view::Views::default();
    let [a, b, c] = [1, 2, 3].map(|n| KeyPair::from_seed(&[n; 32]).public());
    let first = views.add_window(&a).unwrap().unwrap();
    views.add_window(&b).unwrap();
    // The other window has it.
    assert_eq!(views.turn(&first, &b), None);
    assert_eq!(views.turn(&first, &c), Some(a.clone()));
    assert!(views.is_open(&c) && !views.is_open(&a));
    assert_eq!(views.close(&first), Some(c));
}

/// A student UI that keeps the picture of the demonstration; `None` when none is shown.
fn student(pc: &Pc) -> Arc<Mutex<Option<TileStore>>> {
    let (mut ours, theirs) = tokio::io::duplex(1 << 20);
    let app = pc.app.clone();
    let rx = app.ui.attach();
    tokio::spawn(async move { serve_ui(&app, theirs, rx).await.map_err(|_| ()) });
    let shows = Arc::new(Mutex::new(None::<TileStore>));
    let store = shows.clone();
    tokio::spawn(async move {
        let ready = UiMsg::Ready { session_id: 1 };
        write_json(&mut ours, &ready).await.unwrap();
        while let Ok(value) = read_json::<_, Value>(&mut ours).await {
            if value.get("ev").is_some() {
                let header: TilesHeader = serde_json::from_value(value).unwrap();
                let frame = read_tiles(&mut ours, header).await.unwrap();
                if let Some(store) = &mut *store.lock().unwrap() {
                    store.apply_remote(&frame);
                }
                continue;
            }
            match serde_json::from_value(value).unwrap() {
                UiMsg::DemoStart { mode, w, h } => {
                    assert_eq!((mode, w, h), (DemoMode::Window, 300, 200));
                    *store.lock().unwrap() = Some(TileStore::default());
                }
                UiMsg::DemoStop => *store.lock().unwrap() = None,
                _ => {}
            }
        }
    });
    shows
}

#[tokio::test(flavor = "multi_thread")]
async fn demonstration() {
    let room = Room::new().await;
    let colour = Arc::new(AtomicU8::new(0));
    let app = room.app.clone();
    *app.demo.screen.lock().unwrap() = fake(colour.clone());
    let pc1 = room.add("PC-01").await;
    let pc2 = room.add("PC-02").await;
    room.wait_pcs("connected", |p| p.connected).await;
    let (ui1, ui2) = (student(&pc1), student(&pc2));
    let start = |targets: Targets| {
        let app = app.clone();
        async move { demo::start(&app, &targets, DemoMode::Window).await }
    };
    assert_eq!(start(ALL).await.unwrap_err().code, "no_lesson");
    lesson::start(&app, room.room_id, None).await.unwrap();
    lesson::lock_set(&app, &ALL, true, "Diqqat".into())
        .await
        .unwrap();
    // The screens stay locked when the picture cannot be made.
    assert_eq!(start(ALL).await.unwrap_err().code, "demo_screen");
    assert!(room.snapshot().demo.is_none() && room.snapshot().pcs[0].locked);

    colour.store(100, Ordering::Relaxed);
    assert_eq!(start(ALL).await.unwrap().len(), 2);
    assert_eq!(start(ALL).await.unwrap_err().code, "demo_active");
    let shows = |ui: &Arc<Mutex<Option<TileStore>>>| {
        let ui = ui.lock().unwrap();
        ui.as_ref().and_then(shown).map(|f| f.tiles[0].jpeg.clone())
    };
    room.wait("two computers show it", |s| {
        let shown = s
            .demo
            .as_ref()
            .is_some_and(|d| (d.shown, d.targets) == (2, 2));
        shown && shows(&ui1).is_some() && shows(&ui1) == shows(&ui2)
    })
    .await;
    room.wait_pcs("open", |p| !p.locked).await;
    let before = shows(&ui1);
    colour.store(200, Ordering::Relaxed);
    room.wait("a change", |_| {
        shows(&ui1) != before && shows(&ui1) == shows(&ui2)
    })
    .await;

    // A computer that comes late gets it too.
    let pc3 = room.add("PC-03").await;
    let ui3 = student(&pc3);
    room.wait("late computer", |s| {
        s.demo.as_ref().is_some_and(|d| d.shown == 3)
            && s.pcs.iter().all(|p| p.watches)
            && shows(&ui3) == shows(&ui1)
    })
    .await;

    demo::stop(&app).await;
    assert!(room.snapshot().demo.is_none());
    let dark = |ui: &Arc<Mutex<Option<TileStore>>>| ui.lock().unwrap().is_none();
    room.wait("the end", |_| [&ui1, &ui2, &ui3].into_iter().all(dark))
        .await;

    // One computer only; the end of the lesson ends it.
    start(Targets::Some(vec![pc2.pk.clone()])).await.unwrap();
    room.wait("one computer", |s| {
        s.demo
            .as_ref()
            .is_some_and(|d| (d.shown, d.targets) == (1, 1))
            && shows(&ui2).is_some()
    })
    .await;
    assert!(dark(&ui1) && dark(&ui3));
    lesson::end(&app).await.unwrap();
    room.wait("the end of the lesson", |s| s.demo.is_none() && dark(&ui2))
        .await;
}
