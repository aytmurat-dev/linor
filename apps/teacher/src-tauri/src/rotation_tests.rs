//! The key of the organization is replaced after a theft (H01-04).

use crate::lesson_tests::{Pc, Room};
use crate::testing::TempDir;
use crate::{agents, internet, org, permits, policy, rooms, roster, rotation, students};
use crate::{app::App, error::Result};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::doc::{sign_doc, DocKind, RevocationsDoc};
use linor_core::time::now_ms;
use std::path::{Path, PathBuf};

const PASSWORD: &str = "olma-anor-1";
const RECOVERY: &str = "tiklash-kaliti-7";
const NEW: &str = "behi-shaftoli-3";

fn code<T>(result: Result<T>) -> String {
    result.err().map(|e| e.code).unwrap_or_default()
}

fn org_pk(app: &App) -> Pk {
    app.org_pk().unwrap().unwrap()
}

/// The computer starts again, as its launcher does it.
async fn again(room: &Room, pc: Pc) -> Pc {
    let pc = Pc::start(&pc.stop().await).await;
    room.see(&pc);
    pc
}

fn give(room: &Room, name: &str) -> PathBuf {
    let app = &room.app;
    let rows = app.db.permits().unwrap();
    let row = rows.iter().rfind(|r| r.permit.holder_name == name).unwrap();
    let file = room.dir.path().join("again.lnrpermit");
    permits::extend(app, row.permit.serial, now_ms() + 86_400_000, &file).unwrap();
    file
}

#[tokio::test(flavor = "multi_thread")]
async fn every_side_moves_to_the_new_key() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    let away = room.add("PC-02").await;
    let vali = room.other("Vali", false).await;
    policy::publish(app, room.room_id, false).await.unwrap();
    policy::publish(app, room.room_id, false).await.unwrap();
    students::add(app, "Ali", "5-A").unwrap();
    roster::publish(app).unwrap();

    let file = room.dir.path().join("r.lnrrecovery");
    let make = |password: &str| code(rotation::create(app, &file, password));
    assert_eq!(make("short"), "weak_password");
    // One password would open both.
    assert_eq!(make(PASSWORD), "same_password");
    assert_eq!(make(RECOVERY), "");
    assert_eq!(make(RECOVERY), "recovery_exists");
    assert!(rotation::info(app).unwrap().recovery);
    // Passwords take long on a slow machine: the addresses are forgotten meanwhile.
    let slow = || app.engine.state().seen.clear();
    slow();
    room.see(&pc);
    room.see(&away);
    internet::sync(app).await.unwrap();
    let old = app.admin.key().unwrap();
    let pinned = pc.app.room().unwrap().recovery_pk.clone();
    assert!(pinned.is_some() && away.app.room().unwrap().recovery_pk == pinned);
    // The other teacher learns it from the computers.
    vali.see(&pc);
    internet::sync(&vali.app).await.unwrap();
    let theirs = vali.app.db.room(room.room_id).unwrap().doc;
    assert_eq!(theirs.verified_room().unwrap().recovery_pk, pinned);
    rooms::create(app, "Yangi").unwrap();

    let rotate = |file: &Path, recovery, new| code(rotation::rotate(app, file, recovery, new));
    assert_eq!(rotate(&file, "boshqa-parol-1", NEW), "wrong_password");
    assert_eq!(rotate(&file, RECOVERY, PASSWORD), "same_password");
    let backup = room.dir.path().join("b.lnrkey");
    org::export_backup(app, &backup).unwrap();
    assert_eq!(rotate(&backup, RECOVERY, NEW), "bad_recovery");
    let offline = away.stop().await;
    assert_eq!(rotate(&file, RECOVERY, NEW), "");
    assert_ne!(org_pk(app), old.public());
    assert_eq!(rotation::info(app).unwrap().left, ["PC-01", "PC-02"]);
    for row in app.db.rooms().unwrap() {
        let room = row.doc.verified_room().unwrap();
        assert!(room.org_pk == org_pk(app) && room.recovery_pk == pinned);
    }

    // The computers follow, each of them when it is switched on. The section may be closed.
    app.admin.lock();
    slow();
    room.see(&pc);
    rotation::sync(app).await.unwrap();
    assert_eq!(rotation::info(app).unwrap_err().code, "admin_locked");
    org::unlock(app, NEW).unwrap();
    assert_eq!(rotation::info(app).unwrap().left, ["PC-02"]);
    let pc = again(&room, pc).await;
    assert_eq!(pc.app.room().unwrap().org_pk, org_pk(app));
    assert_eq!(pc.app.guard.policy().unwrap().base.serial, 1);
    agents::rename(app, &pc.pk, "PC-07").await.unwrap();
    roster::sync(app).await.unwrap();
    assert_eq!(pc.app.roster.get().unwrap().students.len(), 1);

    // The name of the room changes meanwhile: the proof stays in the document.
    rooms::rename(app, room.room_id, "9-xona").unwrap();
    let away = Pc::start(&offline).await;
    room.see(&away);
    rotation::sync(app).await.unwrap();
    assert!(rotation::info(app).unwrap().left.is_empty());
    let away = again(&room, away).await;
    assert_eq!(away.app.room().unwrap().room_name, "9-xona");
    room.wait("connected with the new permit", |s| {
        s.pcs.iter().all(|p| p.connected)
    })
    .await;

    // The thief signs with the old key; nobody listens.
    let list = RevocationsDoc {
        serial: 9,
        issued_ms: 1,
        revoked: Vec::new(),
    };
    let doc = sign_doc(DocKind::Revocations, &list, &old, None).unwrap();
    slow();
    room.see(&pc);
    let refused = agents::carry(app, &pc.pk, "revocations.put", doc).await;
    assert_eq!(code(refused), "forbidden");

    // The other teacher gets a file; one of a stranger is not taken.
    let stranger = Room::new().await;
    let args = permits::IssueArgs {
        teacher_pk: vali.app.teacher.public(),
        admin_pk: None,
        name: "Vali".into(),
        rooms: None,
        admin: false,
        net: false,
        not_before_ms: 0,
        not_after_ms: i64::MAX,
    };
    let foreign = stranger.dir.path().join("x.lnrpermit");
    permits::issue(&stranger.app, &args, &foreign).unwrap();
    assert_eq!(
        code(permits::renew(&vali.app, &foreign)),
        "permit_other_org"
    );
    permits::renew(&vali.app, &give(&room, "Vali")).unwrap();
    assert_eq!(org_pk(&vali.app), org_pk(app));
    assert_eq!(vali.app.db.permits().unwrap().len(), 1);
    // The next file is an ordinary one.
    permits::renew(&vali.app, &give(&room, "Vali")).unwrap();
}

