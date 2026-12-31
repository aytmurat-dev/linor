//! Pictures of the screen and the demonstration with a simulated helper and student UI
//! (4.2.11, 4.4.8, 4.5.11).

mod common;

use common::{claim, code, ok, Teacher, TestAgent};
use linor_agent::pipes::{serve_helper, serve_ui};
use linor_core::consts::ALPN_SESSION;
use linor_core::doc::Role;
use linor_core::proto::{
    DemoMode, ErrCode, HelperMsg, ThumbEvent, TilesHeader, TrayState, UiMsg, ViewArgs, ViewCmd,
};
use linor_core::screen::Frame;
use linor_net::frame::{read_bin, read_json, write_bin, write_json, FrameError};
use linor_net::iroh::endpoint::{RecvStream, SendStream};
use linor_net::rpc::{RpcClient, RpcError};
use linor_net::tiles::{
    read_tile_frame, read_tiles, write_tile_frame, TileFrame, TileSender, TileStore,
};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::DuplexStream;
use tokio::time::timeout;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(10);

struct Room {
    agent: TestAgent,
    teacher: Teacher,
    rpc: RpcClient,
}

/// An agent with a running lesson.
async fn lesson() -> Room {
    let agent = TestAgent::start(true, 60_000).await;
    let teacher = agent.teacher("T", &[Role::Teacher]).await;
    let rpc = agent.session(&teacher).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    Room {
        agent,
        teacher,
        rpc,
    }
}

impl Room {
    async fn helper(&self) -> DuplexStream {
        let (mut ours, theirs) = tokio::io::duplex(1 << 20);
        let app = self.agent.app.clone();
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
        assert!(matches!(next(&mut ours).await, HelperMsg::Lock { .. }));
        let sound = next(&mut ours).await;
        assert_eq!(sound, HelperMsg::SoundMute { on: false });
        ours
    }

    async fn ui(&self) -> DuplexStream {
        let (mut ours, theirs) = tokio::io::duplex(1 << 20);
        let app = self.agent.app.clone();
        let rx = app.ui.attach();
        tokio::spawn(async move { serve_ui(&app, theirs, rx).await.map_err(|_| ()) });
        let ready = UiMsg::Ready { session_id: 1 };
        write_json(&mut ours, &ready).await.unwrap();
        ours
    }

    async fn thumbs(&self) -> RecvStream {
        let args = json!({"interval_ms": 500, "max_w": 320, "quality": 60});
        let open = self.rpc.open_stream::<Value>("screen.thumb", &args).await;
        open.unwrap().2
    }

    async fn view(&self) -> Result<(SendStream, RecvStream), RpcError> {
        let args = view_args();
        let open = self.rpc.open_stream::<Value>("screen.view", &args);
        open.await.map(|(_, send, recv)| (send, recv))
    }
}

fn view_args() -> ViewArgs {
    ViewArgs {
        max_w: 960,
        fps: 5,
        quality: 50,
    }
}

async fn next(helper: &mut DuplexStream) -> HelperMsg {
    timeout(WAIT, read_json(helper)).await.unwrap().unwrap()
}

/// Answers the next request; `None`: the screen is locked.
async fn answer(helper: &mut DuplexStream, jpeg: Option<&[u8]>) {
    let HelperMsg::CapThumb { rid, max_w, .. } = next(helper).await else {
        panic!("cap.thumb expected");
    };
    assert_eq!(max_w, 320);
    let re = HelperMsg::Re {
        rid,
        ok: jpeg.is_some(),
        msg: if jpeg.is_some() { "" } else { "locked" }.into(),
        w: 320,
        h: 180,
    };
    write_json(helper, &re).await.unwrap();
    if let Some(jpeg) = jpeg {
        write_bin(helper, jpeg).await.unwrap();
    }
}

async fn event(recv: &mut RecvStream) -> Result<ThumbEvent, FrameError> {
    timeout(WAIT, read_json(recv)).await.unwrap()
}

