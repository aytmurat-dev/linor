//! The list of students and their login with a simulated student UI (7.1.9, 7.3.9).
mod common;

use common::{claim, code, next, ok, quiet, ui_until, TestAgent};
use linor_agent::state::load;
use linor_core::crypto::KeyPair;
use linor_core::doc::{sign_doc, DocKind, Role, SignedDoc};
use linor_core::proto::{ErrCode, UiMsg};
use linor_core::time::now_ms;
use linor_core::tools::{PinHash, PIN_PAUSE_MS, PIN_TRIES};
use linor_net::frame::write_json;
use linor_net::rpc::RpcClient;
use serde_json::{json, Value};
use tokio::io::DuplexStream;
use uuid::Uuid;

const ALI: Uuid = Uuid::from_u128(1);
const VALI: Uuid = Uuid::from_u128(2);

fn roster_by(org: &KeyPair, serial: u64) -> SignedDoc {
    let payload = json!({"serial": serial, "issued_ms": now_ms(), "students": [
        {"id": ALI, "name": "Ali", "class": "5-A", "pin": PinHash::new("1234").unwrap()},
        {"id": VALI, "name": "Vali", "class": "5-B", "pin": null},
    ]});
    sign_doc(DocKind::Roster, &payload, org, None).unwrap()
}

async fn put_roster(a: &TestAgent) {
    let t = a.teacher("Admin", &[Role::Admin]).await;
    let args = json!({"doc": roster_by(&a.org, 1)});
    ok(&a.admin(&t).await, "roster.put", args).await;
}

/// An agent with the list, a login mode and a running lesson.
async fn lesson(mode: &str) -> (TestAgent, RpcClient, Uuid) {
    let a = TestAgent::start(true, 60_000).await;
    a.put_policy(1, json!({"login": {"mode": mode, "auto_logout_min": 5}}))
        .await;
    put_roster(&a).await;
    let t = a.teacher("T", &[Role::Teacher]).await;
    let rpc = a.session(&t).await;
    let id = Uuid::new_v4();
    ok(&rpc, "lesson.claim", claim(id, false)).await;
    (a, rpc, id)
}

fn state(message: &UiMsg) -> Option<Option<Uuid>> {
    match message {
        UiMsg::LoginState { student } => Some(student.as_ref().map(|s| s.id)),
        _ => None,
    }
}

fn shown(message: &UiMsg) -> Option<usize> {
    match message {
        UiMsg::LoginShow { students, .. } => Some(students.len()),
        _ => None,
    }
}

fn asked(message: &UiMsg) -> Option<Uuid> {
    match message {
        UiMsg::LoginAssign { student_id, .. } => Some(*student_id),
        _ => None,
    }
}

async fn attempt(ui: &mut DuplexStream, student_id: Uuid, pin: &str) -> Result<(), String> {
    let rid = Uuid::new_v4();
    let pin = pin.into();
    let message = UiMsg::LoginTry {
        rid,
        student_id,
        pin,
    };
    write_json(ui, &message).await.unwrap();
    let answer = |m: &UiMsg| match m {
        UiMsg::Re {
            rid: r, ok, msg, ..
        } if *r == rid => Some((*ok, msg.clone())),
        _ => None,
    };
    let (ok, msg) = ui_until(ui, answer).await;
    if ok {
        Ok(())
    } else {
        Err(msg)
    }
}

async fn confirm(ui: &mut DuplexStream, ok: bool) {
    let message = UiMsg::LoginConfirm { ok };
    write_json(ui, &message).await.unwrap();
}

async fn status(rpc: &RpcClient) -> Value {
    ok(rpc, "status.get", json!({})).await["student"].clone()
}

