//! The list of revoked permits and its way over the computers (8.2.6).

use crate::app::App;
use crate::lesson_tests::{Pc, Room};
use crate::permits::{self, PermitState};
use crate::permits_tests::enter;
use crate::policy::{self, publish};
use crate::revocations::{
    is_revoked, reissue, renew_mine, revoke, serial, stored_doc, sync, waiting,
};
use crate::testing::TempDir;
use crate::{org, rooms};
use linor_core::crypto::KeyPair;
use linor_core::doc::{sign_doc, DocKind, PermitDoc, RevocationsDoc, Role};
use linor_core::proto::DocArgs;
use linor_core::time::now_ms;
use serde_json::Value;
use std::time::Duration;
use uuid::Uuid;

const DAY: i64 = 86_400_000;

fn permit(not_after_ms: i64) -> PermitDoc {
    PermitDoc {
        serial: Uuid::new_v4(),
        holder_pk: KeyPair::generate().unwrap().public(),
        holder_name: "Karim".into(),
        roles: vec![Role::Teacher],
        admin_pk: None,
        rooms: vec!["*".into()],
        net: true,
        not_before_ms: 0,
        not_after_ms,
    }
}

/// Puts a permit into the table of the owner.
fn known(app: &App, not_after_ms: i64) -> PermitDoc {
    let permit = permit(not_after_ms);
    let org = app.admin.key().unwrap();
    let doc = sign_doc(DocKind::Permit, &permit, &org, None).unwrap();
    app.db.insert_permit(&permit, &doc).unwrap();
    permit
}

fn list(app: &App) -> RevocationsDoc {
    let doc = stored_doc(app).unwrap().unwrap();
    assert!(doc.verify_sig() && Some(&doc.signer) == app.org_pk().unwrap().as_ref());
    doc.payload().unwrap()
}

fn on(pc: &Pc) -> u64 {
    pc.app.revoked().serial
}

/// The answer of a computer to a list with this serial.
async fn put(room: &Room, pc: &Pc, key: &KeyPair, serial: u64, revoked: Vec<Uuid>) {
    let list = RevocationsDoc {
        serial,
        issued_ms: now_ms(),
        revoked,
    };
    let doc = sign_doc(DocKind::Revocations, &list, key, None).unwrap();
    let (_endpoint, rpc) = room.colleague(pc).await;
    rpc.call::<Value>("revocations.put", &DocArgs { doc })
        .await
        .unwrap();
}

#[test]
fn lists() {
    let (dir, dir2) = (TempDir::new(), TempDir::new());
    let app = App::open(dir.path()).unwrap();
    org::create(&app, "O", "Ega", "olma-anor-1").unwrap();
    rooms::create(&app, "R").unwrap();
    let karim = App::open(dir2.path()).unwrap();
    enter(&app, &karim, &dir2, "Karim", false);
    let row = permits::list(&app).unwrap().pop().unwrap();
    let file = dir.path().join("b.lnrpermit");
    permits::extend(&app, row.serial, now_ms() + 86_400_000, &file).unwrap();
    let newest = permits::list(&app).unwrap().pop().unwrap();
    assert_ne!(newest.serial, row.serial);

    // Both permits of the teacher.
    assert_eq!(serial(&app).unwrap(), 0);
    revoke(&app, newest.serial).unwrap();
    // By the clock: a number is not used twice, also after a restore from a backup.
    let first = serial(&app).unwrap();
    assert!(first.abs_diff(u64::try_from(now_ms() / 1000).unwrap()) < 60);
    assert_eq!(list(&app).serial, first);
    assert_eq!(list(&app).revoked, [row.serial, newest.serial]);
    assert!(is_revoked(&app, row.serial).unwrap());
    let shown = permits::list(&app).unwrap().pop().unwrap();
    assert_eq!(shown.state, PermitState::Revoked);
    assert_eq!(app.db.audit_actions().last().unwrap(), "permit_revoke");

    // Ended yesterday, and many years ago. The clock of a computer may be older.
    let (late, old) = (
        known(&app, now_ms() - 2 * DAY),
        known(&app, now_ms() - 6 * 365 * DAY),
    );
    revoke(&app, old.serial).unwrap();
    assert!(list(&app).revoked.contains(&old.serial));
    revoke(&app, late.serial).unwrap();
    let now = list(&app);
    assert!(now.serial >= first + 2);
    assert_eq!(now.revoked, [row.serial, newest.serial, late.serial]);
    assert!(is_revoked(&app, old.serial).unwrap());

    // The own permit has another way.
    let mine = permits::list(&app).unwrap().remove(0);
    assert!(mine.mine);
    assert_eq!(revoke(&app, mine.serial).unwrap_err().code, "bad_request");
    renew_mine(&app).unwrap();
    let new = permits::list(&app).unwrap().remove(0);
    assert!(new.mine && new.state == PermitState::Active && new.serial != mine.serial);
    assert!(list(&app).revoked.contains(&mine.serial) && !list(&app).revoked.contains(&new.serial));
    let doc: PermitDoc = app.db.my_permit().unwrap().unwrap().payload().unwrap();
    assert_eq!((doc.serial, doc.holder_name.as_str()), (new.serial, "Ega"));

    app.admin.lock();
    assert_eq!(reissue(&app).unwrap_err().code, "admin_locked");
}

