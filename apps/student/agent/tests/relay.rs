//! One computer passes the demonstration on to the others (6.6).
mod common;

use common::{claim, code, ok, wait_for, Teacher, TestAgent};
use linor_agent::demo::{DemoOut, DemoOutput};
use linor_core::consts::{ALPN_PEER, PERMIT_SKEW_MS};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::doc::{sign_doc, DocKind, GrantDoc, PermitDoc, Role, SignedDoc};
use linor_core::proto::{ErrCode, RelayStartData, UiMsg};
use linor_core::screen::Frame;
use linor_core::time::now_ms;
use linor_net::rpc::RpcClient;
use linor_net::tiles::{write_tile_frame, TileSender, TileStore};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::time::timeout;
use uuid::Uuid;

const HOUR: i64 = 3_600_000;

fn grant(a: &TestAgent, demo_id: Uuid, distributor: &Pk) -> GrantDoc {
    GrantDoc {
        demo_id,
        room_id: a.room.room_id,
        distributor_pk: distributor.clone(),
        not_after_ms: now_ms() + HOUR,
    }
}

fn signed(kind: DocKind, grant: &GrantDoc, t: &Teacher) -> SignedDoc {
    sign_doc(kind, grant, &t.key, Some(t.permit.clone())).unwrap()
}

async fn lesson(a: &TestAgent, t: &Teacher) -> RpcClient {
    let rpc = a.session(t).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    rpc
}

#[tokio::test(flavor = "multi_thread")]
async fn every_condition_of_the_grant() {
    let a = TestAgent::start(true, 60_000).await;
    let t = a.teacher("T", &[Role::Teacher]).await;
    let other = a.teacher("Other", &[Role::Teacher, Role::Admin]).await;
    let admin = a.teacher("Admin", &[Role::Admin]).await;
    // Plays the distributor.
    let peer = a.teacher("PC", &[Role::Teacher]).await;
    let (id, pk) = (Uuid::new_v4(), peer.key.public());
    let good = grant(&a, id, &pk);
    let hello = async |doc: SignedDoc| {
        let rpc = a.connect(&peer, ALPN_PEER).await.unwrap();
        let result = rpc.call::<Value>("hello", &json!({ "grant": doc })).await;
        result.map(|_| rpc).map_err(|e| match e.remote_code() {
            Some(ErrCode::Unauthorized) => e.to_string(),
            _ => panic!("{e}"),
        })
    };
    let reason = async |doc| hello(doc).await.unwrap_err();

    // Nobody has a lesson here yet.
    let doc = signed(DocKind::Grant, &good, &t);
    assert!(reason(doc.clone()).await.contains("not_owner"));
    let owner = lesson(&a, &t).await;

    let wrong = signed(DocKind::Template, &good, &t);
    assert!(reason(wrong).await.contains("bad_kind"));
    let wrong = signed(DocKind::Grant, &good, &admin);
    assert!(reason(wrong).await.contains("wrong_signer"));
    let wrong = signed(DocKind::Grant, &good, &other);
    assert!(reason(wrong).await.contains("not_owner"));
    let stranger = KeyPair::generate().unwrap().public();
    let wrong = signed(DocKind::Grant, &grant(&a, id, &stranger), &t);
    assert!(reason(wrong).await.contains("holder_mismatch"));
    let wrong = GrantDoc {
        room_id: Uuid::new_v4(),
        ..good.clone()
    };
    let wrong = signed(DocKind::Grant, &wrong, &t);
    assert!(reason(wrong).await.contains("room_denied"));
    let wrong = GrantDoc {
        // The clock may be a day wrong.
        not_after_ms: now_ms() - PERMIT_SKEW_MS - HOUR,
        ..good.clone()
    };
    let wrong = signed(DocKind::Grant, &wrong, &t);
    assert!(reason(wrong).await.contains("expired"));

    let rpc = hello(doc.clone()).await.unwrap();
    // Only the demonstration, nothing else of the teacher.
    let args = json!({ "on": true });
    assert_eq!(code(&rpc, "lock.set", args).await, ErrCode::Unsupported);
    let args = json!({"demo_id": id, "mode": "window", "w": 300, "h": 200});
    ok(&rpc, "demo.start", args.clone()).await;

    let other_one = json!({"demo_id": Uuid::new_v4(), "mode": "window", "w": 300, "h": 200});
    assert_eq!(
        code(&rpc, "demo.start", other_one).await,
        ErrCode::Forbidden
    );

    // The pictures must be those of the teacher.
    let status = ok(&owner, "status.get", json!({})).await;
    assert_eq!(status["demo"], json!(null), "nobody is there to see it");
    let _ui = a.app.ui.attach();
    let status = ok(&owner, "status.get", json!({})).await;
    assert_eq!(status["demo"], json!(id));
    let mut store = TileStore::default();
    paint(&mut store, 10);
    let mut sender = TileSender::default();
    let mut frame = sender.next_frame(&store).unwrap();
    for (key, shown) in [
        (None, false),
        (Some(&peer.key), false),
        (Some(&t.key), true),
    ] {
        if let Some(key) = key {
            frame.seal(key, id, sender.version());
        }
        let upload = rpc.upload("demo.frames", &json!({ "demo_id": id })).await;
        let mut send = upload.unwrap().into_stream();
        write_tile_frame(&mut send, &frame).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(picture(&a).is_some(), shown);
    }

    // A second distributor replaces the first one.
    let newer = hello(doc).await.unwrap();
    let closed = rpc.connection().closed();
    timeout(Duration::from_secs(5), closed).await.unwrap();
    ok(&newer, "demo.start", args.clone()).await;

    // Another teacher takes the lesson over: the distributor has lost its rights.
    let taker = a.session(&other).await;
    ok(&taker, "lesson.claim", claim(Uuid::new_v4(), true)).await;
    assert_eq!(code(&newer, "demo.start", args).await, ErrCode::NotOwner);

    // The permit of the owner is revoked: the grants end with it (V07SC-04).
    let permit: PermitDoc = other.permit.payload().unwrap();
    let list = json!({"serial": 1, "issued_ms": now_ms(), "revoked": [permit.serial]});
    let list = sign_doc(DocKind::Revocations, &list, &a.org, None).unwrap();
    ok(&owner, "revocations.put", json!({ "doc": list })).await;
    let doc = signed(DocKind::Grant, &good, &other);
    assert!(reason(doc).await.contains("revoked"));
}

