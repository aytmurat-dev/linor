//! The login of the student (7.3), with a fake student UI on the pipe.
mod common;

use common::{claim, code, ok, wait_for, TestAgent};
use linor_agent::lesson::EndReason;
use linor_agent::pipes::serve_ui;
use linor_core::consts::ALPN_SESSION;
use linor_core::crypto::hash_pin;
use linor_core::doc::Role::{Admin, Teacher};
use linor_core::doc::{sign_doc, DocKind};
use linor_core::proto::{ErrCode, StudentState, UiMsg};
use linor_core::time::now_ms;
use linor_net::frame::{read_json, write_json};
use linor_net::rpc::RpcClient;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::DuplexStream;
use tokio::time::timeout;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(5);

struct Room {
    a: TestAgent,
    /// Its endpoint carries `rpc`.
    teacher: common::Teacher,
    rpc: RpcClient,
    lesson: Uuid,
    ali: Uuid,
    /// Has no PIN.
    vali: Uuid,
}

impl Room {
    /// A user is logged on; the roster has two students and the lesson runs.
    async fn new(mode: &str, auto_logout_min: u16) -> Self {
        let a = TestAgent::start(true, 120_000).await;
        let login = json!({"mode": mode, "auto_logout_min": auto_logout_min});
        a.put_policy(1, json!({ "login": login })).await;
        let t = a.teacher("A", &[Teacher, Admin]).await;
        let (rpc, hello) = a.hello(&t, ALPN_SESSION).await.unwrap();
        assert!(hello.caps.iter().any(|c| c == "tools"));
        let room = Self {
            teacher: t,
            rpc,
            lesson: Uuid::new_v4(),
            ali: Uuid::new_v4(),
            vali: Uuid::new_v4(),
            a,
        };
        room.a.app.session_changed(Some(1));
        let (salt, hash) = hash_pin("1234").unwrap();
        let roster = json!({"serial": 1, "issued_ms": now_ms(), "seats": {}, "students": [
            {"id": room.ali, "name": "Ali", "class": "5-A", "pin": {"salt": salt, "hash": hash}},
            {"id": room.vali, "name": "Vali", "class": "5-B", "pin": null},
        ]});
        let doc = sign_doc(DocKind::Roster, &roster, &room.a.org, None).unwrap();
        ok(
            &room.a.admin(&room.teacher).await,
            "roster.put",
            json!({ "doc": doc }),
        )
        .await;
        ok(&room.rpc, "lesson.claim", claim(room.lesson, false)).await;
        room
    }

    async fn ui(&self) -> Ui {
        let (mut ours, theirs) = tokio::io::duplex(1 << 20);
        let app = self.a.app.clone();
        let rx = app.ui.attach();
        tokio::spawn(async move { serve_ui(&app, theirs, rx).await.map_err(|_| ()) });
        let ready = UiMsg::Ready { session_id: 1 };
        write_json(&mut ours, &ready).await.unwrap();
        Ui(ours)
    }

    async fn status(&self) -> Value {
        ok(&self.rpc, "status.get", json!({})).await["student"].clone()
    }

    async fn assign(&self, id: Uuid) {
        ok(&self.rpc, "student.assign", json!({ "student_id": id })).await;
    }

    fn keys_blocked(&self) -> bool {
        *self.a.app.focus_keys.borrow()
    }

    fn logins(&self) -> Vec<(String, String)> {
        let events = self.a.events().into_iter();
        events
            .filter(|(kind, _)| kind == "login" || kind == "logout")
            .map(|(kind, d)| {
                (
                    kind,
                    format!("{} {}", d["name"], d["mode"]).replace('"', ""),
                )
            })
            .collect()
    }
}

struct Ui(DuplexStream);

impl Ui {
    /// The next message about the login.
    async fn next(&mut self) -> UiMsg {
        loop {
            let msg = timeout(WAIT, read_json(&mut self.0))
                .await
                .unwrap()
                .unwrap();
            if !matches!(
                msg,
                UiMsg::Config(_)
                    | UiMsg::Tray { .. }
                    | UiMsg::Notice { .. }
                    | UiMsg::Hand { .. }
                    | UiMsg::Desktop { .. }
            ) {
                return msg;
            }
        }
    }

    async fn is_empty(&mut self) {
        assert_eq!(self.next().await, UiMsg::LoginState { student: None });
    }

    async fn shows(&mut self) {
        let UiMsg::LoginShow { classes, students } = self.next().await else {
            panic!("login.show expected");
        };
        assert_eq!(classes, ["5-A", "5-B"]);
        assert_eq!(students.len(), 2);
    }