#[tokio::test(flavor = "multi_thread")]
async fn applications_hand_the_list_on() {
    let room = Room::new().await;
    let (one, two) = (room.add("PC-01").await, room.add("PC-02").await);
    let karim = room.other("Karim", false).await;
    let vali = room.other("Vali", false).await;
    karim.see(&one);
    karim
        .wait("connected", |s| s.pcs.iter().any(|p| p.connected))
        .await;

    // The owner reaches only the first computer.
    room.app.engine.state().seen.remove(&two.pk);
    let rows = permits::list(&room.app).unwrap();
    let row = rows.iter().find(|p| p.name == "Karim").unwrap();
    revoke(&room.app, row.serial).unwrap();
    assert_eq!(waiting(&room.app).unwrap(), ["PC-01", "PC-02"]);
    sync(&room.app).await.unwrap();
    let ours = serial(&room.app).unwrap();
    assert_eq!((on(&one), on(&two)), (ours, 0));
    assert_eq!(waiting(&room.app).unwrap(), ["PC-02"]);

    // The connection of the teacher ends at once and does not come back.
    karim.see(&one);
    let refused = Some("permit_revoked".to_owned());
    karim
        .wait("revoked", |s| {
            let pc = s.pcs.iter().find(|p| p.agent_pk == one.pk).unwrap();
            !pc.connected && pc.error == refused
        })
        .await;

    // Another teacher carries it to the second one, without the organization key.
    vali.see(&one);
    vali.see(&two);
    vali.wait_pcs("connected", |p| p.connected).await;
    let one_pk = one.pk.as_str();
    for _ in 0..100 {
        if vali.app.db.revocations_sync().unwrap().get(one_pk) == Some(&ours) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    sync(&vali.app).await.unwrap();
    assert_eq!(serial(&vali.app).unwrap(), ours);
    sync(&vali.app).await.unwrap();
    assert_eq!(on(&two), ours);
    assert!(!vali.app.revocations.is_stale());
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_from_elsewhere() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    let org = app.admin.key().unwrap();
    let (ours, theirs) = (known(app, now_ms() + DAY), known(app, now_ms() + DAY));
    revoke(app, ours.serial).unwrap();

    // The computer has a newer one: this application was restored from a backup.
    let unknown = Uuid::new_v4();
    let far = serial(app).unwrap() + 1000;
    put(&room, &pc, &org, far, vec![unknown, theirs.serial]).await;
    app.db.revocations_seen(&pc.pk, 0).unwrap();
    app.admin.lock();
    // `conflict` tells the serial, the next cycle takes the list.
    for _ in 0..2 {
        sync(app).await.unwrap();
    }
    assert_eq!((serial(app).unwrap(), on(&pc)), (far, far));
    assert!(is_revoked(app, theirs.serial).unwrap());
    assert!(app.revocations.is_stale());
    org::unlock(app, "olma-anor-1").unwrap();
    sync(app).await.unwrap();
    assert!(!app.revocations.is_stale());
    let now = list(app);
    assert_eq!(now.serial, far + 1);
    for id in [unknown, theirs.serial, ours.serial] {
        assert!(now.revoked.contains(&id));
    }
    sync(app).await.unwrap();
    assert_eq!(on(&pc), far + 1);

    // The same with an older one: ours takes its place, and what was in it comes back.
    let old = Uuid::new_v4();
    pc.app.revocations.send_replace(std::sync::Arc::default());
    put(&room, &pc, &org, 5, vec![old]).await;
    app.db.revocations_seen(&pc.pk, 5).unwrap();
    for _ in 0..2 {
        sync(app).await.unwrap();
    }
    assert!(list(app).revoked.contains(&old));
    assert_eq!((on(&pc), serial(app).unwrap()), (far + 2, far + 2));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_computer_gets_the_list_before_its_approval() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    let gone = known(app, now_ms() + DAY).serial;
    revoke(app, gone).unwrap();
    pc.app.inner().membership = None;
    app.db.set_agent_state(&pc.pk, crate::db::PENDING).unwrap();
    crate::agents::approve(app, &pc.pk, "PC-01", None)
        .await
        .unwrap();
    assert!(pc.app.revoked().revoked.contains(&gone));

    // The file for the installer has it too.
    let dir = TempDir::new();
    let file = dir.path().join("r.lnrroom");
    rooms::export(app, room.room_id, &file).unwrap();
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::rename(&file, state.join("room.json")).unwrap();
    let org_pk = app.org_pk().unwrap().unwrap();
    for _ in 0..2 {
        let list = linor_agent::policy::load_revocations(dir.path(), &org_pk);
        assert_eq!(list.revoked, [gone]);
        // The second time from its own file.
        let _ = std::fs::remove_file(state.join("room.json"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_lists_are_not_taken() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    let stranger = KeyPair::generate().unwrap();
    let list = RevocationsDoc {
        serial: 9,
        issued_ms: 0,
        revoked: vec![],
    };
    // Put into the memory of the computer, which would not take it.
    let doc = sign_doc(DocKind::Revocations, &list, &stranger, None).unwrap();
    pc.app
        .revocations
        .send_replace(std::sync::Arc::new(linor_agent::policy::Revocations {
            serial: 9,
            revoked: vec![],
            doc: Some(doc),
        }));
    app.db.revocations_seen(&pc.pk, 9).unwrap();
    sync(app).await.unwrap();
    assert_eq!((serial(app).unwrap(), stored_doc(app).unwrap()), (0, None));

    // The computer is left alone until our serial changes.
    pc.app.revocations.send_replace(std::sync::Arc::default());
    app.db.revocations_seen(&pc.pk, 9).unwrap();
    revoke(app, known(app, now_ms() + DAY).serial).unwrap();
    app.db.revocations_seen(&pc.pk, 0).unwrap();
    sync(app).await.unwrap();
    assert_eq!(on(&pc), serial(app).unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn policy_of_a_revoked_deputy() {
    let room = Room::new().await;
    let (app, id) = (&room.app, room.room_id);
    let pc = room.add("PC-01").await;
    let deputy = room.other("Yordamchi", true).await;
    org::set_password(&deputy.app, "olma-anor-2").unwrap();
    deputy.see(&pc);
    let done = publish(&deputy.app, id, false).await.unwrap();
    assert_eq!(done[0].error, None);

    let rows = permits::list(app).unwrap();
    let row = rows.iter().find(|p| p.admin && !p.mine).unwrap();
    revoke(app, row.serial).unwrap();
    let error = publish(app, id, false).await.unwrap_err();
    assert_eq!(error.code, "policy_changed_elsewhere");
    assert_eq!(error.params["can_accept"], false);
    let now = policy::status(app, id).unwrap();
    assert!(now.foreign_revoked && now.foreign.as_deref() == Some("Yordamchi"));
    assert_eq!(publish(app, id, true).await.unwrap()[0].error, None);
    let now = policy::status(app, id).unwrap();
    assert!(!now.foreign_revoked && now.foreign.is_none());
}
