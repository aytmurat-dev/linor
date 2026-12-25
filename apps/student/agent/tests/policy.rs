//! Base policy and revoked permits (2.2).
mod common;

use common::{code, ok, wait_for, Teacher, TestAgent};
use linor_agent::commands::dispatch;
use linor_agent::conn::ConnCtx;
use linor_agent::ops::Via;
use linor_agent::state::{load, state_file};
use linor_core::consts::{
    ALPN_SESSION, POLICY_BASE_FILE, POLICY_PREV_FILE, REVOKED_DOC_MAX, REVOKED_FILE,
    SERIAL_FIRST_MAX, SERIAL_JUMP_MAX,
};
use linor_core::crypto::KeyPair;
use linor_core::doc::Role::{Admin, Teacher as TeacherRole};
use linor_core::doc::{sign_doc, DocKind, PermitDoc, SignedDoc};
use linor_core::policy::base::POLICY_FORMAT;
use linor_core::policy::Action;
use linor_core::proto::ErrCode;
use linor_core::time::now_ms;
use linor_net::rpc::{RpcClient, RpcError};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::time::Duration;
use uuid::Uuid;

const LONG: u64 = 120_000;

fn payload(a: &TestAgent, serial: u64, block: &[&str]) -> Value {
    json!({
        "serial": serial, "room_id": a.room.room_id, "issued_ms": now_ms(),
        "guard": {"block": block}
    })
}

fn by_org(a: &TestAgent, payload: &Value) -> Value {
    json!({"doc": sign_doc(DocKind::PolicyBase, payload, &a.org, None).unwrap()})
}

fn by_admin(t: &Teacher, payload: &Value) -> Value {
    let doc = sign_doc(DocKind::PolicyBase, payload, &t.key, Some(t.permit.clone()));
    json!({"doc": doc.unwrap()})
}

fn revocations(key: &KeyPair, serial: u64, revoked: &[Uuid]) -> Value {
    let list = json!({"serial": serial, "issued_ms": now_ms(), "revoked": revoked});
    json!({"doc": sign_doc(DocKind::Revocations, &list, key, None).unwrap()})
}

async fn fails(rpc: &RpcClient, op: &str, args: Value) -> (ErrCode, String, Option<u64>) {
    match rpc.call::<Value>(op, &args).await {
        Err(RpcError::Remote { code, msg, extra }) => {
            let stored = extra.get("stored_serial").and_then(Value::as_u64);
            (code, msg, stored)
        }
        other => panic!("{op}: {other:?}"),
    }
}

fn serial_of(t: &Teacher) -> Uuid {
    t.permit.payload::<PermitDoc>().unwrap().serial
}

#[tokio::test]
async fn policy_is_accepted_stored_and_used() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[TeacherRole, Admin]).await;
    let admin = a.admin(&t).await;
    assert_eq!(
        ok(&admin, "policy.get", json!({})).await["doc"],
        Value::Null
    );
    assert!(a.app.guard.engine().is_none());

    let args = by_org(&a, &payload(&a, 5, &["wikipedia.org"]));
    let reply = ok(&admin, "policy.put", args.clone()).await;
    assert_eq!(reply, json!({"serial": 5}));
    assert_eq!(ok(&admin, "policy.get", json!({})).await, args);
    let engine = a.app.guard.engine().unwrap();
    assert_eq!(engine.decide("uz.wikipedia.org").action, Action::Block);
    let flushes = || a.platform.flushes.load(Ordering::SeqCst);
    wait_for("the DNS cache is not emptied", || flushes() == 1).await;
    let events = a.events();
    let event = &events.iter().find(|(kind, _)| kind == "policy").unwrap().1;
    assert_eq!((&event["serial"], &event["by"]), (&json!(5), &json!("A")));
    assert_eq!(event["permit"], json!(serial_of(&t)));

    // The same and an older document.
    let same = fails(&admin, "policy.put", args.clone()).await;
    assert_eq!((same.0, same.2), (ErrCode::Conflict, Some(5)));
    let old = by_org(&a, &payload(&a, 4, &[]));
    let old = fails(&admin, "policy.put", old).await;
    assert_eq!((old.0, old.2), (ErrCode::Conflict, Some(5)));

    // The organization key may jump; the new rules replace the old ones.
    ok(&admin, "policy.put", by_org(&a, &payload(&a, 50_000, &[]))).await;
    let engine = a.app.guard.engine().unwrap();
    assert_eq!(engine.decide("wikipedia.org").action, Action::Allow);

    let session = a.session(&t).await;
    let status = ok(&session, "status.get", json!({})).await;
    assert_eq!(status["guard"]["base_serial"], 50_000);
    // A teacher brings the signed document, but cannot sign one.
    let teacher = a.teacher("B", &[TeacherRole]).await;
    let forged = by_admin(&teacher, &payload(&a, 50_001, &[]));
    assert_eq!(
        code(&session, "policy.put", forged).await,
        ErrCode::Forbidden
    );
    let next = by_org(&a, &payload(&a, 50_001, &[]));
    ok(&session, "policy.put", next).await;
}

