//! Sites, programs, sound, polls, the raised hand, remote control and the clipboard with a
//! simulated helper and student UI (7.5.6–7.9.7).
mod common;

use common::{claim, code, next, ok, quiet, ui_until, TestAgent};
use linor_core::doc::Role;
use linor_core::proto::{AgentEvent, ErrCode, HelperMsg, UiMsg};
use linor_core::tools::{HandEvent, InputEvent, InputMode, PollAnswer};
use linor_net::frame::{read_json, write_json};
use linor_net::iroh::endpoint::RecvStream;
use linor_net::rpc::RpcClient;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::DuplexStream;
use uuid::Uuid;

async fn lesson(settings: Value) -> (TestAgent, RpcClient, Uuid) {
    let a = TestAgent::start(true, 60_000).await;
    a.put_policy(1, settings).await;
    let t = a.teacher("T", &[Role::Teacher]).await;
    let rpc = a.session(&t).await;
    let id = Uuid::new_v4();
    ok(&rpc, "lesson.claim", claim(id, false)).await;
    (a, rpc, id)
}

async fn events(rpc: &RpcClient) -> RecvStream {
    let open = rpc.open_stream::<Value>("events.sub", &json!({})).await;
    open.unwrap().2
}

/// The next event that is not a status.
async fn event(events: &mut RecvStream) -> AgentEvent {
    loop {
        let read = tokio::time::timeout(Duration::from_secs(10), read_json(events));
        match read.await.unwrap().unwrap() {
            AgentEvent::Status(_) => {}
            event => return event,
        }
    }
}

async fn say(ui: &mut DuplexStream, message: UiMsg) {
    write_json(ui, &message).await.unwrap();
}

#[tokio::test]
async fn sites_and_programs() {
    let launcher = Uuid::new_v4();
    let path = r"C:\Program Files\A\a.exe";
    let apps = json!({"launchers": [
        {"id": launcher, "name": "A", "path": path, "args": "/x"}]});
    let (a, rpc, _) = lesson(json!({ "apps": apps })).await;
    let site = json!({"url": "https://a.uz/"});
    // Nobody can open it.
    assert_eq!(
        code(&rpc, "site.open", site.clone()).await,
        ErrCode::NotFound
    );
    let mut ui = a.ui().await;
    ok(&rpc, "site.open", site).await;
    let url = |m: &UiMsg| match m {
        UiMsg::Open { url } => Some(url.clone()),
        _ => None,
    };
    assert_eq!(ui_until(&mut ui, url).await, "https://a.uz/");
    let bad = json!({"url": "file:///c:/windows"});
    assert_eq!(code(&rpc, "site.open", bad).await, ErrCode::BadRequest);
    let unknown = json!({"launcher_id": Uuid::nil()});
    assert_eq!(code(&rpc, "app.run", unknown).await, ErrCode::NotFound);
    ok(&rpc, "app.run", json!({"launcher_id": launcher})).await;
    let run = |m: &UiMsg| match m {
        UiMsg::Run { path, args } => Some((path.clone(), args.clone())),
        _ => None,
    };
    assert_eq!(ui_until(&mut ui, run).await, (path.into(), "/x".into()));

    let mut helper = a.helper().await;
    let protected = json!({"exe": "explorer.exe"});
    assert_eq!(
        code(&rpc, "app.close", protected).await,
        ErrCode::BadRequest
    );
    ok(&rpc, "app.close", json!({"exe": "game.exe"})).await;
    let exe = "game.exe".into();
    assert_eq!(
        next::<HelperMsg>(&mut helper).await,
        HelperMsg::AppClose { exe }
    );
}

#[tokio::test]
async fn sound_returns_with_the_end_of_the_lesson() {
    let (a, rpc, id) = lesson(json!({})).await;
    let mut helper = a.helper().await;
    ok(&rpc, "sound.mute", json!({"on": true})).await;
    assert_eq!(
        next::<HelperMsg>(&mut helper).await,
        HelperMsg::SoundMute { on: true }
    );
    // A new helper continues.
    let mut helper = a.helper().await;
    assert_eq!(
        next::<HelperMsg>(&mut helper).await,
        HelperMsg::SoundMute { on: true }
    );
    ok(&rpc, "lesson.release", json!({"lesson_id": id})).await;
    assert_eq!(
        next::<HelperMsg>(&mut helper).await,
        HelperMsg::SoundMute { on: false }
    );
    quiet(&mut helper).await;
}

#[tokio::test]
async fn one_answer_to_a_poll() {
    let (a, rpc, _) = lesson(json!({})).await;
    let mut ui = a.ui().await;
    let mut teacher = events(&rpc).await;
    let poll_id = Uuid::new_v4();
    let poll =
        json!({"poll_id": poll_id, "question": "2+2", "options": ["3", "4"], "duration_s": 60});
    let mut bad = poll.clone();
    bad["options"] = json!(["1"]);
    assert_eq!(code(&rpc, "poll.start", bad).await, ErrCode::BadRequest);
    ok(&rpc, "poll.start", poll).await;
    let shown = |m: &UiMsg| match m {
        UiMsg::PollShow(poll) => Some(poll.clone()),
        _ => None,
    };
    assert_eq!(ui_until(&mut ui, shown).await.duration_s, 60);
    // A new UI has lost the window.
    let mut ui = a.ui().await;
    assert!(ui_until(&mut ui, shown).await.duration_s <= 60);
    let answer = |poll_id, option| UiMsg::PollAnswer(PollAnswer { poll_id, option });
    // A strange number, another poll, the answer and a second one.
    for (id, option) in [(poll_id, 2), (Uuid::nil(), 1), (poll_id, 1), (poll_id, 0)] {
        say(&mut ui, answer(id, option)).await;
    }
    let only = AgentEvent::PollAnswer(PollAnswer { poll_id, option: 1 });
    assert_eq!(event(&mut teacher).await, only);
    let more = tokio::time::timeout(Duration::from_millis(300), event(&mut teacher));
    assert!(more.await.is_err());
    // A new listener learns it, too.
    assert_eq!(event(&mut events(&rpc).await).await, only);

    let stopped = |m: &UiMsg| match m {
        UiMsg::PollStop(args) => Some(args.poll_id),
        _ => None,
    };
    ok(&rpc, "poll.stop", json!({"poll_id": Uuid::nil()})).await;
    quiet(&mut ui).await;
    ok(&rpc, "poll.stop", json!({"poll_id": poll_id})).await;
    assert_eq!(ui_until(&mut ui, stopped).await, poll_id);
}

