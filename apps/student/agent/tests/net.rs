//! The internet endpoint and its limits (6.2, 6.4).
mod common;

use common::{claim, code, ok, wait_for, TestAgent};
use linor_agent::conn::ConnCtx;
use linor_agent::ops::{Via, OPS};
use linor_core::consts::{ALPN_ADMIN, ALPN_PEER, ALPN_SESSION, ROOM_FILE};
use linor_core::crypto::KeyPair;
use linor_core::doc::Role::{Admin, Teacher};
use linor_core::doc::{sign_doc, DocKind, PermitDoc, RoomDoc, SignedDoc};
use linor_core::proto::{AgentState, ErrCode};
use linor_net::rpc::RpcError;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::sync::watch;
use uuid::Uuid;

const RELAY: &str = "https://relay.maktab.uz";
const OTHER: &str = "https://relay2.maktab.uz:8443";

#[tokio::test(flavor = "multi_thread")]
async fn room_put_accepts_only_this_room() {
    let a = TestAgent::start(true, 60_000).await;
    let t = a.teacher("Admin", &[Admin]).await;
    let rpc = a.admin(&t).await;
    let reject = async |doc: &SignedDoc| code(&rpc, "room.put", json!({ "doc": doc })).await;

    let stranger = KeyPair::generate().unwrap();
    let other_org = RoomDoc {
        org_pk: stranger.public(),
        ..a.room.clone()
    };
    let doc = sign_doc(DocKind::Room, &other_org, &stranger, None).unwrap();
    assert_eq!(reject(&doc).await, ErrCode::Forbidden);

    let other_room = RoomDoc {
        room_id: Uuid::new_v4(),
        ..a.room.clone()
    };
    let doc = sign_doc(DocKind::Room, &other_room, &a.org, None).unwrap();
    assert_eq!(reject(&doc).await, ErrCode::BadRequest);

    // The signature does not belong to this text.
    let mut doc = a.room_doc(RELAY);
    doc.sig = a.room_doc(OTHER).sig;
    assert_eq!(reject(&doc).await, ErrCode::BadRequest);

    let doc = sign_doc(DocKind::Membership, &a.room, &a.org, None).unwrap();
    assert_eq!(reject(&doc).await, ErrCode::BadRequest);

    let doc = a.room_doc("http://relay.maktab.uz");
    assert_eq!(reject(&doc).await, ErrCode::BadRequest);

    // An older document gets the newer one back.
    let mut newer = a.room.clone();
    newer.renew();
    let newer = sign_doc(DocKind::Room, &newer, &a.org, None).unwrap();
    ok(&rpc, "room.put", json!({ "doc": newer })).await;
    let args = json!({ "doc": a.room_doc(OTHER) });
    match rpc.call::<Value>("room.put", &args).await.unwrap_err() {
        RpcError::Remote { code, extra, .. } => {
            assert_eq!((code, &extra["doc"]), (ErrCode::Conflict, &json!(newer)));
        }
        e => panic!("{e}"),
    }

    assert_eq!(a.app.room().unwrap().relay_url, None);
    assert!(a.net.relays.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_room_document_moves_the_endpoint() {
    let a = TestAgent::start(true, 60_000).await;
    a.put_policy(1, json!({ "mode": "allow", "rules": [] }))
        .await;
    let first = a.start_net(RELAY).await;
    let t = a.teacher("T", &[Teacher]).await;
    let (rpc, hello) = a.hello_at(first, &t, ALPN_SESSION).await.unwrap();
    assert!(hello.caps.iter().any(|c| c == "net"));

    // The connection of the old endpoint ends and a new endpoint takes over.
    let admin = a.teacher("A", &[Admin]).await;
    let admin = a.admin(&admin).await;
    ok(&admin, "room.put", json!({ "doc": a.room_doc(OTHER) })).await;
    let moved = || a.net.relays.lock().unwrap().as_slice() == [RELAY, OTHER];
    wait_for("the endpoint did not move", moved).await;
    assert!(rpc.call::<Value>("status.get", &json!({})).await.is_err());
    let saved = std::fs::read(linor_agent::state::state_file(&a.dir, ROOM_FILE)).unwrap();
    let saved: SignedDoc = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved.verified_room().unwrap().relay_url.unwrap(), OTHER);

    // The same document again changes nothing, and none ends the endpoint.
    ok(&admin, "room.put", json!({ "doc": a.room_doc(OTHER) })).await;
    ok(&admin, "room.put", json!({ "doc": a.room_doc("") })).await;
    wait_for("still running", || !a.app.net_up.load(Ordering::Relaxed)).await;
    assert_eq!(a.net.relays.lock().unwrap().len(), 2);
    let (_, hello) = a.hello(&t, ALPN_SESSION).await.unwrap();
    assert!(!hello.caps.iter().any(|c| c == "net"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_endpoint_is_built_again() {
    let a = TestAgent::start(true, 60_000).await;
    a.net.failures.store(1, Ordering::SeqCst);
    a.start_net(RELAY).await;
    assert_eq!(a.net.relays.lock().unwrap().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn net_matrix_admin_protocol_is_not_offered() {
    let a = TestAgent::start(true, 60_000).await;
    let addr = a.start_net(RELAY).await;
    let t = a.teacher("A", &[Admin, Teacher]).await;
    for alpn in [ALPN_ADMIN, ALPN_PEER] {
        assert!(a.connect_to(addr, &t, alpn).await.is_err());
    }
    // The connection knows its way: what is only for the local network is refused (V07SC-01).
    let (rpc, _) = a.hello_at(addr, &t, ALPN_SESSION).await.unwrap();
    for op in ["template.put", "policy.put", "files.collect"] {
        assert_eq!(code(&rpc, op, json!({})).await, ErrCode::LanOnly, "{op}");
    }
}

/// The owner may give a permit only for the network of the school (H01-05).
#[tokio::test(flavor = "multi_thread")]
async fn a_permit_without_the_internet() {
    let a = TestAgent::start(true, 60_000).await;
    let addr = a.start_net(RELAY).await;
    // An endpoint of its own for each way: it remembers the addresses of the computer.
    let teacher = async || {
        let mut t = a.teacher("A", &[Teacher]).await;
        let mut permit: PermitDoc = t.permit.payload().unwrap();
        permit.net = false;
        t.permit = sign_doc(DocKind::Permit, &permit, &a.org, None).unwrap();
        t
    };
    let far = a.hello_at(addr, &teacher().await, ALPN_SESSION).await;
    assert!(far.is_err());
    a.hello(&teacher().await, ALPN_SESSION).await.unwrap();
}

/// What the internet may do, written here a second time on purpose: a change of the command
/// table has to be repeated by hand (6.4.1).
const NET: &[&str] = &[
    "hello",
    "status.get",
    "lesson.claim",
    "lesson.renew",
    "lesson.release",
    "lock.set",
    "msg.show",
    "power",
    "events.sub",
    "guard.lesson.apply",
    "guard.lesson.clear",
    "guard.now",
    "template.list",
    "log.pull",
    "screen.thumb",
    "screen.view",
    "demo.start",
    "demo.stop",
    "demo.frames",
    "audio.start",
    "audio.stop",
    "audio.frames",
    "relay.start",
    "relay.stop",
    "student.assign",
    "student.logout",
    "site.open",
    "app.run",
    "app.close",
    "sound.mute",
    "poll.start",
    "poll.stop",
    "input.start",
    "input.stop",
    "input.events",
    "policy.get",
    "roster.get",
    "revocations.get",
    "revocations.put",
];
const LAN_ONLY: &[&str] = &[
    "files.push",
    "files.collect",
    "template.put",
    "template.delete",
    "policy.put",
    "room.put",
    "org.transfer",
    "roster.put",
    "lists.put",
    "update.put",
    "wallpaper.set",
    "wallpaper.get",
];
/// Between two computers of a room.
const PEER_LAN_ONLY: &[&str] = &["hello", "demo.start", "demo.stop", "demo.frames"];
const ADMIN_LAN_ONLY: &[&str] = &[
    "hello",
    "membership.put",
    "agent.rename",
    "policy.put",
    "policy.get",
    "room.put",
    "update.put",
    "lists.put",
    "diag.get",
    "freeze.get",
    "freeze.set",
    "roster.put",
    "agent.unpair",
    "soft.list",
    "soft.put",
    "soft.run",
    "soft.jobs",
    "soft.cancel",
    "installs.get",
    "installs.answer",
];

/// What every teacher of the room may do during the lesson of another one, written here a second
/// time on purpose as well (V07SC-02). Everything else belongs to the owner of the lesson.
const WITHOUT_LESSON: &[&str] = &[
    "hello",
    "status.get",
    "lesson.claim",
    "events.sub",
    "guard.now",
    "template.put",
    "template.list",
    "template.delete",
    "log.pull",
    "revocations.get",
    "revocations.put",
    "policy.put",
    "policy.get",
    "roster.get",
    "room.put",
    "org.transfer",
    "roster.put",
    "lists.put",
    "update.put",
    "wallpaper.get",
];

fn caller(alpn: &'static [u8], via: Via) -> ConnCtx {
    ConnCtx {
        peer_pk: KeyPair::generate().unwrap().public(),
        holder_name: "T".into(),
        roles: vec![Teacher, Admin],
        serial: Uuid::new_v4(),
        via,
        alpn,
        not_after_ms: i64::MAX,
        demo_id: None,
        log_told: Default::default(),
        thumbs: Arc::new(watch::Sender::new(Uuid::nil())),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn another_teacher_cannot_act_on_the_lesson() {
    let a = TestAgent::start(true, 60_000).await;
    let t = a.teacher("Owner", &[Teacher]).await;
    let rpc = a.session(&t).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let other = caller(ALPN_SESSION, Via::Lan);
    let mut open: Vec<&str> = Vec::new();
    for op in OPS.iter().filter(|o| o.alpn == ALPN_SESSION) {
        match linor_agent::commands::check_caller(&a.app, &other, op.op) {
            Ok(()) => open.push(op.op),
            Err(e) => assert_eq!(e.code, ErrCode::NotOwner, "{}", op.op),
        }
    }
    open.sort_unstable();
    let mut expected = WITHOUT_LESSON.to_vec();
    expected.sort_unstable();
    assert_eq!(open, expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn net_matrix_every_command() {
    let a = TestAgent::start(true, 60_000).await;
    let ctx = |alpn| caller(alpn, Via::Net);
    let expected = NET.len() + LAN_ONLY.len() + ADMIN_LAN_ONLY.len() + PEER_LAN_ONLY.len();
    assert_eq!(OPS.len(), expected, "a command is missing in this test");
    let cases = [
        (ALPN_SESSION, NET, true),
        (ALPN_SESSION, LAN_ONLY, false),
        (ALPN_ADMIN, ADMIN_LAN_ONLY, false),
        (ALPN_PEER, PEER_LAN_ONLY, false),
    ];
    assert_eq!(a.app.state(), AgentState::Active);
    for (alpn, ops, allowed) in cases {
        for op in ops {
            assert!(OPS.iter().any(|o| o.alpn == alpn && o.op == *op), "{op}");
            let checked = linor_agent::commands::check_caller(&a.app, &ctx(alpn), op);
            let code = checked.err().map(|e| e.code);
            if allowed {
                // Nobody has claimed a lesson here, so the owner's commands go one check further.
                assert!(
                    matches!(code, None | Some(ErrCode::NotFound | ErrCode::NotOwner)),
                    "{op}: {code:?}"
                );
            } else {
                assert_eq!(code, Some(ErrCode::LanOnly), "{op}");
            }
        }
    }
}