#[tokio::test]
async fn wrong_policies_change_nothing() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[TeacherRole, Admin]).await;
    let admin = a.admin(&t).await;
    let put = |args| fails(&admin, "policy.put", args);

    let good = payload(&a, 1, &[]);
    let kind = sign_doc(DocKind::Room, &good, &a.org, None).unwrap();
    assert_eq!(put(json!({"doc": kind})).await.0, ErrCode::BadRequest);
    let mut broken = by_org(&a, &good);
    broken["doc"]["payload_b64"] = json!("e30=");
    assert_eq!(put(broken).await.1, "bad_signature");
    let teacher = a.teacher("T", &[TeacherRole]).await;
    assert_eq!(put(by_admin(&teacher, &good)).await.0, ErrCode::Forbidden);
    let stranger = sign_doc(DocKind::PolicyBase, &good, &t.key, None).unwrap();
    assert_eq!(put(json!({"doc": stranger})).await.0, ErrCode::Forbidden);

    let mut bad = good.clone();
    bad["guard"]["upstream"] = json!(["x"]);
    let got = put(by_org(&a, &bad)).await;
    assert_eq!(
        (got.0, got.1.as_str()),
        (ErrCode::BadRequest, "guard.upstream")
    );
    let shape = json!({"serial": 1});
    assert_eq!(put(by_org(&a, &shape)).await.0, ErrCode::BadRequest);
    let mut room = good.clone();
    room["room_id"] = json!(Uuid::new_v4());
    let got = put(by_org(&a, &room)).await;
    assert_eq!((got.0, got.1.as_str()), (ErrCode::BadRequest, "room_id"));
    for serial in [0, linor_core::consts::SERIAL_MAX + 1] {
        let got = put(by_org(&a, &payload(&a, serial, &[]))).await;
        assert_eq!(got.0, ErrCode::BadRequest, "{serial}");
    }

    assert!(a.app.guard.engine().is_none());
    assert!(!state_file(&a.dir, POLICY_BASE_FILE).exists());
}

/// An old document of a deputy administrator who has left, brought by an honest application.
#[tokio::test]
async fn documents_of_a_revoked_permit_are_refused_everywhere() {
    let a = TestAgent::start(true, LONG).await;
    let mut gone = a.teacher("Gone", &[TeacherRole, Admin]).await;
    let boss = a.teacher("Boss", &[TeacherRole, Admin]).await;
    let sign = |kind, payload: &Value| {
        let doc = sign_doc(kind, payload, &gone.key, Some(gone.permit.clone()));
        json!({"doc": doc.unwrap()})
    };
    let member = json!({
        "room_id": a.room.room_id, "agent_pk": a.app.agent_pk(), "pc_name": "PC-09",
        "approved_ms": now_ms()
    });
    let roster = json!({"serial": 1, "issued_ms": now_ms(), "students": [], "seats": {}});
    let template = json!({
        "template_id": Uuid::new_v4(), "name": "T", "owner_pk": gone.key.public(), "layer": {}
    });
    let admin_docs = [
        ("policy.put", by_admin(&gone, &payload(&a, 1, &[]))),
        ("roster.put", sign(DocKind::Roster, &roster)),
        ("membership.put", sign(DocKind::Membership, &member)),
    ];
    let template = sign(DocKind::Template, &template);

    let admin = a.admin(&boss).await;
    let list = revocations(&a.org, 1, &[serial_of(&gone)]);
    ok(&a.session(&boss).await, "revocations.put", list).await;
    for (op, args) in admin_docs {
        let got = fails(&admin, op, args).await;
        assert_eq!(
            (got.0, got.1.as_str()),
            (ErrCode::Forbidden, "revoked"),
            "{op}"
        );
    }
    // The same person with a new permit; the template still carries the old one.
    let mut permit: PermitDoc = gone.permit.payload().unwrap();
    permit.serial = Uuid::new_v4();
    gone.permit = sign_doc(DocKind::Permit, &permit, &a.org, None).unwrap();
    let got = fails(&a.session(&gone).await, "template.put", template).await;
    assert_eq!((got.0, got.1.as_str()), (ErrCode::Forbidden, "revoked"));
    assert!(a.app.guard.engine().is_none() && a.app.roster.get().is_none());
}