#[tokio::test]
async fn list_of_students_is_checked_and_stored() {
    let a = TestAgent::start(true, 60_000).await;
    let t = a.teacher("Admin", &[Role::Admin]).await;
    let rpc = a.admin(&t).await;
    let put = |doc: SignedDoc| json!({ "doc": doc });
    let other = KeyPair::generate().unwrap();
    let bad = code(&rpc, "roster.put", put(roster_by(&other, 1))).await;
    assert_eq!(bad, ErrCode::Forbidden);
    let policy = sign_doc(DocKind::PolicyBase, &json!({}), &a.org, None).unwrap();
    assert_eq!(
        code(&rpc, "roster.put", put(policy)).await,
        ErrCode::BadRequest
    );
    let mut changed = roster_by(&a.org, 1);
    changed.payload_b64 = roster_by(&a.org, 2).payload_b64;
    assert_eq!(
        code(&rpc, "roster.put", put(changed)).await,
        ErrCode::BadRequest
    );
    let many: Vec<_> = (0..2001)
        .map(|i| json!({"id": Uuid::from_u128(i), "name": "A", "class": "1", "pin": null}))
        .collect();
    let many = json!({"serial": 1, "issued_ms": now_ms(), "students": many});
    let many = sign_doc(DocKind::Roster, &many, &a.org, None).unwrap();
    assert_eq!(code(&rpc, "roster.put", put(many)).await, ErrCode::TooLarge);
    assert!(a.app.roster.get().is_none());

    let reply = ok(&rpc, "roster.put", put(roster_by(&a.org, 4))).await;
    assert_eq!(reply["serial"], 4);
    let old = put(roster_by(&a.org, 4));
    let old = code(&rpc, "roster.put", old).await;
    assert_eq!(old, ErrCode::Conflict);
    let stored = load(&a.dir, now_ms()).unwrap().roster.unwrap();
    assert_eq!((stored.serial, stored.students.len()), (4, 2));
}

#[tokio::test]
async fn pin_opens_the_computer() {
    let (a, rpc, _) = lesson("pin").await;
    let mut ui = a.ui().await;
    assert_eq!(ui_until(&mut ui, state).await, None);
    assert_eq!(ui_until(&mut ui, shown).await, 2);
    assert!(*a.app.focus_keys.borrow());

    assert_eq!(
        attempt(&mut ui, Uuid::nil(), "1234").await,
        Err("wrong_pin".into())
    );
    for _ in 1..PIN_TRIES {
        assert_eq!(attempt(&mut ui, ALI, "0000").await, Err("wrong_pin".into()));
    }
    assert_eq!(attempt(&mut ui, ALI, "0000").await, Err("locked".into()));
    assert_eq!(attempt(&mut ui, ALI, "1234").await, Err("locked".into()));
    a.clock.advance(PIN_PAUSE_MS);
    assert_eq!(status(&rpc).await, Value::Null);
    assert_eq!(attempt(&mut ui, ALI, "1234").await, Ok(()));
    assert_eq!(status(&rpc).await, json!({"id": ALI, "name": "Ali"}));
    assert!(!*a.app.focus_keys.borrow());
    // There is no window any more, so nothing can be tried.
    assert_eq!(attempt(&mut ui, VALI, "").await, Err("wrong_pin".into()));

    // The student leaves with the menu; another one has no PIN.
    confirm(&mut ui, false).await;
    assert_eq!(ui_until(&mut ui, state).await, None);
    assert_eq!(ui_until(&mut ui, shown).await, 2);
    assert_eq!(attempt(&mut ui, VALI, "").await, Ok(()));

    let mut events = a.events();
    events.retain(|(kind, _)| kind.starts_with("log"));
    let kinds: Vec<_> = events.iter().map(|(kind, _)| kind.as_str()).collect();
    assert_eq!(kinds, ["login", "logout", "login"]);
    assert_eq!(
        events[0].1,
        json!({"student_id": ALI, "name": "Ali", "mode": "pin"})
    );
}

#[tokio::test]
async fn events_carry_the_student() {
    let (a, rpc, id) = lesson("seat").await;
    let mut ui = a.ui().await;
    ok(&rpc, "student.assign", json!({"student_id": ALI})).await;
    assert_eq!(ui_until(&mut ui, asked).await, ALI);
    confirm(&mut ui, true).await;
    assert_eq!(ui_until(&mut ui, state).await, Some(ALI));
    ok(&rpc, "lock.set", json!({"on": true})).await;
    ok(&rpc, "lesson.release", json!({"lesson_id": id})).await;
    a.app.db.flush().unwrap();
    let rows = a.app.db.events_after(0, 100).unwrap();
    let of = |kind: &str| {
        let row = rows.iter().find(|r| r.kind == kind).unwrap();
        row.student_id.clone()
    };
    assert_eq!(of("lesson_start"), None);
    let ali = Some(ALI.to_string());
    for kind in ["login", "lock", "logout"] {
        assert_eq!(of(kind), ali, "{kind}");
    }
    assert_eq!(of("lesson_end"), None);
}

