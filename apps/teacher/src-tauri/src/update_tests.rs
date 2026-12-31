//! The update sheet against real agent cores (3.3.9).

use crate::engine::Seen;
use crate::lesson_tests::{release_key, Pc, Room, ALL};
use crate::update::{
    auto_jobs, deliver, go_on, load, push, restore, set_auto, status, stop, PcState, PcUpdate,
};
use crate::{app::App, lesson, lesson::Targets};
use linor_core::consts::{COUNTERS_FILE, CURRENT_FILE, UPDATES_DIR, UPDATE_MAX_BYTES};
use linor_core::crypto::{random_bytes, KeyPair, Pk};
use linor_core::update::{describe, write_package, UpdateManifest, REQUIRED};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const NEXT: &str = "99.0.0";
const OLD: &str = "0.0.1";

type Files = Vec<(String, Vec<u8>)>;

/// Writes a package; `edit` may break it.
fn package(
    room: &Room,
    key: &KeyPair,
    version: &str,
    edit: impl FnOnce(&mut UpdateManifest, &mut Files),
) -> PathBuf {
    let mut files: Files = REQUIRED
        .iter()
        .map(|n| ((*n).to_owned(), format!("{n} {version}").into_bytes()))
        .collect();
    let mut manifest = UpdateManifest {
        product: "linor-student".into(),
        version: version.into(),
        created_ms: 1,
        min_launcher: "0.1.0".into(),
        files: files.iter().map(|(n, b)| describe(n, b)).collect(),
    };
    edit(&mut manifest, &mut files);
    let path = room.dir.path().join("chosen.lnrpkg");
    write_package(File::create(&path).unwrap(), key, &manifest, &files).unwrap();
    path
}

fn good(room: &Room, version: &str) -> PathBuf {
    package(room, &release_key(), version, |_, _| {})
}

fn stored(app: &App) -> Vec<String> {
    let entries = std::fs::read_dir(app.dir.join(UPDATES_DIR)).unwrap();
    let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
    names.collect()
}

fn pc_of(app: &App, pk: &Pk) -> PcUpdate {
    let pcs = status(app).unwrap().pcs;
    pcs.into_iter().find(|p| p.agent_pk == *pk).unwrap()
}

fn state(app: &App, pc: &Pc) -> PcState {
    pc_of(app, &pc.pk).state
}

/// Stands in for the version that a connection told.
fn version(room: &Room, pc: &Pc, version: &str) {
    room.app.db.set_agent_ver(&pc.pk, version).unwrap();
}

fn forget(room: &Room, pc: &Pc) {
    room.app.engine.state().seen.remove(&pc.pk);
}

fn one(pc: &Pc) -> Targets {
    Targets::Some(vec![pc.pk.clone()])
}

async fn push_now(app: &App, targets: &Targets) {
    let jobs = push(app, targets).unwrap();
    deliver(app, jobs).await;
}

/// `count` computers, a loaded package that is tested already when `tested`.
async fn setup(count: usize, tested: bool) -> (Room, Vec<Pc>) {
    let room = Room::new().await;
    let mut pcs = Vec::new();
    for n in 1..=count {
        let pc = room.add(&format!("PC-{n:02}")).await;
        version(&room, &pc, OLD);
        pcs.push(pc);
    }
    load(&room.app, &good(&room, NEXT)).unwrap();
    if tested {
        prove(&room, &pcs[0]);
    }
    (room, pcs)
}

/// A computer that disappears during its trial begins from zero.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_trial_starts_again() {
    let (room, mut pcs) = setup(1, false).await;
    let app = &room.app;
    // The program itself is not needed, and it would tell its real version.
    let pc = pcs.remove(0);
    let (pk, addr) = (pc.pk.clone(), pc.addr);
    pc.stop().await;
    room.wait("gone", |s| !s.pcs[0].connected).await;
    app.db.set_agent_ver(&pk, NEXT).unwrap();
    let see = |online: bool| {
        let mut state = app.engine.state();
        state.seen.remove(&pk);
        if online {
            let at = Instant::now();
            let seen = Seen {
                addr,
                at,
                lesson_of: None,
                asks_install: false,
            };
            state.seen.insert(pk.clone(), seen);
        }
        drop(state);
        status(app).unwrap().tested
    };
    assert!(!see(true) && !see(false));
    std::thread::sleep(app.update.prove);
    assert!(!see(true));
    std::thread::sleep(app.update.prove);
    assert!(see(true));
}

