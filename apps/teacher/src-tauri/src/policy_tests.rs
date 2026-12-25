//! Publication and delivery of policies against real agent cores (2.7.12).

use crate::db::PolicyRow;
use crate::lesson_tests::{Pc, Room};
use crate::link::open;
use crate::policy::{
    copy_from, new_draft, publish, published, send_waiting, set_draft, status, PcPolicy,
};
use linor_core::consts::{ALPN_ADMIN, SERIAL_FIRST_MAX};
use linor_core::crypto::KeyPair;
use linor_core::doc::{sign_doc, DocKind, PermitDoc, Role, SignedDoc};
use linor_core::policy::base::PolicySettings;
use linor_core::policy::{normalize_rule, BasePolicy};
use linor_core::proto::{DocArgs, PolicyGetData, SerialData};
use linor_core::time::now_ms;
use serde_json::json;
use uuid::Uuid;

fn settings(blocked: &str) -> PolicySettings {
    let mut settings = PolicySettings::default();
    settings.guard.block = vec![normalize_rule(blocked).unwrap()];
    settings
}

/// A policy signed by the holder of a permit, as another application would do it.
fn signed_by_deputy(room: &Room, role: Role, serial: u64) -> SignedDoc {
    let key = KeyPair::generate().unwrap();
    let permit = PermitDoc {
        serial: Uuid::new_v4(),
        holder_pk: key.public(),
        holder_name: "Yordamchi".into(),
        roles: vec![role],
        admin_pk: None,
        rooms: vec!["*".into()],
        net: true,
        not_before_ms: 0,
        not_after_ms: now_ms() + 86_400_000,
    };
    let org = room.app.admin.key().unwrap();
    let permit = sign_doc(DocKind::Permit, &permit, &org, None).unwrap();
    let policy = BasePolicy {
        format: 1,
        serial,
        room_id: room.room_id,
        issued_ms: now_ms(),
        lists: Default::default(),
        settings: settings("deputy.uz"),
    };
    sign_doc(DocKind::PolicyBase, &policy, &key, Some(permit)).unwrap()
}

/// Puts a document on the computer without the application knowing it.
async fn put(room: &Room, pc: &Pc, doc: SignedDoc) {
    let (rpc, _) = open(&room.app, &pc.pk, pc.addr, ALPN_ADMIN).await.unwrap();
    let _: SerialData = rpc.call("policy.put", &DocArgs { doc }).await.unwrap();
    rpc.close();
}

async fn stored(room: &Room, pc: &Pc) -> Option<SignedDoc> {
    let (rpc, _) = open(&room.app, &pc.pk, pc.addr, ALPN_ADMIN).await.unwrap();
    let data: PolicyGetData = rpc.call("policy.get", &json!({})).await.unwrap();
    rpc.close();
    data.doc
}

fn policy(room: &Room) -> PolicyRow {
    room.app.db.policy(room.room_id).unwrap()
}

fn base_serial(room: &Room, pc: &Pc) -> u64 {
    room.app.db.agent(&pc.pk).unwrap().base_serial
}

/// State and error of the first computer in the table.
fn shown(room: &Room) -> (PcPolicy, Option<String>) {
    let pc = status(&room.app, room.room_id).unwrap().pcs.remove(0);
    (pc.state, pc.error)
}