#[tokio::test]
async fn deputy_admin_cannot_push_the_serial_away() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[Admin]).await;
    let admin = a.admin(&t).await;
    let put = |serial| {
        let args = by_admin(&t, &payload(&a, serial, &[]));
        let admin = &admin;
        async move { admin.call::<Value>("policy.put", &args).await }
    };
    let jump = |r: Result<Value, RpcError>| match r {
        Err(RpcError::Remote { code, msg, .. }) => {
            assert_eq!((code, msg.as_str()), (ErrCode::BadRequest, "serial_jump"));
        }
        r => panic!("{r:?}"),
    };
    jump(put(SERIAL_FIRST_MAX + 1).await);
    put(SERIAL_FIRST_MAX).await.unwrap();
    jump(put(SERIAL_FIRST_MAX + SERIAL_JUMP_MAX + 1).await);
    put(SERIAL_FIRST_MAX + SERIAL_JUMP_MAX).await.unwrap();
}

#[tokio::test]
async fn policy_survives_a_restart() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[Admin]).await;
    let admin = a.admin(&t).await;
    ok(&admin, "policy.put", by_admin(&t, &payload(&a, 3, &[]))).await;
    let again = load(&a.dir, now_ms()).unwrap();
    assert_eq!(again.policy.unwrap().base.serial, 3);

    // Signed long ago by an admin whose permit has expired since then.
    let old = now_ms() - 400 * 86_400_000;
    let deputy = a.teacher_with("B", &[Admin], &a.org, old + 1).await;
    let mut policy = payload(&a, 4, &[]);
    policy["issued_ms"] = json!(old);
    let doc = by_admin(&deputy, &policy)["doc"].clone();
    let path = state_file(&a.dir, POLICY_BASE_FILE);
    std::fs::write(&path, doc.to_string()).unwrap();
    assert_eq!(
        load(&a.dir, now_ms()).unwrap().policy.unwrap().base.serial,
        4
    );

    let foreign = KeyPair::generate().unwrap();
    let doc = sign_doc(DocKind::PolicyBase, &payload(&a, 9, &[]), &foreign, None).unwrap();
    std::fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
    assert!(load(&a.dir, now_ms()).unwrap().policy.is_none());
    assert!(!path.exists() && path.with_file_name("policy_base.json.bad").exists());

    // A policy of a later version waits for it, and the one before works on.
    let sign = |serial: u64, format: u32| {
        let mut policy = payload(&a, serial, &[]);
        policy["format"] = json!(format);
        policy["guard"]["mode"] = json!(if format > 1 { "new" } else { "blocklist" });
        sign_doc(DocKind::PolicyBase, &policy, &a.org, None).unwrap()
    };
    let write = |path: &std::path::Path, doc| {
        std::fs::write(path, serde_json::to_vec(&doc).unwrap()).unwrap();
    };
    write(&path, sign(9, POLICY_FORMAT + 1));
    write(&state_file(&a.dir, POLICY_PREV_FILE), sign(8, 1));
    let policy = load(&a.dir, now_ms()).unwrap().policy.unwrap();
    assert!(policy.base.serial == 8 && path.exists());
    let t = a.teacher("T", &[TeacherRole]).await;
    let args = json!({ "doc": sign(5, POLICY_FORMAT + 1) });
    let got = code(&a.session(&t).await, "policy.put", args).await;
    assert_eq!(got, ErrCode::Unsupported);
}