/// The computer runs the new version long enough.
fn prove(room: &Room, pc: &Pc) {
    version(room, pc, NEXT);
    assert!(!status(&room.app).unwrap().tested);
    std::thread::sleep(room.app.update.prove);
    assert!(status(&room.app).unwrap().tested);
}

#[tokio::test(flavor = "multi_thread")]
async fn loading_a_package() {
    let room = Room::new().await;
    let app = &room.app;
    let key = release_key();
    load(app, &good(&room, "98.0.0")).unwrap();
    assert_eq!(stored(app), ["98.0.0.lnrpkg"]);

    let refused = |path: PathBuf| load(app, &path).unwrap_err().code;
    let text = room.dir.path().join("text");
    std::fs::write(&text, "not a package").unwrap();
    assert_eq!(refused(text), "update_rule_2");
    let foreign = KeyPair::generate().unwrap();
    let code = refused(package(&room, &foreign, NEXT, |_, _| {}));
    assert_eq!(code, "update_rule_3");
    let code = refused(package(&room, &key, NEXT, |m, _| m.product = "x".into()));
    assert_eq!(code, "update_rule_4");
    let code = refused(package(&room, &key, NEXT, |_, f| f[0].1.push(0)));
    assert_eq!(code, "update_rule_7");
    let code = refused(package(&room, &key, NEXT, |m, f| {
        m.files.pop();
        f.pop();
    }));
    assert_eq!(code, "update_rule_8");
    assert_eq!(refused(room.dir.path().join("missing")), "file");
    let large = room.dir.path().join("large");
    File::create(&large)
        .unwrap()
        .set_len(UPDATE_MAX_BYTES + 1)
        .unwrap();
    assert_eq!(refused(large), "too_large");

    // The old package is still there, a good one replaces it.
    assert_eq!(stored(app), ["98.0.0.lnrpkg"]);
    assert_eq!(status(app).unwrap().package.unwrap().version, "98.0.0");
    load(app, &good(&room, NEXT)).unwrap();
    assert_eq!(stored(app), [format!("{NEXT}.lnrpkg")]);
    let shown = status(app).unwrap().package.unwrap();
    assert_eq!(
        (shown.version.as_str(), shown.files.len()),
        (NEXT, REQUIRED.len())
    );

    // After a restart.
    let mut again = App::open(&app.dir).unwrap();
    restore(&again);
    assert_eq!(push(&again, &ALL).err().unwrap().code, "admin_locked");
    again.admin.unlock_for_test();
    // This build has another release key.
    assert!(status(&again).unwrap().package.is_none());
    again.release_pks = vec![key.public().to_string()];
    restore(&again);
    assert_eq!(status(&again).unwrap().package.unwrap().version, NEXT);

    app.admin.lock();
    let locked = "admin_locked";
    assert_eq!(refused(good(&room, NEXT)), locked);
    assert_eq!(status(app).unwrap_err().code, locked);
    assert_eq!(set_auto(app, false).unwrap_err().code, locked);
}