#[test]
fn a_backup_and_an_interruption() {
    let dir = TempDir::new();
    let app = App::open(dir.path()).unwrap();
    org::create(&app, "O", "Ega", PASSWORD).unwrap();
    let room_id = rooms::create(&app, "R").unwrap();
    let file = dir.path().join("r.lnrrecovery");
    rotation::create(&app, &file, RECOVERY).unwrap();
    let pc = KeyPair::generate().unwrap().public();
    app.db
        .insert_agent(&pc, room_id, "PC-01", "active")
        .unwrap();
    let before = std::fs::read(dir.path().join("org_key.json")).unwrap();
    rotation::rotate(&app, &file, RECOVERY, NEW).unwrap();

    // The file of the new key was not in its place yet when the computer went off.
    let key = dir.path().join("org_key.json");
    std::fs::rename(&key, dir.path().join(org::NEXT_KEY_FILE)).unwrap();
    std::fs::write(&key, before).unwrap();
    app.admin.lock();
    org::unlock(&app, NEW).unwrap();
    assert_eq!(app.admin.key().unwrap().public(), org_pk(&app));
    assert!(!dir.path().join(org::NEXT_KEY_FILE).exists());

    let backup = dir.path().join("b.lnrkey");
    org::export_backup(&app, &backup).unwrap();
    let dir2 = TempDir::new();
    let second = App::open(dir2.path()).unwrap();
    org::restore(&second, &backup, NEW, "Ega").unwrap();
    assert_eq!(org_pk(&second), org_pk(&app));
    // The same recovery key works the next time.
    rotation::rotate(&second, &file, RECOVERY, "uzum-anjir-5").unwrap();
    assert_ne!(org_pk(&second), org_pk(&app));
}