#[tokio::test(flavor = "multi_thread")]
async fn publication() {
    let room = Room::new().await;
    let (app, id) = (&room.app, room.room_id);
    let pc1 = room.add("PC-01").await;
    let pc2 = room.add("PC-02").await;
    let before = status(app, id).unwrap();
    assert!(before.unpublished && before.published_serial == 0);
    assert_eq!(shown(&room), (PcPolicy::None, None));
    assert!(published(app, id).unwrap().is_none());

    for (serial, blocked) in [(1, "a.uz"), (2, "b.uz"), (3, "b.uz")] {
        set_draft(app, id, &settings(blocked)).unwrap();
        let results = publish(app, id, true).await.unwrap();
        assert!(results.len() == 2 && results.iter().all(|r| r.error.is_none()));
        let now = status(app, id).unwrap();
        assert_eq!((now.published_serial, now.unpublished), (serial, false));
        assert!(now.foreign.is_none() && !now.serial_jump && now.has_org_key);
        let active = published(app, id).unwrap().unwrap();
        assert_eq!((active.serial, active.room_id), (serial, id));
        assert_eq!(active.settings, settings(blocked));
        for pc in [&pc1, &pc2] {
            assert_eq!(base_serial(&room, pc), serial);
            assert_eq!(
                stored(&room, pc).await,
                policy(&room).published.map(|p| p.doc)
            );
        }
    }
    let publications = |a: &String| a == "policy_publish";
    let count = |r: &Room| {
        let actions = r.app.db.audit_actions();
        actions.iter().filter(|a| publications(a)).count()
    };
    assert_eq!(count(&room), 3);
    set_draft(app, id, &settings("c.uz")).unwrap();
    assert!(status(app, id).unwrap().unpublished);

    // An invalid draft is not stored, and the closed section changes nothing.
    let mut bad = settings("c.uz");
    bad.guard.upstream = vec!["dns".into()];
    let error = set_draft(app, id, &bad).unwrap_err();
    assert_eq!(error.code, "bad_policy");
    assert_eq!(error.params["field"], "guard.upstream");
    app.admin.lock();
    let locked = |code: String| assert_eq!(code, "admin_locked");
    locked(publish(app, id, true).await.unwrap_err().code);
    locked(set_draft(app, id, &settings("d.uz")).unwrap_err().code);
    locked(copy_from(app, id, id).unwrap_err().code);
    locked(status(app, id).unwrap_err().code);
    assert_eq!(policy(&room).draft, settings("c.uz"));
    assert_eq!(count(&room), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn parallel_publications_take_different_serials() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    let (a, b) = tokio::join!(
        publish(&room.app, room.room_id, true),
        publish(&room.app, room.room_id, true)
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(policy(&room).published.unwrap().serial, 2);
    send_waiting(&room.app).await.unwrap();
    assert_eq!(
        stored(&room, &pc).await,
        Some(policy(&room).published.unwrap().doc)
    );
    assert!(status(&room.app, room.room_id).unwrap().foreign.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn too_large_policy_is_not_published() {
    let room = Room::new().await;
    let mut large = PolicySettings::default();
    large.guard.block = (0..5000)
        .map(|n| normalize_rule(&format!("a.uz/{n}{}", "x".repeat(190))).unwrap())
        .collect();
    set_draft(&room.app, room.room_id, &large).unwrap();
    let error = publish(&room.app, room.room_id, true).await.unwrap_err();
    assert_eq!(error.code, "too_large");
    assert_eq!(policy(&room).published, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn queue_sends_when_a_computer_comes_back() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    let dir = pc.stop().await;
    room.app.engine.state().seen.clear();
    let results = publish(&room.app, room.room_id, true).await.unwrap();
    assert!(results.is_empty());
    send_waiting(&room.app).await.unwrap();
    assert_eq!(shown(&room), (PcPolicy::Offline, None));

    let pc = Pc::start(&dir).await;
    room.see(&pc);
    assert_eq!(shown(&room), (PcPolicy::Queued, None));
    // The administration section may be closed.
    room.app.admin.lock();
    send_waiting(&room.app).await.unwrap();
    crate::org::unlock(&room.app, "olma-anor-1").unwrap();
    room.see(&pc);
    assert_eq!(base_serial(&room, &pc), 1);
    assert_eq!(shown(&room), (PcPolicy::Current, None));

    // A network error is not a refusal: the next cycle tries again.
    publish(&room.app, room.room_id, true).await.unwrap();
    room.app
        .db
        .set_base_serial(&pc.pk, room.room_id, 0)
        .unwrap();
    let dir = pc.stop().await;
    send_waiting(&room.app).await.unwrap();
    assert_eq!(shown(&room), (PcPolicy::Queued, None));
    let pc = Pc::start(&dir).await;
    room.see(&pc);
    send_waiting(&room.app).await.unwrap();
    assert_eq!(base_serial(&room, &pc), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn conflicts() {
    let room = Room::new().await;
    let (app, id) = (&room.app, room.room_id);
    let pc = room.add("PC-01").await;
    publish(app, id, true).await.unwrap();

    // The computer has our document already, only the answer was lost.
    app.db.set_base_serial(&pc.pk, id, 0).unwrap();
    send_waiting(app).await.unwrap();
    assert_eq!(base_serial(&room, &pc), 1);
    assert_eq!(shown(&room), (PcPolicy::Current, None));

    // Another administrator published a higher serial.
    let theirs = signed_by_deputy(&room, Role::Admin, 7);
    put(&room, &pc, theirs.clone()).await;
    let results = publish(app, id, true).await.unwrap();
    assert_eq!(results[0].error.as_deref(), Some("conflict"));
    let now = status(app, id).unwrap();
    assert_eq!(now.foreign.as_deref(), Some("Yordamchi"));
    assert_eq!((now.published_serial, now.pcs[0].serial), (2, 7));
    let conflict = (PcPolicy::Refused, Some("conflict".to_owned()));
    assert_eq!(shown(&room), conflict);
    // The same after a restart of the application.
    app.policy_refused.clear();
    assert_eq!(shown(&room), conflict);
    send_waiting(app).await.unwrap();
    assert_eq!(stored(&room, &pc).await, Some(theirs));

    let results = publish(app, id, true).await.unwrap();
    assert_eq!(results[0].error, None);
    let now = status(app, id).unwrap();
    assert_eq!((now.published_serial, now.foreign), (8, None));
    assert_eq!(shown(&room), (PcPolicy::Current, None));

    // One document cannot use up the serials, also when its signer is trusted (V12S-02).
    let far = signed_by_deputy(&room, Role::Admin, linor_core::consts::SERIAL_MAX);
    assert!(crate::policy::foreign(app, id, &far).unwrap().is_none());
    let next = signed_by_deputy(&room, Role::Admin, 1008);
    assert!(crate::policy::foreign(app, id, &next).unwrap().is_some());

    // The same serial with another content is foreign too.
    app.db.set_base_serial(&pc.pk, id, 0).unwrap();
    let twin = signed_by_deputy(&room, Role::Admin, 8);
    app.db.set_published(id, 8, &twin, None).unwrap();
    send_waiting(app).await.unwrap();
    let now = status(app, id).unwrap();
    // Signed with the organization key: the name of the organization.
    assert_eq!(now.foreign.as_deref(), Some("O"));
    assert_eq!(shown(&room), conflict);
    // Also after a restart, whatever the computer says about its serial (V12C-03).
    app.policy_refused.clear();
    let mut kept = linor_core::proto::Kept {
        policy: 8,
        policy_id: pc.app.guard.policy_id(),
        ..Default::default()
    };
    app.db.set_kept(&pc.pk, id, 0, &kept).unwrap();
    assert_eq!(shown(&room).0, PcPolicy::Queued);
    kept.policy_id = twin.short_id();
    app.db.set_kept(&pc.pk, id, 0, &kept).unwrap();
    assert_eq!(shown(&room).0, PcPolicy::Current);
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_documents_are_not_sent_again() {
    let room = Room::new().await;
    let (app, id) = (&room.app, room.room_id);
    let pc = room.add("PC-01").await;
    let jump = signed_by_deputy(&room, Role::Admin, SERIAL_FIRST_MAX + 1);
    let teacher = signed_by_deputy(&room, Role::Teacher, SERIAL_FIRST_MAX + 1);
    let elsewhere = {
        let mut policy: BasePolicy = jump.payload().unwrap();
        policy.room_id = Uuid::new_v4();
        let org = app.admin.key().unwrap();
        sign_doc(DocKind::PolicyBase, &policy, &org, None).unwrap()
    };
    for (doc, code) in [
        (&teacher, "forbidden"),
        (&elsewhere, "bad_request"),
        (&jump, "serial_jump"),
    ] {
        app.policy_refused.clear();
        app.db
            .set_published(id, SERIAL_FIRST_MAX + 1, doc, None)
            .unwrap();
        send_waiting(app).await.unwrap();
        assert_eq!(shown(&room), (PcPolicy::Refused, Some(code.into())));
        assert_eq!(status(app, id).unwrap().serial_jump, code == "serial_jump");
    }

    // Now the computer would accept the document, but it is not sent any more.
    let org = app.admin.key().unwrap();
    let mut near: BasePolicy = jump.payload().unwrap();
    near.serial = SERIAL_FIRST_MAX;
    let near = sign_doc(DocKind::PolicyBase, &near, &org, None).unwrap();
    put(&room, &pc, near.clone()).await;
    send_waiting(app).await.unwrap();
    assert_eq!(stored(&room, &pc).await, Some(near));
    assert_eq!(base_serial(&room, &pc), 0);

    // A new publication ends the refusal.
    let results = publish(app, id, true).await.unwrap();
    assert_eq!(results[0].error, None);
    assert_eq!(base_serial(&room, &pc), SERIAL_FIRST_MAX + 2);
    assert_eq!(shown(&room), (PcPolicy::Current, None));
    assert!(!status(app, id).unwrap().serial_jump);
}

#[tokio::test(flavor = "multi_thread")]
async fn drafts_are_copied_and_deleted_with_the_room() {
    let room = Room::new().await;
    let app = &room.app;
    let other = crate::rooms::create(app, "B").unwrap();
    assert_eq!(app.db.policy(other).unwrap().draft, new_draft());
    set_draft(app, room.room_id, &settings("a.uz")).unwrap();
    copy_from(app, other, room.room_id).unwrap();
    assert_eq!(app.db.policy(other).unwrap().draft, settings("a.uz"));
    app.db
        .raise_foreign_policy(
            other,
            &crate::db::ForeignPolicy {
                serial: 4,
                name: "X".into(),
                permit: None,
            },
        )
        .unwrap();
    crate::rooms::delete(app, other).unwrap();
    assert_eq!(app.db.policy(other).unwrap_err().code, "not_found");
    assert_eq!(app.db.foreign_policy(other).unwrap(), None);
}