#[test]
fn every_error_has_a_text() {
    let texts: BTreeMap<String, String> =
        serde_json::from_str(include_str!("../../../../locales/uz-Latn.json")).unwrap();
    for rule in 1..=9 {
        let code = crate::update::rule_error(rule).code;
        // The sheet shows this one with a text of its own.
        let key = match rule {
            6 => "update.need_setup".to_owned(),
            _ => format!("error.{code}"),
        };
        assert!(texts.contains_key(&key), "{key}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn one_computer_first() {
    let (room, pcs) = setup(3, false).await;
    let app = &room.app;
    forget(&room, &pcs[2]);
    assert_eq!(state(app, &pcs[0]), PcState::Outdated);
    assert_eq!(state(app, &pcs[2]), PcState::Offline);
    let not_tested = "update_not_tested";
    assert_eq!(push(app, &ALL).err().unwrap().code, not_tested);
    let two = Targets::Some(vec![pcs[0].pk.clone(), pcs[1].pk.clone()]);
    assert_eq!(push(app, &two).err().unwrap().code, not_tested);
    assert_eq!(set_auto(app, true).unwrap_err().code, not_tested);

    let jobs = push(app, &one(&pcs[0])).unwrap();
    assert_eq!(state(app, &pcs[0]), PcState::Sending);
    // Not twice at the same time, and the package stays during a delivery.
    assert!(push(app, &one(&pcs[0])).unwrap().is_empty());
    let busy = load(app, &good(&room, NEXT)).unwrap_err();
    assert_eq!(busy.code, "update_sending");
    deliver(app, jobs).await;
    let current = pcs[0].app.cfg.data_dir.join(CURRENT_FILE);
    for _ in 0..100 {
        if current.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(std::fs::read_to_string(current).unwrap(), NEXT);
    let audit = app.db.audit_rows("update_push");
    assert_eq!(audit, [(pcs[0].pk.to_string(), NEXT.to_owned())]);

    prove(&room, &pcs[0]);
    assert_eq!(state(app, &pcs[0]), PcState::Current);
    let jobs = push(app, &ALL).unwrap();
    // The first is current and the third is offline.
    assert_eq!(jobs.len(), 1);
    deliver(app, jobs).await;
    assert_eq!(state(app, &pcs[1]), PcState::Waiting);
    // Another package has to be tried again.
    load(app, &good(&room, "99.0.1")).unwrap();
    assert!(!status(app).unwrap().tested);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lesson_delays_the_update() {
    let (room, pcs) = setup(1, false).await;
    let (app, pc) = (&room.app, &pcs[0]);
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    push_now(app, &one(pc)).await;
    assert_eq!(state(app, pc), PcState::Waiting);
    assert!(!pc.app.update.restart.load(Ordering::SeqCst));
    // Switched off while waiting: it comes back with the old version and needs the package.
    forget(&room, pc);
    assert_eq!(state(app, pc), PcState::Offline);
    room.see(pc);
    assert_eq!(state(app, pc), PcState::Outdated);
    push_now(app, &one(pc)).await;
    assert_eq!(state(app, pc), PcState::Waiting);
    lesson::end(app).await.unwrap();
    for _ in 0..100 {
        if pc.app.update.restart.load(Ordering::SeqCst) {
            version(&room, pc, NEXT);
            assert_eq!(state(app, pc), PcState::Current);
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the version is not changed after the lesson");
}

#[tokio::test(flavor = "multi_thread")]
async fn four_uploads_at_a_time() {
    let (room, pcs) = setup(7, true).await;
    let app = &room.app;
    // Random bytes, so that the package does not become small.
    let noise: Vec<u8> = (0..6000)
        .flat_map(|_| random_bytes::<1024>().unwrap())
        .collect();
    let large = package(&room, &release_key(), NEXT, |m, f| {
        f[0].1 = noise;
        m.files[0] = describe(&f[0].0, &f[0].1);
    });
    load(app, &large).unwrap();
    prove(&room, &pcs[0]);
    let jobs = push(app, &ALL).unwrap();
    assert_eq!(jobs.len(), 6);
    let work = deliver(app, jobs);
    let seen = async {
        loop {
            // Discovery repeats this in the application; a slow computer needs longer than
            // the time after which a silent one counts as offline.
            for pc in &pcs[1..] {
                room.see(pc);
            }
            let pcs = status(app).unwrap().pcs;
            if !pcs.iter().any(|p| p.state == PcState::Sending) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::join!(work, seen);
    let shown = app.update.shown.lock().unwrap().clone();
    assert!(shown.iter().any(|p| (1..100).contains(p)));
    assert_eq!(app.update.most.load(Ordering::SeqCst), 4);
    for pc in &pcs[1..] {
        assert_eq!(state(app, pc), PcState::Waiting);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delivery_can_be_stopped() {
    let (room, pcs) = setup(4, true).await;
    let app = &room.app;
    set_auto(app, true).unwrap();
    // By the administrator.
    let jobs = push(app, &ALL).unwrap();
    assert_eq!(jobs.len(), 3);
    stop(app).unwrap();
    deliver(app, jobs).await;
    assert_eq!(state(app, &pcs[1]), PcState::Outdated);
    assert!(!status(app).unwrap().auto && app.db.audit_rows("update_push").is_empty());
    // By a computer that ran the version and shows the old one again (V12C-01).
    let jobs = push(app, &ALL).unwrap();
    version(&room, &pcs[0], OLD);
    let shown = status(app).unwrap();
    assert!(shown.rolled_back && !shown.tested);
    assert_eq!(state(app, &pcs[0]), PcState::RolledBack);
    deliver(app, jobs).await;
    assert_eq!(state(app, &pcs[1]), PcState::Outdated);
    // One computer may still be tried by hand.
    push_now(app, &one(&pcs[1])).await;
    assert_eq!(state(app, &pcs[1]), PcState::Waiting);
}

#[tokio::test(flavor = "multi_thread")]
async fn automatic_delivery() {
    let (room, pcs) = setup(3, true).await;
    let app = &room.app;
    assert!(auto_jobs(app).unwrap().is_empty());
    set_auto(app, true).unwrap();
    forget(&room, &pcs[1]);
    forget(&room, &pcs[2]);
    assert!(auto_jobs(app).unwrap().is_empty());
    // Works also while the section is closed.
    app.admin.lock();
    room.see(&pcs[1]);
    let jobs = auto_jobs(app).unwrap();
    assert_eq!(jobs.len(), 1);
    deliver(app, jobs).await;
    assert_eq!(app.db.audit_rows("update_push")[0].0, pcs[1].pk.as_str());
    // It has the package, nothing is sent again.
    assert!(auto_jobs(app).unwrap().is_empty());

    // The last one took this version back: the package is broken for everybody.
    let counters = json!({"bad_versions": [NEXT]}).to_string();
    let file = linor_agent::state::state_file(&pcs[2].dir, COUNTERS_FILE);
    std::fs::write(file, counters).unwrap();
    room.see(&pcs[2]);
    deliver(app, auto_jobs(app).unwrap()).await;
    app.admin.unlock_for_test();
    let shown = status(app).unwrap();
    assert!(shown.rolled_back && !shown.auto && !shown.tested);
    assert_eq!(state(app, &pcs[2]), PcState::RolledBack);
    assert!(push(app, &one(&pcs[2])).unwrap().is_empty());
    let broken = "update_rolled_back";
    assert_eq!(push(app, &ALL).err().unwrap().code, broken);
    assert_eq!(set_auto(app, true).unwrap_err().code, broken);
    // The administrator may leave this computer out.
    go_on(app).unwrap();
    let shown = status(app).unwrap();
    assert!(!shown.rolled_back && shown.tested);
    push_now(app, &ALL).await;
    assert_eq!(state(app, &pcs[2]), PcState::RolledBack);
    set_auto(app, true).unwrap();
    app.db
        .set_meta(
            crate::db::M_UPDATE_BAD,
            &json!({"version": NEXT, "pcs": []}).to_string(),
        )
        .unwrap();
    // Known also after the package is chosen again; another version starts clean.
    load(app, &good(&room, NEXT)).unwrap();
    assert!(status(app).unwrap().rolled_back);
    load(app, &good(&room, "99.0.1")).unwrap();
    assert!(!status(app).unwrap().rolled_back);
    assert_eq!(state(app, &pcs[2]), PcState::Outdated);
}

#[tokio::test(flavor = "multi_thread")]
async fn refusals_are_shown() {
    let (room, pcs) = setup(1, false).await;
    let (app, pc) = (&room.app, &pcs[0]);
    let new_launcher = package(&room, &release_key(), NEXT, |m, _| {
        m.min_launcher = "9.0.0".into();
    });
    load(app, &new_launcher).unwrap();
    push_now(app, &one(pc)).await;
    let shown = pc_of(app, &pc.pk);
    let code = Some("update_need_setup".to_owned());
    assert_eq!((shown.state, shown.error), (PcState::Error, code));
    // The same answer would come again.
    app.db.set_meta("update_auto", "true").unwrap();
    assert!(auto_jobs(app).unwrap().is_empty());
    // By hand it may be tried again.
    assert_eq!(push(app, &one(pc)).unwrap().len(), 1);
}
