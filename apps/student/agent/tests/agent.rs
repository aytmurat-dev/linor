mod common;

use common::{claim, code, membership, ok, FakePlatform, TestAgent};
use linor_agent::app::App;
use linor_agent::events::Event;
use linor_agent::files::{FromUi, ToUi};
use linor_agent::run::Agent;
use linor_core::consts::{
    ALPN_ADMIN, ALPN_SESSION, CONNECTIONS_FOR_ADMIN, HELLO_FAIL_LIMIT, HELLO_TIMEOUT_MS,
    MAX_CONNECTIONS, MAX_CONNECTIONS_PER_KEY, MEMBERSHIP_FILE,
};
use linor_core::crypto::{org_hash, KeyPair};
use linor_core::doc::Role::{Admin, Teacher};
use linor_core::proto::{
    AgentState, ErrCode, HelperMsg, InputMode, PollAnswer, PowerAction, TrayState, UiMsg,
    NO_PROGRAM,
};
use linor_core::time::now_ms;
use linor_net::discovery::DiscoveryClient;
use linor_net::rpc::RpcError;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const LONG: u64 = 120_000;

fn unauthorized(e: &RpcError, reason: &str) {
    match e {
        RpcError::Remote { code, msg, .. } => {
            assert_eq!((*code, msg.as_str()), (ErrCode::Unauthorized, reason));
        }
        e => panic!("{e}"),
    }
}

#[tokio::test]
async fn command_without_hello_is_rejected() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[Teacher]).await;
    let rpc = a.connect(&t, ALPN_SESSION).await.unwrap();
    assert_eq!(
        code(&rpc, "status.get", json!({})).await,
        ErrCode::Unauthorized
    );
    tokio::time::timeout(Duration::from_secs(5), rpc.connection().closed())
        .await
        .expect("the connection must be closed");
}

#[tokio::test]
async fn silent_connection_is_closed_after_three_seconds() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[Teacher]).await;
    let rpc = a.connect(&t, ALPN_SESSION).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), rpc.connection().closed())
        .await
        .expect("the connection must be closed");
}

#[tokio::test]
async fn invalid_permits() {
    let a = TestAgent::start(true, LONG).await;
    let other_org = KeyPair::generate().unwrap();
    let far = now_ms() + 86_400_000;
    let t = a.teacher_with("A", &[Teacher], &other_org, far).await;
    unauthorized(
        &a.hello(&t, ALPN_SESSION).await.unwrap_err(),
        "wrong_signer",
    );
    let old = now_ms() - 3 * 86_400_000;
    let t = a.teacher_with("A", &[Teacher], &a.org, old).await;
    unauthorized(&a.hello(&t, ALPN_SESSION).await.unwrap_err(), "expired");
    // A valid permit used by somebody else.
    let mut thief = a.teacher("B", &[Teacher]).await;
    thief.permit = a.teacher("A", &[Teacher]).await.permit;
    unauthorized(
        &a.hello(&thief, ALPN_SESSION).await.unwrap_err(),
        "holder_mismatch",
    );
}

#[tokio::test]
async fn admin_alpn_needs_the_admin_role() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[Teacher]).await;
    let e = a.hello(&t, ALPN_ADMIN).await.unwrap_err();
    assert_eq!(e.remote_code(), Some(ErrCode::Forbidden));
    // Administration commands do not exist on the session protocol.
    let rpc = a.session(&t).await;
    let args = json!({"doc": membership(&a.org, a.room.room_id, &a.app.agent_pk(), "X")});
    assert_eq!(
        code(&rpc, "membership.put", args).await,
        ErrCode::Unsupported
    );
}

