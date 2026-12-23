//! The roster of the students (7.1.7).
mod common;

use common::{code, ok, Teacher, TestAgent};
use linor_agent::state::{load, state_file};
use linor_core::consts::{ROSTER_FILE, ROSTER_MAX, SERIAL_FIRST_MAX};
use linor_core::crypto::{hash_pin, KeyPair};
use linor_core::doc::Role::{Admin, Teacher as TeacherRole};
use linor_core::doc::{sign_doc, DocKind, SignedDoc};
use linor_core::proto::ErrCode;
use linor_core::time::now_ms;
use linor_net::rpc::{RpcClient, RpcError};
use serde_json::{json, Value};
use uuid::Uuid;

const LONG: u64 = 120_000;

fn roster(serial: u64, students: usize) -> Value {
    let (salt, hash) = hash_pin("1234").unwrap();
    let students: Vec<Value> = (0..students)
        .map(|i| {
            let pin = (i == 0).then(|| json!({"salt": salt, "hash": hash}));
            json!({"id": Uuid::new_v4(), "name": format!("O'quvchi {i}"), "class": "5-A", "pin": pin})
        })
        .collect();
    json!({"serial": serial, "issued_ms": now_ms(), "students": students, "seats": {}})
}

fn by_org(a: &TestAgent, payload: &Value) -> Value {
    json!({"doc": sign_doc(DocKind::Roster, payload, &a.org, None).unwrap()})
}

fn by_admin(t: &Teacher, payload: &Value) -> Value {
    let doc = sign_doc(DocKind::Roster, payload, &t.key, Some(t.permit.clone()));
    json!({"doc": doc.unwrap()})
}

async fn fails(rpc: &RpcClient, args: Value) -> (ErrCode, String, Option<u64>) {
    match rpc.call::<Value>("roster.put", &args).await {
        Err(RpcError::Remote { code, msg, extra }) => (
            code,
            msg,
            extra.get("stored_serial").and_then(Value::as_u64),
        ),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn roster_is_accepted_stored_and_loaded() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[TeacherRole, Admin]).await;
    let admin = a.admin(&t).await;
    assert!(a.app.roster.get().is_none());

    let args = by_org(&a, &roster(4, 30));
    assert_eq!(
        ok(&admin, "roster.put", args.clone()).await,
        json!({"serial": 4})
    );
    let stored = a.app.roster.get().unwrap();
    assert_eq!((stored.serial, stored.students.len()), (4, 30));
    assert!(a
        .events()
        .contains(&("roster".into(), json!({"serial": 4}))));
    let file: SignedDoc =
        serde_json::from_slice(&std::fs::read(state_file(&a.dir, ROSTER_FILE)).unwrap()).unwrap();
    assert_eq!(json!({"doc": file}), args);
    assert_eq!(load(&a.dir, now_ms()).unwrap().roster.unwrap().serial, 4);

    // The same, an older one and an answer that tells the stored serial (D.8).
    let same = fails(&admin, args.clone()).await;
    assert_eq!((same.0, same.2), (ErrCode::Conflict, Some(4)));
    let old = fails(&admin, by_org(&a, &roster(3, 1))).await;
    assert_eq!((old.0, old.2), (ErrCode::Conflict, Some(4)));

    // A deputy administrator, within the jump.
    ok(&admin, "roster.put", by_admin(&t, &roster(5, 1))).await;
    assert_eq!(a.app.roster.get().unwrap().students.len(), 1);

    // Only on the administration connection.
    let session = a.session(&t).await;
    assert_eq!(
        code(&session, "roster.put", args).await,
        ErrCode::Unsupported
    );
}

#[tokio::test]
async fn wrong_rosters_change_nothing() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[TeacherRole, Admin]).await;
    let admin = a.admin(&t).await;
    let put = |args| fails(&admin, args);

    let good = roster(1, 1);
    let kind = sign_doc(DocKind::PolicyBase, &good, &a.org, None).unwrap();
    assert_eq!(put(json!({"doc": kind})).await.0, ErrCode::BadRequest);
    let mut broken = by_org(&a, &good);
    broken["doc"]["payload_b64"] = json!("e30=");
    assert_eq!(put(broken).await.1, "bad_signature");
    let teacher = a.teacher("T", &[TeacherRole]).await;
    assert_eq!(put(by_admin(&teacher, &good)).await.0, ErrCode::Forbidden);
    let foreign = KeyPair::generate().unwrap();
    let doc = sign_doc(DocKind::Roster, &good, &foreign, None).unwrap();
    assert_eq!(put(json!({"doc": doc})).await.0, ErrCode::Forbidden);
    let zero = put(by_org(&a, &roster(0, 1))).await;
    assert_eq!(zero.0, ErrCode::BadRequest);
    let jump = put(by_admin(&t, &roster(SERIAL_FIRST_MAX + 1, 1))).await;
    assert_eq!(
        (jump.0, jump.1.as_str()),
        (ErrCode::BadRequest, "serial_jump")
    );
    let large = put(by_org(&a, &roster(2, ROSTER_MAX + 1))).await;
    assert_eq!(large.0, ErrCode::TooLarge);
    let mut no_students = roster(2, 0);
    no_students.as_object_mut().unwrap().remove("students");
    assert_eq!(put(by_org(&a, &no_students)).await.0, ErrCode::BadRequest);

    assert!(a.app.roster.get().is_none());
    assert!(!state_file(&a.dir, ROSTER_FILE).exists());
}

#[tokio::test]
async fn damaged_roster_file_is_set_aside() {
    let a = TestAgent::start(true, LONG).await;
    let path = state_file(&a.dir, ROSTER_FILE);
    let foreign = KeyPair::generate().unwrap();
    let doc = sign_doc(DocKind::Roster, &roster(9, 1), &foreign, None).unwrap();
    std::fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
    assert!(load(&a.dir, now_ms()).unwrap().roster.is_none());
    assert!(!path.exists() && path.with_file_name("roster.json.bad").exists());
}