    async fn has(&mut self, id: Uuid, name: &str, class: &str) {
        let student = Some(StudentState {
            id,
            name: name.into(),
            class: class.into(),
        });
        assert_eq!(self.next().await, UiMsg::LoginState { student });
    }

    async fn asks(&mut self, student_id: Uuid) {
        match self.next().await {
            UiMsg::LoginAssign { student_id: id, .. } => assert_eq!(id, student_id),
            other => panic!("{other:?}"),
        }
    }

    async fn confirm(&mut self, ok: bool) {
        write_json(&mut self.0, &UiMsg::LoginConfirm { ok })
            .await
            .unwrap();
    }

    async fn send_pin(&mut self, student_id: Uuid, pin: &str) -> Uuid {
        let rid = Uuid::new_v4();
        let msg = UiMsg::LoginTry {
            rid,
            student_id,
            pin: pin.into(),
        };
        write_json(&mut self.0, &msg).await.unwrap();
        rid
    }

    async fn refused(&mut self, student_id: Uuid, pin: &str) -> String {
        let sent = self.send_pin(student_id, pin).await;
        match self.next().await {
            UiMsg::Re { rid, ok, msg, .. } if rid == sent && !ok => msg,
            other => panic!("{other:?}"),
        }
    }
}

#[tokio::test]
async fn pin_login_and_its_lock() {
    let r = Room::new("pin", 0).await;
    let mut ui = r.ui().await;
    ui.is_empty().await;
    ui.shows().await;
    assert!(r.keys_blocked());
    assert_eq!(ui.refused(Uuid::new_v4(), "1234").await, "unknown_student");
    // The window learns only now that there is a PIN; this is not an attempt.
    assert_eq!(ui.refused(r.ali, "").await, "need_pin");
    for _ in 0..4 {
        assert_eq!(ui.refused(r.ali, "9999").await, "wrong_pin");
    }
    assert_eq!(ui.refused(r.ali, "9999").await, "locked");
    // Also the right PIN has to wait, a minute and not less.
    assert_eq!(ui.refused(r.ali, "1234").await, "locked");
    r.a.clock.advance(59_999);
    assert_eq!(ui.refused(r.ali, "1234").await, "locked");
    r.a.clock.advance(1);
    assert_eq!(ui.refused(r.ali, "9999").await, "wrong_pin");
    let rid = ui.send_pin(r.ali, "1234").await;
    ui.has(r.ali, "Ali", "5-A").await;
    let msg = String::new();
    assert_eq!(
        ui.next().await,
        UiMsg::Re {
            rid,
            ok: true,
            msg,
            count: 0,
            skipped: 0
        }
    );
    assert!(!r.keys_blocked());
    assert_eq!(r.status().await, json!({"id": r.ali, "name": "Ali"}));
    // The window is closed, so nobody else can come in.
    assert_eq!(ui.refused(r.vali, "").await, "closed");

    // Every event of the student has the identifier; the ones around it do not.
    r.a.app.db.log_event("dns_ok", Some("a.uz"), None);
    ok(&r.rpc, "student.logout", json!({})).await;
    ui.is_empty().await;
    ui.shows().await;
    assert_eq!(r.status().await, Value::Null);
    r.a.app.db.log_event("dns_ok", Some("b.uz"), None);
    r.a.app.db.flush().unwrap();
    let rows = r.a.app.db.events_after(0, 100).unwrap();
    let of = |kind: &str, host: Option<&str>| {
        let row = rows
            .iter()
            .find(|e| e.kind == kind && e.host.as_deref() == host);
        row.unwrap().student_id.clone()
    };
    let ali = Some(r.ali.to_string());
    assert_eq!(of("login", None), ali);
    assert_eq!(of("dns_ok", Some("a.uz")), ali);
    assert_eq!(of("logout", None), ali);
    assert_eq!(of("dns_ok", Some("b.uz")), None);
    assert_eq!(of("lesson_start", None), None);

    // A student without a PIN; a UI that was ended and started again knows the student.
    r.a.app.login_try(r.vali, "").unwrap();
    let mut ui = r.ui().await;
    ui.has(r.vali, "Vali", "5-B").await;
    // The next user of Windows begins without a student.
    r.a.app.session_changed(None);
    ui.is_empty().await;
    assert!(!r.keys_blocked());
    r.a.app.session_changed(Some(2));
    ui.shows().await;
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let expected = [
        pair("login", "Ali pin"),
        pair("logout", "Ali pin"),
        pair("login", "Vali pin"),
        pair("logout", "Vali pin"),
    ];
    assert_eq!(r.logins(), expected);
}