#[tokio::test]
async fn pending_agent_is_approved_without_restart() {
    let a = TestAgent::start(false, LONG).await;
    let t = a.teacher("A", &[Teacher, Admin]).await;
    let (rpc, hello) = a.hello(&t, ALPN_SESSION).await.unwrap();
    assert_eq!(hello.state, AgentState::Pending);
    assert_eq!(
        hello.caps,
        ["lock", "guard", "screen", "ext", "tools", "soft", "restrict"]
    );
    assert_eq!(
        code(&rpc, "lock.set", json!({"on": true})).await,
        ErrCode::NotPaired
    );
    ok(&rpc, "status.get", json!({})).await;

    let mut ui = a.app.ui.attach();
    let admin = a.admin(&t).await;
    let pk = a.app.agent_pk();
    let foreign = membership(&KeyPair::generate().unwrap(), a.room.room_id, &pk, "PC-7");
    let bad = code(&admin, "membership.put", json!({ "doc": foreign })).await;
    assert_eq!(bad, ErrCode::Forbidden);
    let wrong_pc = membership(&a.org, a.room.room_id, &a.org.public(), "PC-7");
    let bad = code(&admin, "membership.put", json!({ "doc": wrong_pc })).await;
    assert_eq!(bad, ErrCode::BadRequest);
    let wrong_room = membership(&a.org, Uuid::new_v4(), &pk, "PC-7");
    let bad = code(&admin, "membership.put", json!({ "doc": wrong_room })).await;
    assert_eq!(bad, ErrCode::BadRequest);

    let doc = membership(&a.org, a.room.room_id, &pk, "PC-7");
    ok(&admin, "membership.put", json!({ "doc": doc })).await;
    assert!(linor_agent::state::state_file(&a.dir, MEMBERSHIP_FILE).exists());
    let (_rpc, hello) = a.hello(&t, ALPN_SESSION).await.unwrap();
    assert_eq!(
        (hello.state, hello.pc_name.as_str()),
        (AgentState::Active, "PC-7")
    );
    // The UI learns the new state, which closes its "pending" window.
    match ui.recv().await.unwrap() {
        UiMsg::Config(c) => {
            assert_eq!((c.state, c.pc_name.as_str()), (AgentState::Active, "PC-7"));
            assert!(c.pc_code_long.starts_with(&c.pc_code));
        }
        m => panic!("{m:?}"),
    }

    let bad = code(&admin, "agent.rename", json!({"pc_name": "bad name"})).await;
    assert_eq!(bad, ErrCode::BadRequest);
    ok(&admin, "agent.rename", json!({"pc_name": "PC-8"})).await;
    // What the support needs, with the last lines of the log (H10-02).
    let logs = a.app.cfg.data_dir.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("agent.log.2026-01-01"), "the last line").unwrap();
    let told = ok(&admin, "diag.get", json!({})).await;
    let summary = told["summary"].as_str().unwrap();
    assert!(summary.contains("build ") && summary.contains("disk_free_mb: "));
    assert!(told["log"].as_str().unwrap().ends_with("the last line"));
    assert_eq!(
        a.app.db.meta_get("pc_name").unwrap().as_deref(),
        Some("PC-8")
    );
}

#[tokio::test]
async fn claim_busy_force_renew_release() {
    let a = TestAgent::start(true, LONG).await;
    let ta = a.teacher("Ali", &[Teacher]).await;
    let tb = a.teacher("Vali", &[Teacher]).await;
    let boss = a.teacher("Boss", &[Teacher, Admin]).await;
    let (ra, rb, rboss) = (
        a.session(&ta).await,
        a.session(&tb).await,
        a.session(&boss).await,
    );
    let (l1, l2, l3) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());

    assert_eq!(
        code(&ra, "lock.set", json!({"on": true})).await,
        ErrCode::NotOwner
    );
    let renew = json!({ "lesson_id": l1 });
    assert_eq!(
        code(&ra, "lesson.renew", renew.clone()).await,
        ErrCode::NotFound
    );

    let lesson = ok(&ra, "lesson.claim", claim(l1, false)).await;
    assert_eq!(lesson["owner_name"], "Ali");
    match rb.call::<Value>("lesson.claim", &claim(l2, true)).await {
        Err(RpcError::Remote { code, extra, .. }) => {
            assert_eq!(code, ErrCode::Busy);
            assert_eq!(extra["owner_name"], "Ali");
            assert!(extra["until_ms"].as_i64().unwrap() > now_ms());
        }
        r => panic!("{r:?}"),
    }
    assert_eq!(
        code(&rb, "lesson.renew", renew.clone()).await,
        ErrCode::NotOwner
    );
    assert_eq!(
        code(&rb, "lesson.release", renew.clone()).await,
        ErrCode::NotOwner
    );
    assert!(ok(&ra, "lesson.renew", renew.clone()).await["until_ms"].is_i64());

    // The same owner replaces the lesson id.
    ok(&ra, "lesson.claim", claim(l2, false)).await;
    assert_eq!(code(&ra, "lesson.renew", renew).await, ErrCode::NotFound);

    let bad = code(&rboss, "lesson.claim", claim(l3, false)).await;
    assert_eq!(bad, ErrCode::Busy);
    let lesson = ok(&rboss, "lesson.claim", claim(l3, true)).await;
    assert_eq!(lesson["owner_name"], "Boss");
    ok(&rboss, "lesson.release", json!({ "lesson_id": l3 })).await;
    assert!(ok(&ra, "status.get", json!({})).await["lesson"].is_null());

    let events = a.events();
    let ends: Vec<&Value> = events
        .iter()
        .filter(|(k, _)| k == "lesson_end")
        .map(|(_, d)| &d["reason"])
        .collect();
    assert_eq!(ends, ["release", "takeover", "release"]);
    assert_eq!(
        events.iter().filter(|(k, _)| k == "lesson_start").count(),
        3
    );
}