#[tokio::test]
async fn hand_goes_down_with_the_lesson() {
    let (a, rpc, id) = lesson(json!({})).await;
    let mut ui = a.ui().await;
    let mut teacher = events(&rpc).await;
    let hand = |on| AgentEvent::Hand(HandEvent { on });
    say(&mut ui, UiMsg::Hand(HandEvent { on: true })).await;
    assert_eq!(event(&mut teacher).await, hand(true));
    assert_eq!(event(&mut events(&rpc).await).await, hand(true));
    ok(&rpc, "lesson.release", json!({"lesson_id": id})).await;
    assert_eq!(event(&mut teacher).await, hand(false));
    // Without a lesson nobody would see it.
    say(&mut ui, UiMsg::Hand(HandEvent { on: true })).await;
    let more = tokio::time::timeout(Duration::from_millis(300), event(&mut teacher));
    assert!(more.await.is_err());
}

#[tokio::test]
async fn remote_control_ends_with_its_stream() {
    let (a, rpc, id) = lesson(json!({})).await;
    let mode = |mode| HelperMsg::InputMode { mode };
    let start = json!({"mode": "exclusive"});
    assert_eq!(
        code(&rpc, "input.start", start.clone()).await,
        ErrCode::NotFound
    );
    let mut helper = a.helper().await;
    assert_eq!(
        code(&rpc, "input.start", json!({"mode": "none"})).await,
        ErrCode::BadRequest
    );
    ok(&rpc, "input.start", start.clone()).await;
    assert_eq!(
        next::<HelperMsg>(&mut helper).await,
        mode(InputMode::Exclusive)
    );
    let mut stream = rpc
        .upload("input.events", &json!({}))
        .await
        .unwrap()
        .into_stream();
    let event = InputEvent::Move { x: 1, y: 2 };
    write_json(&mut stream, &event).await.unwrap();
    assert_eq!(
        next::<HelperMsg>(&mut helper).await,
        HelperMsg::InputEv(event)
    );
    stream.finish().unwrap();
    assert_eq!(next::<HelperMsg>(&mut helper).await, mode(InputMode::None));

    // Events without a start.
    assert_eq!(
        code(&rpc, "input.events", json!({})).await,
        ErrCode::NotFound
    );
    // The command and the end of the lesson.
    ok(&rpc, "input.start", start.clone()).await;
    ok(&rpc, "input.stop", json!({})).await;
    ok(&rpc, "input.start", start).await;
    ok(&rpc, "lesson.release", json!({"lesson_id": id})).await;
    for wanted in [
        InputMode::Exclusive,
        InputMode::None,
        InputMode::Exclusive,
        InputMode::None,
    ] {
        assert_eq!(next::<HelperMsg>(&mut helper).await, mode(wanted));
    }
}

#[tokio::test]
async fn remote_control_ends_in_silence() {
    let (a, rpc, _) = lesson(json!({})).await;
    let mut helper = a.helper().await;
    ok(&rpc, "input.start", json!({"mode": "shared"})).await;
    let mode = |mode| HelperMsg::InputMode { mode };
    assert_eq!(
        next::<HelperMsg>(&mut helper).await,
        mode(InputMode::Shared)
    );
    // The stream stays open, but nothing comes.
    let _stream = rpc.upload("input.events", &json!({})).await.unwrap();
    let started = std::time::Instant::now();
    let read = tokio::time::timeout(
        Duration::from_secs(13),
        read_json::<_, HelperMsg>(&mut helper),
    );
    assert_eq!(read.await.unwrap().unwrap(), mode(InputMode::None));
    assert!(started.elapsed() > Duration::from_secs(8));
}

#[tokio::test]
async fn clipboard_is_guarded_during_an_exam() {
    let (a, rpc, id) = lesson(json!({"lesson": {"may_allowlist": true}})).await;
    let mut helper = a.helper().await;
    let layer = |sticky| json!({"layer": {"sticky": sticky, "duration_ms": 60_000}});
    let guard = |on| HelperMsg::ClipboardGuard { on };
    ok(&rpc, "guard.lesson.apply", layer(false)).await;
    assert_eq!(next::<HelperMsg>(&mut helper).await, guard(false));
    ok(&rpc, "guard.lesson.apply", layer(true)).await;
    assert_eq!(next::<HelperMsg>(&mut helper).await, guard(true));
    // It lasts longer than the lesson and the helper.
    ok(&rpc, "lesson.release", json!({"lesson_id": id})).await;
    let mut helper = a.helper().await;
    assert_eq!(next::<HelperMsg>(&mut helper).await, guard(true));
    a.clock.advance(60_000);
    a.app.tick();
    assert_eq!(next::<HelperMsg>(&mut helper).await, guard(false));
}