fn paint(store: &mut TileStore, shade: u8) {
    let frame = Frame {
        w: 300,
        h: 200,
        bgra: vec![shade; 300 * 200 * 4],
    };
    store.update(&frame, (1, 1), i64::from(shade), 60).unwrap();
}

/// The picture that the student UI of this computer gets.
fn picture(a: &TestAgent) -> Option<Vec<Vec<u8>>> {
    let mut output = DemoOutput::default();
    let first = output.next(&a.app.demo)?;
    assert!(matches!(first, DemoOut::Msg(UiMsg::DemoStart { .. })));
    match output.next(&a.app.demo)? {
        DemoOut::Tiles(f) => Some(f.tiles.iter().map(|t| t.jpeg.to_vec()).collect()),
        DemoOut::Msg(_) => None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn three_computers_show_the_same_picture() {
    let a = TestAgent::start(true, 60_000).await;
    let b = a.neighbour(Vec::new()).await;
    let first = a.neighbour(vec![a.discovery, b.discovery]).await;
    let t = a.teacher("T", &[Role::Teacher]).await;
    let (_ra, _rb) = (lesson(&a, &t).await, lesson(&b, &t).await);
    let rpc = lesson(&first, &t).await;

    let id = Uuid::new_v4();
    let missing = KeyPair::generate().unwrap().public();
    let start = async |rpc: &RpcClient, from: &TestAgent, targets: Vec<Pk>| {
        let doc = signed(DocKind::Grant, &grant(&a, id, &from.app.agent_pk()), &t);
        let args = json!({"demo_id": id, "targets": targets, "grant": doc});
        let data = ok(rpc, "relay.start", args).await;
        serde_json::from_value::<RelayStartData>(data).unwrap()
    };
    let (pa, pb) = (a.app.agent_pk(), b.app.agent_pk());
    let targets = vec![pa.clone(), pb.clone(), missing.clone()];
    let result = start(&rpc, &first, targets).await;
    assert_eq!(result.connected, [pa.clone(), pb.clone()]);
    assert_eq!(result.failed, [missing]);

    // The teacher sends the stream to the distributor only.
    let show = async |rpc: &RpcClient| {
        let args = json!({"demo_id": id, "mode": "full", "w": 300, "h": 200});
        ok(rpc, "demo.start", args).await;
        let upload = rpc.upload("demo.frames", &json!({ "demo_id": id })).await;
        upload.unwrap().into_stream()
    };
    let mut send = show(&rpc).await;
    let (mut store, mut sender) = (TileStore::default(), TileSender::default());
    for shade in [50, 90, 130] {
        paint(&mut store, shade);
        let mut frame = sender.next_frame(&store).unwrap();
        frame.seal(&t.key, id, sender.version());
        write_tile_frame(&mut send, &frame).await.unwrap();
        let wanted: Vec<_> = frame.tiles.iter().map(|t| t.jpeg.to_vec()).collect();
        for pc in [&first, &a, &b] {
            wait_for("no picture", || picture(pc).as_ref() == Some(&wanted)).await;
        }
    }

    // The distributor is gone and the teacher chooses the next one.
    drop(send);
    drop(rpc);
    drop(first);
    let second = a.neighbour(vec![a.discovery, b.discovery]).await;
    let rpc = lesson(&second, &t).await;
    let result = start(&rpc, &second, vec![pa, pb]).await;
    assert_eq!(result.connected.len(), 2);
    let mut send = show(&rpc).await;
    sender.refresh();
    paint(&mut store, 200);
    let mut frame = sender.next_frame(&store).unwrap();
    frame.seal(&t.key, id, sender.version());
    write_tile_frame(&mut send, &frame).await.unwrap();
    let wanted: Vec<_> = frame.tiles.iter().map(|t| t.jpeg.to_vec()).collect();
    for pc in [&second, &a, &b] {
        wait_for("no picture", || picture(pc).as_ref() == Some(&wanted)).await;
    }

    // The end reaches every computer.
    ok(&rpc, "relay.stop", json!({ "demo_id": id })).await;
    for pc in [&a, &b] {
        wait_for("still shown", || picture(pc).is_none()).await;
    }
    assert!(picture(&second).is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_distributor_does_not_come_back() {
    let a = TestAgent::start(true, 60_000).await;
    let first = a.neighbour(vec![a.discovery]).await;
    let second = a.neighbour(vec![a.discovery]).await;
    let t = a.teacher("T", &[Role::Teacher]).await;
    let _ra = lesson(&a, &t).await;
    let id = Uuid::new_v4();
    let demo = json!({"demo_id": id, "mode": "full", "w": 300, "h": 200});
    let mut open = Vec::new();
    // The teacher has lost only its own connection to the first one, so nobody stops it.
    for pc in [&first, &second] {
        let rpc = lesson(pc, &t).await;
        let doc = signed(DocKind::Grant, &grant(&a, id, &pc.app.agent_pk()), &t);
        let args = json!({"demo_id": id, "targets": [a.app.agent_pk()], "grant": doc});
        let data = ok(&rpc, "relay.start", args).await;
        assert_eq!(data["connected"].as_array().unwrap().len(), 1);
        ok(&rpc, "demo.start", demo.clone()).await;
        open.push(rpc);
    }
    let starts = || {
        let mut output = DemoOutput::default();
        output.next(&a.app.demo).is_some()
    };
    wait_for("not started", starts).await;
    // Longer than the pause before the next attempt of the first one.
    tokio::time::sleep(Duration::from_secs(4)).await;
    ok(&open[0], "demo.stop", json!({ "demo_id": id })).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        starts(),
        "the first one has closed the window of the second"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_end_of_the_lesson_ends_the_distribution() {
    let a = TestAgent::start(true, 60_000).await;
    let d = a.neighbour(vec![a.discovery]).await;
    let t = a.teacher("T", &[Role::Teacher]).await;
    let (_ra, rpc) = (lesson(&a, &t).await, lesson(&d, &t).await);
    let id = Uuid::new_v4();
    let doc = signed(DocKind::Grant, &grant(&a, id, &d.app.agent_pk()), &t);
    let args = json!({"demo_id": id, "targets": [a.app.agent_pk()], "grant": doc});
    ok(&rpc, "relay.start", args).await;
    let args = json!({"demo_id": id, "mode": "full", "w": 300, "h": 200});
    ok(&rpc, "demo.start", args).await;
    let shown = || DemoOutput::default().next(&a.app.demo).is_some();
    wait_for("not started", shown).await;
    let lesson_id = d.app.inner().lesson.as_ref().unwrap().lesson_id;
    ok(&rpc, "lesson.release", json!({ "lesson_id": lesson_id })).await;
    wait_for("still shown", || !shown()).await;
}