#[tokio::test]
async fn lock_reaches_the_helper_and_ends_with_the_lesson() {
    let a = TestAgent::start(true, 2_000).await;
    let t = a.teacher("Ali", &[Teacher]).await;
    let rpc = a.session(&t).await;
    let mut ui = a.app.ui.attach();
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    assert_eq!(
        ui.recv().await,
        Some(UiMsg::Tray {
            state: TrayState::Lesson,
            teacher: "Ali".into()
        })
    );
    a.put_policy(1, json!({"lock": {"color": "#2438C4", "transparency": 40}}))
        .await;
    // The helper is not connected yet: the lock waits for it. An earlier teacher sends a text.
    ok(&rpc, "lock.set", json!({"on": true, "text": "Sinov"})).await;
    let mut helper = a.app.helper.attach();
    a.app.helper_ready();
    match helper.recv().await.unwrap() {
        HelperMsg::Lock { on, look } => {
            assert!(on);
            assert_eq!((&*look.color, look.transparency), ("#2438C4", 40));
        }
        m => panic!("{m:?}"),
    }
    assert_eq!(
        helper.recv().await,
        Some(HelperMsg::SoundMute { on: false })
    );
    // A new look comes to a screen that is locked already.
    a.put_policy(2, json!({"lock": {"color": "#00704A"}})).await;
    match helper.recv().await.unwrap() {
        HelperMsg::Lock { on: true, look } => assert_eq!(look.color, "#00704A"),
        m => panic!("{m:?}"),
    }
    // The lesson is not renewed: it expires and the screen opens by itself.
    let msg = tokio::time::timeout(Duration::from_secs(10), helper.recv()).await;
    assert!(matches!(msg, Ok(Some(HelperMsg::Lock { on: false, .. }))));
    // Every policy told the window everything again.
    let normal = Some(UiMsg::Tray {
        state: TrayState::Normal,
        teacher: String::new(),
    });
    let told = async { while ui.recv().await != normal {} };
    let told = tokio::time::timeout(Duration::from_secs(5), told).await;
    assert!(told.is_ok());
    let status = ok(&rpc, "status.get", json!({})).await;
    assert_eq!(
        (&status["locked"], &status["user"]),
        (&json!(false), &json!("Student"))
    );
    let kinds: Vec<String> = a.events().into_iter().map(|(k, _)| k).collect();
    let want = [
        "lesson_start",
        "policy",
        "lock",
        "policy",
        "unlock",
        "lesson_end",
    ];
    assert_eq!(kinds, want);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let keys = a.platform.keys.lock().unwrap().clone();
    assert_eq!((keys.first(), keys.last()), (Some(&false), Some(&false)));
    assert!(keys.contains(&true));
}