async fn picture(recv: &mut RecvStream) -> Vec<u8> {
    let ThumbEvent::Frame(frame) = event(recv).await.unwrap() else {
        panic!("a picture expected");
    };
    assert_eq!((frame.w, frame.h), (320, 180));
    read_bin(recv).await.unwrap()
}

/// Messages of the UI pipe up to the wanted one; frames of tiles are not expected before it.
async fn ui_until(ui: &mut DuplexStream, wanted: &UiMsg) {
    let find = async { while read_json::<_, UiMsg>(ui).await.unwrap() != *wanted {} };
    let found = timeout(WAIT, find).await;
    assert!(found.is_ok(), "{wanted:?} has not come");
}

fn tray(state: TrayState) -> UiMsg {
    let teacher = if state == TrayState::Normal { "" } else { "T" };
    let teacher = teacher.into();
    UiMsg::Tray { state, teacher }
}

/// A picture of one colour.
fn paint(store: &mut TileStore, colour: u8) {
    let (w, h) = (300, 200);
    let bgra = vec![colour; (w * h * 4) as usize];
    let frame = Frame { w, h, bgra };
    store.update(&frame, (-1, -1), 0, 70).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_pictures_do_not_show_is_reported() {
    let room = lesson().await;
    let app = room.agent.app.clone();
    let mut helper = room.helper().await;
    let states: [(bool, &str, bool, &[&str]); 3] = [
        (true, "help.exe", true, &["clipboard", "desktop", "window"]),
        (false, "help.exe", false, &["window"]),
        (false, "", false, &[]),
    ];
    for (desktop, window, clipboard, codes) in states {
        let window = window.to_owned();
        let msg = HelperMsg::Unseen {
            desktop,
            window,
            clipboard,
        };
        write_json(&mut helper, &msg).await.unwrap();
        // The other problems do not belong to this test.
        let ours = || {
            let mut list = app.problems();
            list.retain(|code| ["clipboard", "desktop", "window"].contains(&&**code));
            list
        };
        for _ in 0..100 {
            if ours() == codes {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(ours(), codes);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn small_pictures() {
    let room = lesson().await;
    let mut ui = room.ui().await;
    ui_until(&mut ui, &tray(TrayState::Lesson)).await;
    let mut recv = room.thumbs().await;
    ui_until(&mut ui, &tray(TrayState::Viewing)).await;
    // Nobody is logged on.
    assert_eq!(event(&mut recv).await.unwrap(), ThumbEvent::Nouser);

    let mut helper = room.helper().await;
    for (jpeg, new) in [
        (Some(&b"one"[..]), true),
        (Some(b"one"), false),
        (None, false),
        (Some(b"two"), true),
    ] {
        answer(&mut helper, jpeg).await;
        let mut got = event(&mut recv).await.unwrap();
        // Sent before the helper came.
        while got == ThumbEvent::Nouser {
            got = event(&mut recv).await.unwrap();
        }
        if new {
            assert!(matches!(got, ThumbEvent::Frame(_)));
            assert_eq!(Some(&read_bin(&mut recv).await.unwrap()[..]), jpeg);
        } else {
            assert_eq!(got, ThumbEvent::Same);
        }
    }

    // The end of the lesson ends the stream and the orange icon.
    let id = room.agent.app.inner().lesson.as_ref().unwrap().lesson_id;
    ok(&room.rpc, "lesson.release", json!({ "lesson_id": id })).await;
    while event(&mut recv).await.is_ok() {}
    ui_until(&mut ui, &tray(TrayState::Normal)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn newer_stream_replaces_the_old_one() {
    let room = lesson().await;
    let mut ui = room.ui().await;
    let mut helper = room.helper().await;
    let mut old = room.thumbs().await;
    answer(&mut helper, Some(b"one")).await;
    assert_eq!(picture(&mut old).await, b"one");
    let mut new = room.thumbs().await;
    while event(&mut old).await.is_ok() {}
    // A request of the old stream may still come first.
    let answers = async {
        loop {
            answer(&mut helper, Some(b"one")).await;
        }
    };
    tokio::select! {
        got = picture(&mut new) => assert_eq!(got, b"one"),
        () = answers => {}
    }
    drop(new);
    ui_until(&mut ui, &tray(TrayState::Viewing)).await;
    // The client left: the icon is green again although the lesson goes on.
    ui_until(&mut ui, &tray(TrayState::Lesson)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_owner_sees_the_screen() {
    let room = lesson().await;
    let other = room.agent.teacher("Other", &[Role::Teacher]).await;
    let rpc = room.agent.hello(&other, ALPN_SESSION).await.unwrap().0;
    let thumb = json!({"interval_ms": 500, "max_w": 320, "quality": 60});
    let demo = json!({"demo_id": Uuid::nil()});
    let view = serde_json::to_value(view_args()).unwrap();
    for (op, args) in [
        ("screen.thumb", &thumb),
        ("screen.view", &view),
        ("demo.stop", &demo),
        ("demo.frames", &demo),
    ] {
        assert_eq!(code(&rpc, op, args.clone()).await, ErrCode::NotOwner);
    }
    let bad = json!({"interval_ms": 100, "max_w": 320, "quality": 60});
    let bad = code(&room.rpc, "screen.thumb", bad).await;
    assert_eq!(bad, ErrCode::BadRequest);
    // Nobody is logged on.
    let none = room.view().await.err().unwrap();
    assert_eq!(none.remote_code(), Some(ErrCode::NotFound));
    let _ = &room.teacher;
}

#[tokio::test(flavor = "multi_thread")]
async fn view_of_one_screen() {
    let room = lesson().await;
    let mut helper = room.helper().await;
    let mut ui = room.ui().await;
    let (mut send, mut recv) = room.view().await.unwrap();
    assert_eq!(
        next(&mut helper).await,
        HelperMsg::CapViewStart(view_args())
    );
    ui_until(&mut ui, &tray(TrayState::Viewing)).await;
    let busy = room.view().await.err().unwrap();
    assert_eq!(busy.remote_code(), Some(ErrCode::Busy));

    let (mut store, mut sender) = (TileStore::default(), TileSender::default());
    for (colour, full) in [(10, true), (20, true)] {
        paint(&mut store, colour);
        let frame = sender.next_frame(&store).unwrap();
        write_tile_frame(&mut helper, &frame).await.unwrap();
        let got = timeout(WAIT, read_tile_frame(&mut recv)).await;
        let got = got.unwrap().unwrap();
        assert_eq!((got.header.full, &got.tiles), (full, &frame.tiles));
    }
    write_json(&mut send, &ViewCmd::Refresh).await.unwrap();
    assert_eq!(next(&mut helper).await, HelperMsg::CapViewRefresh);

    // The client closes the stream.
    send.finish().unwrap();
    assert_eq!(next(&mut helper).await, HelperMsg::CapViewStop);
    ui_until(&mut ui, &tray(TrayState::Lesson)).await;

    // The end of the lesson stops another one.
    let (_send, mut recv) = room.view().await.unwrap();
    next(&mut helper).await;
    let id = room.agent.app.inner().lesson.as_ref().unwrap().lesson_id;
    ok(&room.rpc, "lesson.release", json!({ "lesson_id": id })).await;
    assert_eq!(next(&mut helper).await, HelperMsg::CapViewStop);
    let end = timeout(WAIT, read_tile_frame(&mut recv)).await.unwrap();
    assert!(end.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn view_ends_with_the_helper() {
    let room = lesson().await;
    let mut helper = room.helper().await;
    let (_send, mut recv) = room.view().await.unwrap();
    next(&mut helper).await;
    drop(helper);
    let end = timeout(WAIT, read_tile_frame(&mut recv)).await.unwrap();
    assert!(end.is_err());
    let mut helper = room.helper().await;
    // The place is free again.
    let _view = room.view().await.unwrap();
    let started = next(&mut helper).await;
    assert_eq!(started, HelperMsg::CapViewStart(view_args()));
}

async fn demo_start(room: &Room, mode: DemoMode) -> (Value, SendStream) {
    let id = Uuid::new_v4();
    let args = json!({"demo_id": id, "mode": mode, "w": 300, "h": 200});
    ok(&room.rpc, "demo.start", args).await;
    let id = json!({ "demo_id": id });
    let send = frames(room, &id).await;
    (id, send)
}

/// Opens the stream of `demo.frames`.
async fn frames(room: &Room, id: &Value) -> SendStream {
    let conn = room.rpc.connection();
    let (mut send, _) = conn.open_bi().await.unwrap();
    let request = json!({"id": Uuid::new_v4(), "op": "demo.frames", "args": id});
    write_json(&mut send, &request).await.unwrap();
    send
}

/// The next message or frame about the demonstration.
async fn demo_out(ui: &mut DuplexStream) -> Result<TileFrame, UiMsg> {
    let read = async {
        loop {
            let value: Value = read_json(ui).await.unwrap();
            if value.get("ev").is_some() {
                let header: TilesHeader = serde_json::from_value(value).unwrap();
                return Ok(read_tiles(ui, header).await.unwrap());
            }
            let msg: UiMsg = serde_json::from_value(value).unwrap();
            if matches!(msg, UiMsg::DemoStart { .. } | UiMsg::DemoStop) {
                return Err(msg);
            }
        }
    };
    timeout(WAIT, read).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn demonstration() {
    let room = lesson().await;
    let app = &room.agent.app;
    let mut ui = room.ui().await;
    let (id, mut send) = demo_start(&room, DemoMode::Full).await;
    let begin = UiMsg::DemoStart {
        mode: DemoMode::Full,
        w: 300,
        h: 200,
    };
    assert_eq!(demo_out(&mut ui).await, Err(begin.clone()));
    assert!(*app.focus_keys.borrow());

    let (mut store, mut sender) = (TileStore::default(), TileSender::default());
    paint(&mut store, 50);
    let frame = sender.next_frame(&store).unwrap();
    write_tile_frame(&mut send, &frame).await.unwrap();
    assert_eq!(demo_out(&mut ui).await.unwrap().tiles, frame.tiles);

    // The student ends the UI: the new one gets the complete picture at once.
    drop(ui);
    let mut ui = room.ui().await;
    assert_eq!(demo_out(&mut ui).await, Err(begin));
    let again = demo_out(&mut ui).await.unwrap();
    assert!(again.header.full && again.tiles == frame.tiles);
    assert!(*app.focus_keys.borrow());

    // Another number changes nothing.
    let other = json!({"demo_id": Uuid::new_v4()});
    ok(&room.rpc, "demo.stop", other.clone()).await;
    assert!(*app.focus_keys.borrow());
    let missing = code(&room.rpc, "demo.frames", other).await;
    assert_eq!(missing, ErrCode::NotFound);
    ok(&room.rpc, "demo.stop", id).await;
    assert_eq!(demo_out(&mut ui).await, Err(UiMsg::DemoStop));
    assert!(!*app.focus_keys.borrow());
}

#[tokio::test(flavor = "multi_thread")]
async fn demonstration_and_the_lock() {
    let room = lesson().await;
    let app = &room.agent.app;
    let mut ui = room.ui().await;
    ok(&room.rpc, "lock.set", json!({"on": true})).await;
    let args = json!({"demo_id": Uuid::new_v4(), "mode": "window", "w": 300, "h": 200});
    let refused = code(&room.rpc, "demo.start", args).await;
    assert_eq!(refused, ErrCode::Conflict);
    ok(&room.rpc, "lock.set", json!({"on": false})).await;

    // In a window the student goes on working, so the keys stay free.
    demo_start(&room, DemoMode::Window).await;
    assert!(demo_out(&mut ui).await.is_err());
    assert!(!*app.focus_keys.borrow());
    // The end of the lesson ends it.
    let id = app.inner().lesson.as_ref().unwrap().lesson_id;
    ok(&room.rpc, "lesson.release", json!({ "lesson_id": id })).await;
    assert_eq!(demo_out(&mut ui).await, Err(UiMsg::DemoStop));
}