#[tokio::test]
async fn a_refused_seat_asks_for_the_name() {
    let (a, rpc, _) = lesson("seat").await;
    let unknown = json!({"student_id": Uuid::nil()});
    assert_eq!(
        code(&rpc, "student.assign", unknown).await,
        ErrCode::NotFound
    );
    let ali = json!({"student_id": ALI});
    // Nobody can be asked yet.
    assert_eq!(
        code(&rpc, "student.assign", ali.clone()).await,
        ErrCode::NotFound
    );
    let mut ui = a.ui().await;
    ok(&rpc, "student.assign", ali).await;
    assert_eq!(ui_until(&mut ui, asked).await, ALI);
    assert_eq!(status(&rpc).await, Value::Null);
    // A new UI gets the question again.
    let mut ui = a.ui().await;
    assert_eq!(ui_until(&mut ui, asked).await, ALI);
    confirm(&mut ui, false).await;
    assert_eq!(ui_until(&mut ui, shown).await, 2);
    assert_eq!(attempt(&mut ui, VALI, "").await, Ok(()));
    assert_eq!(status(&rpc).await["name"], "Vali");
}

#[tokio::test]
async fn every_way_out() {
    // At the end of the lesson a seat is free again and nobody is asked.
    let (a, rpc, id) = lesson("seat").await;
    let mut ui = a.ui().await;
    let sit = |rpc: RpcClient| async move {
        ok(&rpc, "student.assign", json!({"student_id": ALI})).await;
    };
    let signed_in = async |ui: &mut DuplexStream| {
        ui_until(ui, asked).await;
        confirm(ui, true).await;
        assert_eq!(ui_until(ui, |m| state(m).flatten()).await, ALI);
    };
    sit(rpc.clone()).await;
    signed_in(&mut ui).await;
    // The teacher.
    ok(&rpc, "student.logout", json!({})).await;
    assert_eq!(ui_until(&mut ui, state).await, None);
    assert_eq!(status(&rpc).await, Value::Null);
    // Nobody at the computer.
    sit(rpc.clone()).await;
    signed_in(&mut ui).await;
    a.app.idle_changed(true);
    a.clock.advance(2 * 60_000);
    a.app.tick();
    assert!(!status(&rpc).await.is_null());
    a.clock.advance(60_000);
    a.app.tick();
    assert_eq!(status(&rpc).await, Value::Null);
    a.app.idle_changed(false);
    // Another user of Windows.
    sit(rpc.clone()).await;
    signed_in(&mut ui).await;
    a.app.session_seen(Some(1));
    assert!(!status(&rpc).await.is_null());
    a.app.session_seen(None);
    assert_eq!(status(&rpc).await, Value::Null);
    a.app.session_seen(Some(1));
    // The end of the lesson.
    sit(rpc.clone()).await;
    signed_in(&mut ui).await;
    ok(&rpc, "lesson.release", json!({"lesson_id": id})).await;
    assert_eq!(status(&rpc).await, Value::Null);
    assert!(!*a.app.focus_keys.borrow());
}

#[tokio::test]
async fn no_window_without_a_list_or_a_mode() {
    let a = TestAgent::start(true, 60_000).await;
    a.put_policy(1, json!({"login": {"mode": "pin"}})).await;
    let mut ui = a.ui().await;
    ui_until(&mut ui, state).await;
    quiet(&mut ui).await;
    // The list arrives later.
    put_roster(&a).await;
    assert_eq!(ui_until(&mut ui, shown).await, 2);
    // The administrator turns the login off.
    a.put_policy(2, json!({"login": {"mode": "off"}})).await;
    a.app.tick();
    assert_eq!(ui_until(&mut ui, state).await, None);
    assert!(!*a.app.focus_keys.borrow());
    a.app.tick();
    let rest = tokio::time::timeout(
        std::time::Duration::from_millis(300),
        next::<UiMsg>(&mut ui),
    );
    assert!(rest.await.is_err());
}