#[tokio::test]
async fn control_ends_after_ten_silent_seconds() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("Ali", &[Teacher]).await;
    let rpc = a.session(&t).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let mut helper = a.app.helper.attach();
    let mut ui = a.app.ui.attach();
    let began = std::time::Instant::now();
    ok(&rpc, "input.start", json!({"mode": "exclusive"})).await;
    // The student sees it even when nobody watches the screen.
    let tray = |state| {
        Some(UiMsg::Tray {
            state,
            teacher: "Ali".into(),
        })
    };
    assert_eq!(ui.recv().await, tray(TrayState::Control));
    let mode = |mode| Some(HelperMsg::InputMode { mode });
    assert_eq!(helper.recv().await, mode(InputMode::Exclusive));
    let end = tokio::time::timeout(Duration::from_secs(15), helper.recv());
    assert_eq!(end.await.unwrap(), mode(InputMode::None));
    assert!(began.elapsed() >= Duration::from_secs(10));
    assert_eq!(ui.recv().await, tray(TrayState::Lesson));
    let kinds: Vec<String> = a.events().into_iter().map(|(k, _)| k).collect();
    assert_eq!(kinds, ["lesson_start", "input_on", "input_off"]);
}

#[tokio::test]
async fn what_the_lock_would_cover() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("Ali", &[Teacher]).await;
    let rpc = a.session(&t).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let (mut ui, mut helper) = (a.app.ui.attach(), a.app.helper.attach());
    ok(&rpc, "lock.set", json!({"on": true})).await;

    let poll = json!({"poll_id": Uuid::new_v4(), "question": "?", "options": ["a", "b"],
        "duration_s": 30});
    assert_eq!(code(&rpc, "poll.start", poll).await, ErrCode::Conflict);
    ok(&rpc, "msg.show", json!({"text": "1", "duration_s": 10})).await;
    ok(&rpc, "msg.show", json!({"text": "2", "duration_s": 10})).await;
    ok(&rpc, "power", json!({"action": "shutdown", "delay_s": 30})).await;
    // The lock has no words, also when the computer goes off.
    assert!(matches!(
        helper.try_recv(),
        Ok(HelperMsg::Lock { on: true, .. })
    ));
    assert!(helper.try_recv().is_err());

    // Its time begins when it can be read.
    let mut shown = Vec::new();
    let mut messages = || {
        while let Ok(msg) = ui.try_recv() {
            match msg {
                UiMsg::Msg { text, .. } => shown.push(text),
                UiMsg::Notice { code, .. } => shown.push(code),
                _ => {}
            }
        }
        shown.clone()
    };
    assert_eq!(messages(), ["power_shutdown"]);
    ok(&rpc, "lock.set", json!({"on": false})).await;
    assert_eq!(messages()[1..], ["2"]);
}

#[tokio::test]
async fn sites_programs_and_the_sound() {
    let a = TestAgent::start(true, LONG).await;
    let id = Uuid::new_v4();
    let paint = json!({"id": id, "name": "Paint", "path": r"C:\Windows\mspaint.exe", "args": "/p"});
    a.put_policy(1, json!({"apps": {"launchers": [paint]}}))
        .await;
    let t = a.teacher("Ali", &[Teacher]).await;
    let rpc = a.session(&t).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let site = json!({"url": "https://a.uz"});
    assert_eq!(
        code(&rpc, "site.open", site.clone()).await,
        ErrCode::NotFound
    );
    let mut helper = a.app.helper.attach();
    let (pipe, mut orders) = a.app.files.attach();
    // The student UI does it and answers.
    let mut order = async |msg: &str| {
        let Some(ToUi::Msg(order)) = orders.recv().await else {
            panic!("an order expected");
        };
        let (UiMsg::Open { rid, .. } | UiMsg::Run { rid, .. }) = &order else {
            panic!("{order:?}");
        };
        let (ok, skipped, msg) = (msg.is_empty(), 0, msg.to_owned());
        pipe.answer(*rid, FromUi::Re { ok, msg, skipped });
        order
    };
    let (_, asked) = tokio::join!(ok(&rpc, "site.open", site), order(""));
    assert!(matches!(asked, UiMsg::Open { url, .. } if url == "https://a.uz"));
    let bad = json!({"url": r"C:\Windows\System32\calc.exe"});
    assert_eq!(code(&rpc, "site.open", bad).await, ErrCode::BadRequest);

    let unknown = json!({"launcher_id": Uuid::new_v4()});
    assert_eq!(code(&rpc, "app.run", unknown).await, ErrCode::NotFound);
    let paint = json!({ "launcher_id": id });
    let (_, asked) = tokio::join!(ok(&rpc, "app.run", paint.clone()), order(""));
    let UiMsg::Run { path, args, .. } = asked else {
        panic!("{asked:?}");
    };
    assert_eq!((&*path, &*args), (r"C:\Windows\mspaint.exe", "/p"));
    // It is not installed there, or Windows refuses to start it.
    let (refused, _) = tokio::join!(code(&rpc, "app.run", paint.clone()), order(NO_PROGRAM));
    assert_eq!(refused, ErrCode::NotFound);
    let (refused, _) = tokio::join!(code(&rpc, "app.run", paint), order("start"));
    assert_eq!(refused, ErrCode::Internal);

    for exe in [r"C:\a.exe", "calc"] {
        let bad = json!({ "exe": exe });
        assert_eq!(code(&rpc, "app.close", bad).await, ErrCode::BadRequest);
    }
    ok(&rpc, "app.close", json!({"exe": "Game.EXE"})).await;
    let exe = "game.exe".to_owned();
    assert_eq!(helper.recv().await, Some(HelperMsg::AppClose { exe }));

    for on in [true, true] {
        ok(&rpc, "sound.mute", json!({ "on": on })).await;
    }
    assert_eq!(helper.recv().await, Some(HelperMsg::SoundMute { on: true }));
    // An interrupted lesson does not leave a silent computer.
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    assert_eq!(
        helper.recv().await,
        Some(HelperMsg::SoundMute { on: false })
    );
    ok(&rpc, "sound.mute", json!({"on": true})).await;
    let mark = a.dir.join("state/muted");
    assert!(mark.exists());
    ok(&rpc, "sound.mute", json!({"on": false})).await;
    assert!(!mark.exists());

    // The computer was turned off without its sound: a new helper takes it and gives it back.
    for _ in 0..2 {
        helper.recv().await;
    }
    std::fs::write(&mark, "").unwrap();
    a.app.helper_ready();
    helper.recv().await;
    for on in [true, false] {
        assert_eq!(helper.recv().await, Some(HelperMsg::SoundMute { on }));
    }
    assert!(!mark.exists());
    drop(t);
    a.app.shutdown.send_replace(true);
}