#[tokio::test]
async fn the_next_class_does_not_get_the_student() {
    let r = Room::new("pin", 0).await;
    let here = || r.a.app.inner().login.student().map(|s| s.id);
    let claim = |id| {
        ok(
            &r.rpc,
            "lesson.claim",
            json!({"lesson_id": id, "force": false}),
        )
    };
    let release = |id| ok(&r.rpc, "lesson.release", json!({"lesson_id": id}));
    r.a.app.session_changed(Some(1));
    r.a.app.login_try(r.vali, "").unwrap();
    release(r.lesson).await;
    assert_eq!(here(), None);
    // Who logs in before the lesson stays.
    r.a.app.login_try(r.vali, "").unwrap();
    let second = Uuid::new_v4();
    claim(second).await;
    assert_eq!(here(), Some(r.vali));

    // The teacher is gone without a word, and the same lesson comes back.
    let expire = || {
        let mut inner = r.a.app.inner();
        r.a.app.end_lesson(&mut inner, EndReason::Expired);
    };
    expire();
    claim(second).await;
    assert_eq!(here(), Some(r.vali));
    expire();
    claim(Uuid::new_v4()).await;
    assert_eq!(here(), None);
}

#[tokio::test]
async fn pins_of_many_students_cannot_be_tried() {
    let r = Room::new("pin", 0).await;
    let (salt, hash) = hash_pin("1234").unwrap();
    let ids: Vec<Uuid> = (0..12).map(|_| Uuid::new_v4()).collect();
    let students: Vec<Value> = ids
        .iter()
        .map(|id| json!({"id": id, "name": "N", "class": "5-A", "pin": {"salt": salt, "hash": hash}}))
        .collect();
    let roster = json!({"serial": 2, "issued_ms": now_ms(), "seats": {}, "students": students});
    let doc = sign_doc(DocKind::Roster, &roster, &r.a.org, None).unwrap();
    let admin = r.a.admin(&r.teacher).await;
    ok(&admin, "roster.put", json!({ "doc": doc })).await;
    let enter = |n: usize, pin: &str| r.a.app.login_try(ids[n], pin).map_err(|e| e.code);
    for n in 0..10 {
        assert_eq!(enter(n, "9999"), Err("wrong_pin"));
    }
    assert_eq!(enter(10, "1234"), Err("locked"));
    r.a.clock.advance(60_000);
    assert_eq!(enter(10, "9999"), Err("wrong_pin"));
    // The wait grows.
    r.a.clock.advance(60_000);
    assert_eq!(enter(11, "1234"), Err("locked"));
    r.a.clock.advance(60_000);
    assert_eq!(enter(11, "1234"), Ok(()));
    let events = r.a.events();
    let failed = events.iter().filter(|(kind, _)| kind == "login_fail");
    assert_eq!(failed.count(), 11);
}

#[tokio::test]
async fn the_window_shows_the_class_of_the_lesson() {
    let r = Room::new("pin", 0).await;
    let mut ui = r.ui().await;
    ui.is_empty().await;
    ui.shows().await;
    let with_class = json!({"lesson_id": Uuid::new_v4(), "class": "5-A"});
    ok(&r.rpc, "lesson.claim", with_class).await;
    let UiMsg::LoginShow { classes, students } = ui.next().await else {
        panic!("login.show expected");
    };
    assert_eq!((classes, students.len()), (vec!["5-A".to_owned()], 1));
    assert_eq!(students[0].id, r.ali);
    assert_eq!(ui.refused(r.vali, "").await, "unknown_student");
    // Nobody of this class is known: the window must not cover the screen for ever.
    let strange = json!({"lesson_id": Uuid::new_v4(), "class": "9-Z"});
    ok(&r.rpc, "lesson.claim", strange).await;
    // The lesson before it ends first.
    ui.shows().await;
    ui.is_empty().await;
    assert!(!r.keys_blocked());
}