#[tokio::test]
async fn revocations_grow_and_are_handed_on() {
    let a = TestAgent::start(true, LONG).await;
    // The caller needs no administrator role.
    let t = a.teacher("A", &[TeacherRole]).await;
    let rpc = a.session(&t).await;
    let (x, y) = (Uuid::new_v4(), Uuid::new_v4());
    let empty = ok(&rpc, "revocations.get", json!({})).await;
    assert_eq!(empty, json!({"serial": 0, "doc": null}));

    let first = revocations(&a.org, 1, &[x]);
    let reply = ok(&rpc, "revocations.put", first.clone()).await;
    assert_eq!(reply, json!({"serial": 1}));
    let second = revocations(&a.org, 7, &[y]);
    ok(&rpc, "revocations.put", second.clone()).await;
    assert_eq!(a.app.revoked().revoked, [x, y]);
    let old = fails(&rpc, "revocations.put", first).await;
    assert_eq!((old.0, old.2), (ErrCode::Conflict, Some(7)));

    for (args, doc) in [
        (json!({}), &second["doc"]),
        (json!({"have": 6}), &second["doc"]),
        (json!({"have": 7}), &Value::Null),
        (json!({"have": 8}), &Value::Null),
    ] {
        let got = ok(&rpc, "revocations.get", args.clone()).await;
        assert_eq!((&got["serial"], &got["doc"]), (&json!(7), doc), "{args}");
    }
    let status = ok(&rpc, "status.get", json!({})).await;
    assert_eq!(status["revocations_serial"], 7);

    let loaded = load(&a.dir, now_ms()).unwrap().revocations;
    assert_eq!((loaded.serial, loaded.revoked), (7, vec![x, y]));
    // The computer moved to another organization.
    let path = state_file(&a.dir, REVOKED_FILE);
    let mut file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    file["org_pk"] = json!(KeyPair::generate().unwrap().public());
    std::fs::write(&path, file.to_string()).unwrap();
    let loaded = load(&a.dir, now_ms()).unwrap().revocations;
    assert_eq!((loaded.serial, loaded.revoked.len()), (0, 0));
}

#[tokio::test]
async fn wrong_revocations() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[TeacherRole, Admin]).await;
    let rpc = a.session(&t).await;
    let list = json!({"serial": 1, "issued_ms": 1, "revoked": []});
    let deputy = sign_doc(DocKind::Revocations, &list, &t.key, Some(t.permit.clone()));
    let deputy = json!({"doc": deputy.unwrap()});
    assert_eq!(
        code(&rpc, "revocations.put", deputy).await,
        ErrCode::Forbidden
    );
    let kind: SignedDoc = sign_doc(DocKind::PolicyBase, &list, &a.org, None).unwrap();
    let bad = code(&rpc, "revocations.put", json!({"doc": kind})).await;
    assert_eq!(bad, ErrCode::BadRequest);
    let many = vec![Uuid::nil(); REVOKED_DOC_MAX + 1];
    let bad = code(&rpc, "revocations.put", revocations(&a.org, 1, &many)).await;
    assert_eq!(bad, ErrCode::BadRequest);
    assert_eq!(a.app.revoked().serial, 0);
}

#[tokio::test]
async fn revocations_also_over_the_internet() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[TeacherRole]).await;
    let ctx = ConnCtx {
        peer_pk: t.key.public(),
        holder_name: "A".into(),
        roles: vec![TeacherRole],
        serial: serial_of(&t),
        via: Via::Net,
        alpn: ALPN_SESSION,
        not_after_ms: i64::MAX,
        demo_id: None,
        log_told: Default::default(),
        thumbs: std::sync::Arc::default(),
    };
    // The list is what cuts off a stolen application, wherever its owner is (H01-05).
    let list = revocations(&a.org, 1, &[]);
    dispatch(&a.app, &ctx, "revocations.put", list)
        .await
        .unwrap();
    assert_eq!(a.app.revoked().serial, 1);
}

#[tokio::test]
async fn revoked_permit_closes_its_connection() {
    let a = TestAgent::start(true, LONG).await;
    let (bad, good) = (
        a.teacher("Bad", &[TeacherRole]).await,
        a.teacher("Good", &[TeacherRole]).await,
    );
    let (bad_rpc, good_rpc) = (a.session(&bad).await, a.session(&good).await);
    let args = revocations(&a.org, 1, &[serial_of(&bad)]);
    ok(&good_rpc, "revocations.put", args).await;
    tokio::time::timeout(Duration::from_secs(2), bad_rpc.connection().closed())
        .await
        .expect("the connection must be closed");
    ok(&good_rpc, "status.get", json!({})).await;
    let e = a.hello(&bad, ALPN_SESSION).await.unwrap_err();
    assert_eq!(e.remote_code(), Some(ErrCode::Unauthorized));
}