#[tokio::test]
async fn one_answer_to_a_question() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("Ali", &[Teacher]).await;
    let rpc = a.session(&t).await;
    let id = Uuid::new_v4();
    let ask =
        |id: Uuid| json!({"poll_id": id, "question": "?", "options": ["a", "b"], "duration_s": 10});
    assert_eq!(code(&rpc, "poll.start", ask(id)).await, ErrCode::NotOwner);
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    assert_eq!(code(&rpc, "poll.start", ask(id)).await, ErrCode::NotFound);
    let mut ui = a.app.ui.attach();
    let mut events = a.app.events.subscribe();
    let mut bad = ask(id);
    bad["duration_s"] = json!(5);
    assert_eq!(code(&rpc, "poll.start", bad).await, ErrCode::BadRequest);
    ok(&rpc, "poll.start", ask(id)).await;
    assert!(matches!(ui.recv().await, Some(UiMsg::PollShow(p)) if p.poll_id == id));
    // A new student UI gets the question with the rest of the time.
    a.app.resend_ui_state();
    let again = std::iter::from_fn(|| ui.try_recv().ok()).last();
    assert!(matches!(again, Some(UiMsg::PollShow(p)) if p.duration_s < 10));

    let answer = |poll_id, option| a.app.poll_answer(PollAnswer { poll_id, option });
    answer(Uuid::new_v4(), 0);
    answer(id, 2);
    answer(id, 1);
    answer(id, 0);
    let mut got = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::PollAnswer(answer) = event {
            got.push(answer.option);
        }
    }
    assert_eq!(got, [1]);
    a.app.resend_ui_state();
    let mut rest = std::iter::from_fn(|| ui.try_recv().ok());
    assert!(!rest.any(|m| matches!(m, UiMsg::PollShow(_))));

    // The end of the lesson closes an open question.
    let id = Uuid::new_v4();
    ok(&rpc, "poll.start", ask(id)).await;
    ok(&rpc, "poll.stop", json!({"poll_id": Uuid::new_v4()})).await;
    assert!(matches!(ui.recv().await, Some(UiMsg::PollShow(_))));
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    assert_eq!(ui.recv().await, Some(UiMsg::PollStop { poll_id: id }));
    answer(id, 1);
    assert!(!matches!(events.try_recv(), Ok(Event::PollAnswer(_))));
    drop(t);
}

