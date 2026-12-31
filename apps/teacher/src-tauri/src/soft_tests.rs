//! Programs of the student computers against real agent cores (Phase 10).

use crate::app::App;
use crate::error::Result;
use crate::lesson_tests::{Pc, Room};
use crate::soft::{
    add_file, cancel, forget, link, programs, run, set_item, soft_loop, state, About, Item, Row,
    RowState, Wanted,
};
use crate::{lesson, rotation};
use linor_core::consts::SOFT_DIR;
use linor_core::crypto::Pk;
use linor_core::soft::{InstalledProgram, InstallerExt, InstallerKind, Removal, Scope};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;
use uuid::Uuid;

fn code<T>(result: Result<T>) -> String {
    result.err().map(|e| e.code).unwrap_or_default()
}

fn program(name: &str, version: &str) -> InstalledProgram {
    InstalledProgram {
        key: format!("m64\\{name}"),
        name: format!("{name} {version}"),
        version: version.into(),
        publisher: "Test".into(),
        scope: Scope::Machine,
        removal: Removal::Nsis,
        protected: false,
    }
}

fn file(room: &Room, name: &str, bytes: &[u8]) -> PathBuf {
    let path = room.dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

async fn ready() -> Room {
    let room = Room::new().await;
    let path = room.dir.path().join("r.lnrrecovery");
    rotation::create(&room.app, &path, "tiklash-kaliti-7").unwrap();
    tokio::spawn(soft_loop(room.app.clone()));
    room
}

fn nsis(room: &Room, version: &str) -> Item {
    let path = file(
        room,
        "tool.exe",
        format!("MZ Nullsoft.NSIS {version}").as_bytes(),
    );
    let about = About {
        name: Some("Tool".into()),
        version: Some(version.into()),
        ..About::default()
    };
    add_file(&room.app, &path, about).unwrap()
}

fn packaged(room: &Room, version: &str, id: &str) -> Item {
    let path = file(
        room,
        "p.exe",
        format!("MZ Nullsoft.NSIS {id} {version}").as_bytes(),
    );
    let about = About {
        name: Some("Other name".into()),
        version: Some(version.into()),
        winget_id: Some(id.into()),
        ..About::default()
    };
    add_file(&room.app, &path, about).unwrap()
}

fn install(item: &Item) -> Wanted {
    Wanted::Install {
        item_id: item.item_id,
    }
}

fn remove(name: &str) -> Wanted {
    Wanted::Remove {
        name: name.into(),
        publisher: "Test".into(),
        version: None,
        args: None,
    }
}

fn row(app: &App, pk: &Pk) -> Row {
    let rows = state(app).unwrap().rows;
    rows.into_iter().find(|r| r.agent_pk == *pk).unwrap()
}

/// Waits for the newest order of the computer.
async fn becomes(room: &Room, pc: &Pc, wanted: RowState) -> Row {
    for _ in 0..200 {
        room.see(pc);
        let row = row(&room.app, &pc.pk);
        if row.state == wanted {
            return row;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("not {wanted:?}: {:?}", row(&room.app, &pc.pk));
}

#[tokio::test(flavor = "multi_thread")]
async fn one_computer_first_then_all_and_the_one_that_was_off() {
    let room = ready().await;
    let app = &room.app;
    let mut pcs = Vec::new();
    for n in 1..=6 {
        pcs.push(room.add(&format!("PC-0{n}")).await);
    }
    for pc in &pcs {
        room.see(pc);
        *pc.platform.installed.lock().unwrap() = vec![program("Tool", "1.0")];
        *pc.platform.adds.lock().unwrap() = Some(program("Tool", "2.0"));
    }
    let item = nsis(&room, "2.0");
    assert_eq!((item.args.as_deref(), item.tested), (Some("/S"), false));

    let list = programs(app, true).await.unwrap();
    let tool = &list.programs[0];
    assert_eq!((list.programs.len(), tool.on.len()), (1, 6));
    assert_eq!(
        (tool.name.as_str(), tool.latest.as_deref()),
        ("Tool", Some("2.0"))
    );
    assert!(tool.on.iter().all(|p| p.old == Some(true)));

    let all: Vec<Pk> = pcs.iter().map(|pc| pc.pk.clone()).collect();
    assert_eq!(code(run(app, &install(&item), &all)), "soft_not_tested");
    run(app, &install(&item), &all[..1]).unwrap();
    becomes(&room, &pcs[0], RowState::Done).await;

    // One of the others is off, and gets its order when it comes back.
    let off = pcs.pop().unwrap();
    app.engine.state().seen.remove(&off.pk);
    run(app, &install(&item), &all[1..]).unwrap();
    for pc in &pcs[1..] {
        becomes(&room, pc, RowState::Done).await;
    }
    assert_eq!(row(app, &off.pk).state, RowState::Waiting);
    assert!(app.soft.most.load(Ordering::SeqCst) <= 4);
    // Closed meanwhile: nobody can sign.
    let pass = app.admin.pass().unwrap();
    let key = app.admin.key().unwrap();
    app.admin.lock();
    room.see(&off);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(off.platform.adds.lock().unwrap().is_some());
    assert_eq!(off.platform.installed.lock().unwrap()[0].version, "1.0");
    let pass = crate::admin::Pass::new(pass.key.clone(), pass.permit.clone());
    app.admin.unlock(Some(key), pass);
    becomes(&room, &off, RowState::Done).await;

    // The list follows the results, and the results are written down.
    let list = programs(app, false).await.unwrap();
    assert!(list.programs[0]
        .on
        .iter()
        .all(|p| p.version == "2.0" && p.old == Some(false)));
    assert_eq!(app.db.audit_rows("soft_done").len(), 6);

    run(app, &remove("Tool"), &all).unwrap();
    for pc in pcs.iter().chain([&off]) {
        assert_eq!(becomes(&room, pc, RowState::Done).await.action, "remove");
        assert!(pc.platform.installed.lock().unwrap().is_empty());
    }
    programs(app, false).await.unwrap();
    assert_eq!(code(run(app, &remove("Tool"), &all)), "soft_nothing");
}

#[tokio::test(flavor = "multi_thread")]
async fn lessons_failures_and_taking_back() {
    let room = ready().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    let item = nsis(&room, "2.0");
    let one = [pc.pk.clone()];
    // The installer ends with code 2.
    run(app, &install(&item), &one).unwrap();
    let failed = becomes(&room, &pc, RowState::Failed).await;
    assert_eq!(
        (failed.code.as_deref(), failed.exit),
        (Some("exit"), Some(2))
    );
    assert!(!state(app).unwrap().items[0].tested);

    // An order in a lesson waits at the computer, and can be taken back there.
    lesson::start(app, room.room_id, None).await.unwrap();
    room.wait("lesson", |s| s.pcs[0].online).await;
    for _ in 0..100 {
        if pc.app.current_lesson(&mut pc.app.inner()).is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    run(app, &install(&item), &one).unwrap();
    let queued = becomes(&room, &pc, RowState::Queued).await;
    assert_eq!(code(forget(app, item.item_id)), "soft_in_use");
    // The same once more is not another order.
    assert_eq!(code(run(app, &install(&item), &one)), "soft_nothing");
    cancel(app, queued.order_id, None).await.unwrap();
    assert_eq!(row(app, &pc.pk).state, RowState::Cancelled);

    // One that has not left yet.
    app.engine.state().seen.clear();
    run(app, &install(&item), &one).unwrap();
    let waiting = row(app, &pc.pk);
    assert_eq!(waiting.state, RowState::Waiting);
    cancel(app, waiting.order_id, Some(&pc.pk)).await.unwrap();
    assert_eq!(row(app, &pc.pk).state, RowState::Cancelled);
    forget(app, item.item_id).unwrap();
    let files = std::fs::read_dir(app.dir.join(SOFT_DIR)).unwrap();
    assert_eq!(files.count(), 0);
}

/// An installed program is linked with its package by the change of the list.
#[tokio::test(flavor = "multi_thread")]
async fn packages_are_recognised() {
    let room = ready().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.see(&pc);
    *pc.platform.installed.lock().unwrap() = vec![program("Old", "1.0"), program("Tool", "1.0")];
    *pc.platform.adds.lock().unwrap() = Some(program("Tool", "2.0"));
    programs(app, false).await.unwrap();
    let item = packaged(&room, "2.0", "A.Tool");
    run(app, &install(&item), std::slice::from_ref(&pc.pk)).unwrap();
    becomes(&room, &pc, RowState::Done).await;
    let ids = || async {
        let list = programs(app, false).await.unwrap().programs;
        let ids = list.into_iter().map(|p| (p.name, p.winget_id, p.latest));
        ids.collect::<Vec<_>>()
    };
    let text = |t: &str| Some(t.to_owned());
    let tool = ("Tool".to_owned(), text("A.Tool"), text("2.0"));
    assert_eq!(ids().await, [("Old".to_owned(), None, None), tool.clone()]);

    // The administrator tells the rest, also that it was wrong.
    assert_eq!(code(link(app, "Old", "Test", Some("-x"))), "bad_request");
    link(app, "Old", "Test", Some("A.Old")).unwrap();
    assert_eq!(ids().await[0].1, text("A.Old"));
    link(app, "Old", "Test", None).unwrap();
    assert_eq!(ids().await, [("Old".to_owned(), None, None), tool]);

    let wrong = About {
        sha256: Some("0".repeat(64)),
        ..About::default()
    };
    let path = file(&room, "c.exe", b"MZ changed on the way");
    assert_eq!(code(add_file(app, &path, wrong)), "soft_hash");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_recovery_key_and_for_a_deputy() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    let one = [pc.pk.clone()];
    let item = nsis(&room, "1");
    assert_eq!(code(run(&room.app, &install(&item), &one)), "no_recovery");
    assert!(!state(&room.app).unwrap().recovery);

    *pc.platform.installed.lock().unwrap() = vec![program("Tool", "1.0")];
    let deputy = room.other("Vali", true).await;
    let app = &deputy.app;
    crate::org::set_password(app, "behi-shaftoli-3").unwrap();
    deputy.see(&pc);
    // The computers come to a deputy with the lists of the rooms.
    if app.db.find_agent(&pc.pk).unwrap().is_none() {
        let insert = app.db.insert_agent(&pc.pk, room.room_id, "PC-01", "");
        insert.unwrap();
    }
    app.db.set_agent_state(&pc.pk, "active").unwrap();
    let list = programs(app, false).await.unwrap();
    assert_eq!(list.programs.len(), 1, "{list:?}");
    assert!(!state(app).unwrap().owner);
    assert_eq!(code(run(app, &remove("Tool"), &one)), "org_key_needed");
    app.admin.lock();
    assert_eq!(code(state(app)), "admin_locked");
}

#[tokio::test(flavor = "multi_thread")]
async fn files_of_the_store() {
    let room = Room::new().await;
    let app = &room.app;
    let bad = file(&room, "a.exe", b"no program");
    assert_eq!(
        code(add_file(app, &bad, About::default())),
        "soft_not_installer"
    );
    assert_eq!(
        std::fs::read_dir(app.dir.join(SOFT_DIR)).unwrap().count(),
        0
    );

    let own = file(&room, "own.exe", b"MZ something");
    let item = add_file(app, &own, About::default()).unwrap();
    assert_eq!((item.name.as_str(), item.args.clone()), ("own", None));
    assert_eq!(
        (item.kind, item.signer.clone()),
        (InstallerKind::Unknown, None)
    );
    assert_eq!(item.ext, InstallerExt::Exe);
    let id = item.item_id;
    assert_eq!(code(set_item(app, id, " ", "1", "")), "bad_request");
    assert_eq!(code(set_item(app, id, "Own", "1", "-q\n-r")), "bad_request");
    set_item(app, id, "Own", "1", "-q").unwrap();
    // The same file again is the same row, with what was written about it.
    let again = add_file(app, &own, About::default()).unwrap();
    assert_eq!((again.item_id, again.args.as_deref()), (id, Some("-q")));
    assert_eq!(state(app).unwrap().items.len(), 1);
    assert_eq!(code(forget(app, Uuid::new_v4())), "not_found");
}