#[tokio::test]
async fn assigned_student_answers() {
    let r = Room::new("seat", 0).await;
    let mut ui = r.ui().await;
    ui.is_empty().await;
    let unknown = json!({"student_id": Uuid::new_v4()});
    assert_eq!(
        code(&r.rpc, "student.assign", unknown).await,
        ErrCode::NotFound
    );

    r.assign(r.ali).await;
    ui.asks(r.ali).await;
    // The question comes again to a new UI, and nobody is logged in before the answer.
    let mut ui = r.ui().await;
    ui.is_empty().await;
    ui.asks(r.ali).await;
    assert_eq!(r.status().await, Value::Null);
    ui.confirm(true).await;
    ui.has(r.ali, "Ali", "5-A").await;

    // "No" to another one empties the computer and opens the login window.
    r.assign(r.vali).await;
    ui.asks(r.vali).await;
    ui.confirm(false).await;
    ui.is_empty().await;
    ui.shows().await;
    assert!(r.keys_blocked());
    assert_eq!(r.status().await, Value::Null);
    // The teacher assigns while the window is open.
    r.assign(r.vali).await;
    ui.is_empty().await;
    ui.asks(r.vali).await;
    assert!(!r.keys_blocked());
    ui.confirm(true).await;
    ui.has(r.vali, "Vali", "5-B").await;

    // The lesson ends, and with it the login.
    ok(&r.rpc, "lesson.release", json!({"lesson_id": r.lesson})).await;
    ui.is_empty().await;
    assert_eq!(r.status().await, Value::Null);
    assert!(!r.keys_blocked());
    assert_eq!(
        code(&r.rpc, "student.assign", json!({"student_id": r.ali})).await,
        ErrCode::NotOwner
    );
}

#[tokio::test]
async fn a_long_pause_ends_the_login() {
    let r = Room::new("off", 5).await;
    let mut ui = r.ui().await;
    ui.is_empty().await;
    r.assign(r.ali).await;
    ui.asks(r.ali).await;
    ui.confirm(true).await;
    ui.has(r.ali, "Ali", "5-A").await;
    // Two minutes have passed when the helper reports a pause.
    r.a.app.idle_changed(true);
    r.a.clock.advance(3 * 60_000 - 1);
    r.a.app.tick();
    assert_ne!(r.status().await, Value::Null);
    r.a.app.idle_changed(false);
    r.a.clock.advance(60_000);
    r.a.app.tick();
    assert_ne!(r.status().await, Value::Null);
    r.a.app.idle_changed(true);
    r.a.clock.advance(3 * 60_000);
    r.a.app.tick();
    // The mode is off: no login window follows.
    ui.is_empty().await;
    assert_eq!(r.status().await, Value::Null);
    assert!(!r.keys_blocked());
}

#[tokio::test]
async fn the_window_follows_the_policy() {
    let r = Room::new("off", 0).await;
    let mut ui = r.ui().await;
    ui.is_empty().await;
    r.a.put_policy(2, json!({"login": {"mode": "pin"}})).await;
    ui.shows().await;
    r.a.put_policy(3, json!({"login": {"mode": "off"}})).await;
    ui.is_empty().await;
    wait_for("the keys stay blocked", || !r.keys_blocked()).await;
}

#[tokio::test]
async fn a_restarted_agent_knows_the_student() {
    let r = Room::new("pin", 0).await;
    r.a.app.login_try(r.vali, "").unwrap();
    // The state of a fresh start in the same session of Windows.
    let restart = |session| {
        r.a.app.inner().login = linor_agent::login::Login::default();
        r.a.app.session_changed(Some(session));
        r.a.app.inner().login.student().map(|s| s.id)
    };
    assert_eq!(restart(1), Some(r.vali));
    assert_eq!(restart(2), None);
    assert_eq!(restart(1), Some(r.vali));
    // The same session number after a restart of Windows.
    *r.a.platform.boot.lock().unwrap() = "second".into();
    assert_eq!(restart(1), None);
    *r.a.platform.boot.lock().unwrap() = "first".into();
    let student = |s: &(String, String)| s.1.clone();
    let logins: Vec<_> = r.logins().iter().map(student).collect();
    assert_eq!(logins, ["Vali pin"]);
    // The next lesson is for another class.
    let next = json!({"lesson_id": Uuid::new_v4(), "force": false});
    r.a.app.inner().lesson = None;
    ok(&r.rpc, "lesson.claim", next).await;
    assert_eq!(r.a.app.inner().login.student(), None);
}

#[tokio::test]
async fn the_next_lesson_of_the_same_teacher_does_not_keep_the_student() {
    // The release of the first lesson has not arrived.
    let r = Room::new("pin", 0).await;
    r.a.app.login_try(r.vali, "").unwrap();
    ok(&r.rpc, "lesson.claim", claim(r.lesson, false)).await;
    assert!(r.a.app.inner().login.student().is_some());
    ok(&r.rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    assert_eq!(r.a.app.inner().login.student(), None);
}