/// Waits up to `seconds` until the condition holds.
async fn eventually(seconds: u64, mut test: impl FnMut() -> bool) {
    let limit = Duration::from_secs(seconds);
    let wait = async {
        while !test() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(limit, wait).await.expect("too late");
}

#[tokio::test]
async fn reconnected_helper_learns_about_a_missed_unlock() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("Ali", &[Teacher]).await;
    let rpc = a.session(&t).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let first = a.app.helper.attach();
    ok(&rpc, "lock.set", json!({"on": true})).await;
    drop(first);
    ok(&rpc, "lock.set", json!({"on": false})).await;
    let mut second = a.app.helper.attach();
    a.app.helper_ready();
    let msg = second.try_recv();
    assert!(matches!(msg, Ok(HelperMsg::Lock { on: false, .. })));
}

#[tokio::test]
async fn lock_time_keys_are_retried_and_turned_off_at_the_end() {
    let a = TestAgent::start(true, LONG).await;
    let keys = || a.platform.keys.lock().unwrap().clone();
    eventually(2, || keys() == [false]).await;
    a.platform.key_failures.store(1, Ordering::SeqCst);
    a.app.focus_keys.send_replace(true);
    eventually(5, || keys() == [false, true, true]).await;
    // The agent stops during a lock.
    a.app.shutdown.send_replace(true);
    eventually(5, || a.task.is_finished()).await;
    assert_eq!(keys(), [false, true, true, false]);
}

#[tokio::test]
async fn taken_port_only_delays_the_network() {
    let a = TestAgent::start(true, LONG).await;
    // First the LAN port is taken, then the discovery port.
    for index in 0..2 {
        let taken = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = taken.local_addr().unwrap();
        let std::net::SocketAddr::V4(port) = addr else {
            unreachable!()
        };
        let mut cfg = a.app.cfg.clone();
        if index == 0 {
            cfg.lan_addr = port;
        } else {
            cfg.discovery_addr = port;
        }
        let loaded = linor_agent::state::load(&a.dir, now_ms()).unwrap();
        let db = linor_store::Db::open(&a.dir.join("second.sqlite")).unwrap();
        let platform = Arc::new(FakePlatform::default());
        let app = App::new(cfg, loaded, db, platform.clone());
        assert!(Agent::start(app.clone()).await.is_err());
        let task = tokio::spawn(Agent::run(app.clone()));
        eventually(2, || *platform.keys.lock().unwrap() == [false]).await;
        assert!(!task.is_finished());
        drop(taken);
        // The agent takes the port as soon as it is free.
        eventually(10, || std::net::UdpSocket::bind(addr).is_err()).await;
        app.shutdown.send_replace(true);
        eventually(5, || task.is_finished()).await;
    }
}

#[tokio::test]
async fn message_and_power() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("Ali", &[Teacher]).await;
    let rpc = a.session(&t).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let msg = json!({"text": "Salom", "duration_s": 5});
    assert_eq!(code(&rpc, "msg.show", msg.clone()).await, ErrCode::NotFound);
    let mut ui = a.app.ui.attach();
    ok(&rpc, "msg.show", msg).await;
    let want = UiMsg::Msg {
        text: "Salom".into(),
        duration_s: 5,
    };
    assert_eq!(ui.recv().await, Some(want));
    for bad in [
        json!({"text": ""}),
        json!({"text": "x", "duration_s": 601}),
        json!({}),
    ] {
        assert_eq!(code(&rpc, "msg.show", bad).await, ErrCode::BadRequest);
    }

    ok(&rpc, "power", json!({"action": "restart", "delay_s": 30})).await;
    assert!(
        matches!(ui.recv().await, Some(UiMsg::Notice { code, params })
        if code == "power_restart" && params["seconds"] == "30" && !params.contains_key("folder"))
    );
    ok(&rpc, "power", json!({"action": "logoff"})).await;
    // The platform gets a delayed logoff at once, because it must note the current session.
    ok(&rpc, "power", json!({"action": "logoff", "delay_s": 60})).await;
    let powers = a.platform.powers.lock().unwrap().clone();
    assert_eq!(
        powers,
        [
            (PowerAction::Restart, 30),
            (PowerAction::Logoff, 0),
            (PowerAction::Logoff, 60)
        ]
    );
    assert_eq!(
        code(&rpc, "power", json!({"action": "x"})).await,
        ErrCode::BadRequest
    );
    assert_eq!(code(&rpc, "nope", json!({})).await, ErrCode::Unsupported);
}

