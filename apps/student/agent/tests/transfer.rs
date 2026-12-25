//! Another key of the organization after a theft (H01-04).
mod common;

use common::{code, ok, TestAgent};
use linor_agent::state::load;
use linor_core::consts::STATE_DIR;
use linor_core::crypto::KeyPair;
use linor_core::doc::Role::Teacher;
use linor_core::doc::{sign_doc, sign_transfer, DocKind, MembershipDoc, RoomDoc, SignedDoc};
use linor_core::proto::ErrCode;
use linor_core::time::now_ms;
use serde_json::json;
use std::sync::atomic::Ordering;
use std::time::Duration;

fn sign(room: &RoomDoc, key: &KeyPair, chain: Option<SignedDoc>) -> SignedDoc {
    sign_doc(DocKind::Room, room, key, chain).unwrap()
}

#[tokio::test]
async fn the_recovery_key_moves_the_computer_to_another_key() {
    let mut a = TestAgent::start(true, 120_000).await;
    let [new, recovery, thief] = [(); 3].map(|()| KeyPair::generate().unwrap());
    let t = a.teacher("Boss", &[Teacher]).await;
    let rpc = a.session(&t).await;
    a.put_policy(700, json!({})).await;

    let moved = |to: &KeyPair, by: &KeyPair| {
        let room = RoomDoc {
            org_pk: to.public(),
            ..a.room.clone()
        };
        let transfer = sign_transfer(&a.org, &to.public(), by).unwrap();
        sign(&room, to, Some(transfer))
    };
    let member = MembershipDoc {
        room_id: a.room.room_id,
        agent_pk: a.app.agent_pk(),
        pc_name: "PC-07".into(),
        approved_ms: now_ms(),
    };
    let member = sign_doc(DocKind::Membership, &member, &new, None).unwrap();
    let policy = json!({"serial": 1, "room_id": a.room.room_id, "issued_ms": now_ms()});
    let policy = sign_doc(DocKind::PolicyBase, &policy, &new, None).unwrap();
    let args = json!({"room": moved(&new, &recovery), "membership": member, "policy": policy});

    // The recovery key has to be known before the theft.
    assert_eq!(
        code(&rpc, "org.transfer", args.clone()).await,
        ErrCode::Forbidden
    );
    let known = RoomDoc {
        recovery_pk: Some(recovery.public()),
        issued_ms: 1,
        ..a.room.clone()
    };
    ok(&rpc, "room.put", json!({"doc": sign(&known, &a.org, None)})).await;
    // The thief has the key of the organization.
    for recovery_pk in [None, Some(thief.public())] {
        let room = RoomDoc {
            recovery_pk,
            issued_ms: 2,
            ..a.room.clone()
        };
        let doc = json!({"doc": sign(&room, &a.org, None)});
        assert_eq!(code(&rpc, "room.put", doc).await, ErrCode::Forbidden);
    }
    let own = json!({"room": moved(&thief, &thief), "membership": null, "policy": null});
    assert_eq!(code(&rpc, "org.transfer", own).await, ErrCode::Forbidden);
    // Documents of the old key do not come along.
    let mut mixed = args.clone();
    mixed["policy"] = serde_json::to_value(sign(&known, &a.org, None)).unwrap();
    assert_eq!(code(&rpc, "org.transfer", mixed).await, ErrCode::BadRequest);

    let state = a.dir.join(STATE_DIR);
    std::fs::write(state.join("roster.json"), "{}").unwrap();
    ok(&rpc, "org.transfer", args).await;
    tokio::time::timeout(Duration::from_secs(10), &mut a.task)
        .await
        .unwrap()
        .unwrap();
    assert!(a.app.update.restart.load(Ordering::SeqCst));
    // The next start: the computer stays approved, with the rules of the new key.
    let loaded = load(&a.dir, now_ms()).unwrap();
    assert_eq!(loaded.room.unwrap().org_pk, new.public());
    assert!(loaded.membership.is_some());
    assert_eq!(loaded.policy.unwrap().base.serial, 1);
    assert!(loaded.roster.is_none());
}