#[tokio::test]
async fn ten_bad_hellos_block_the_peer() {
    let a = TestAgent::start(true, LONG).await;
    let good = a.teacher("A", &[Teacher]).await;
    let mut bad = a.teacher("B", &[Teacher]).await;
    let valid = std::mem::replace(&mut bad.permit, good.permit.clone());
    for _ in 0..HELLO_FAIL_LIMIT {
        unauthorized(
            &a.hello(&bad, ALPN_SESSION).await.unwrap_err(),
            "holder_mismatch",
        );
    }
    // Even a valid permit does not help while the peer is blocked.
    bad.permit = valid;
    let e = a.hello(&bad, ALPN_SESSION).await.unwrap_err();
    unauthorized(&e, "blocked");
    a.session(&good).await;

    // The end of a permit is no attack: the new one works at once.
    let late = a.teacher_with("C", &[Teacher], &a.org, now_ms() - 3 * 86_400_000);
    let late = late.await;
    for _ in 0..HELLO_FAIL_LIMIT {
        let e = a.hello(&late, ALPN_SESSION).await.unwrap_err();
        unauthorized(&e, "expired");
    }
}

#[tokio::test]
async fn full_computer_has_a_place_for_an_administrator() {
    let a = TestAgent::start(true, LONG).await;
    let mut open = Vec::new();
    for i in 0..MAX_CONNECTIONS - CONNECTIONS_FOR_ADMIN {
        let t = a.teacher(&format!("T{i}"), &[Teacher]).await;
        open.push((a.session(&t).await, t));
    }
    let t = a.teacher("A", &[Teacher]).await;
    let e = a.hello(&t, ALPN_SESSION).await.unwrap_err();
    assert_eq!(e.remote_code(), Some(ErrCode::Busy));
    let boss = a.teacher("Boss", &[Admin]).await;
    a.session(&boss).await.close();
    open[0].0.close();
    // The place becomes free a moment later.
    for _ in 0..100 {
        match a.hello(&t, ALPN_SESSION).await {
            Ok(_) => return,
            Err(e) => assert_eq!(e.remote_code(), Some(ErrCode::Busy)),
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the place stays taken");
}

#[tokio::test]
async fn one_key_gives_up_its_oldest_connection() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[Teacher]).await;
    let mut open = Vec::new();
    for _ in 0..=MAX_CONNECTIONS_PER_KEY {
        open.push(a.session(&t).await);
    }
    tokio::time::timeout(Duration::from_secs(10), open[0].connection().closed())
        .await
        .expect("the oldest one ends");
    ok(&open[1], "status.get", json!({})).await;
    ok(open.last().unwrap(), "status.get", json!({})).await;
}

#[tokio::test]
async fn silent_connections_do_not_keep_a_teacher_out() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[Teacher]).await;
    let mut silent = Vec::new();
    for _ in 0..3 {
        silent.push(a.connect(&t, ALPN_SESSION).await.unwrap());
    }
    // Three silent ones are open, and a verified one is still accepted.
    let _session = a.session(&t).await;
    // One address may not hold more than a few of them.
    silent.push(a.connect(&t, ALPN_SESSION).await.unwrap());
    let fifth = a.connect(&t, ALPN_SESSION).await.unwrap();
    // Well before the end of the time for a hello.
    tokio::time::timeout(
        Duration::from_millis(HELLO_TIMEOUT_MS * 2 / 3),
        fifth.connection().closed(),
    )
    .await
    .expect("the connection must be closed at once");
}

#[tokio::test]
async fn discovery_reports_the_agent() {
    let a = TestAgent::start(false, LONG).await;
    let (client, mut rx) = DiscoveryClient::bind("127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    client
        .probe(&org_hash(&a.room.org_pk), &[a.discovery])
        .await
        .unwrap();
    let (here, _) = tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(here.agent_pk, a.app.agent_pk());
    assert_eq!(here.lan_port, a.addr.port());
    assert_eq!(
        (here.state, here.room_id),
        (AgentState::Pending, Some(a.room.room_id))
    );
}
