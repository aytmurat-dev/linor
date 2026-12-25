//! Freezing with a simulated UWF (3.4–3.8).
mod common;

use common::{claim, code, ok, wait_for, FakePlatform, TestAgent};
use linor_agent::state::state_file;
use linor_core::consts::{COUNTERS_FILE, FROZEN_PROFILE_FILE, MAINT_REQUEST_FILE, TMP_DIR};
use linor_core::doc::{Role::Admin, Role::Teacher};
use linor_core::freeze::{UwfCmd, UwfStatus};
use linor_core::proto::{ErrCode, PowerAction, UiMsg};
use linor_core::updaters::{Task, Updaters};
use linor_net::rpc::RpcError;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use uuid::Uuid;

const LONG: u64 = 120_000;

fn uwf(frozen: bool) -> UwfStatus {
    UwfStatus {
        feature_enabled: true,
        current_enabled: frozen,
        next_enabled: frozen,
        volume_current: frozen,
        volume_next: frozen,
        max_mb: 8192,
        ..UwfStatus::off()
    }
}

fn updaters() -> Updaters {
    Updaters {
        tasks: vec![Task {
            path: "\\".into(),
            name: "GoogleUpdateX".into(),
            enabled: true,
        }],
        ..Updaters::default()
    }
}

async fn start(uwf: UwfStatus, updaters: Updaters, counters: Value) -> TestAgent {
    let platform = FakePlatform::default();
    *platform.uwf.lock().unwrap() = Some(uwf);
    *platform.updaters.lock().unwrap() = updaters;
    let a = TestAgent::start_on(true, LONG, platform, counters).await;
    let last_boot = || a.app.db.meta_get("last_boot").unwrap().is_some();
    wait_for("the start is not counted", last_boot).await;
    a
}

fn cmds(a: &TestAgent) -> Vec<UwfCmd> {
    a.platform.uwf_cmds.lock().unwrap().clone()
}

fn counters(a: &TestAgent) -> Value {
    let text = std::fs::read(state_file(&a.dir, COUNTERS_FILE)).unwrap();
    serde_json::from_slice(&text).unwrap()
}

fn freeze_modes(a: &TestAgent) -> Vec<String> {
    let rows = a.events().into_iter().filter(|(kind, _)| kind == "freeze");
    rows.map(|(_, d)| d["mode"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn without_the_feature() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("Admin", &[Admin]).await;
    let rpc = a.admin(&t).await;
    let got = ok(&rpc, "freeze.get", json!({})).await;
    assert_eq!(
        (&got["current"], &got["next"]),
        (&json!("unavailable"), &json!("unavailable"))
    );
    assert_eq!(got["disk_free_mb"], 1 << 20);
    let set = json!({"mode": "frozen"});
    assert_eq!(code(&rpc, "freeze.set", set).await, ErrCode::BadRequest);
    let hello = ok(&rpc, "hello", json!({})).await;
    assert!(!hello["caps"].as_array().unwrap().contains(&json!("freeze")));
    assert!(cmds(&a).is_empty());
}

#[tokio::test]
async fn freezing_and_thawing() {
    let a = start(uwf(false), updaters(), json!({"fail_mode": "open"})).await;
    let t = a.teacher("Admin", &[Admin]).await;
    let rpc = a.admin(&t).await;
    let hello = ok(&rpc, "hello", json!({})).await;
    assert!(hello["caps"].as_array().unwrap().contains(&json!("freeze")));
    let mut ui = a.app.ui.attach();

    ok(
        &rpc,
        "freeze.set",
        json!({"mode": "frozen", "reboot": true}),
    )
    .await;
    let list = cmds(&a);
    assert!(matches!(
        list[0],
        UwfCmd::Overlay {
            size_mb: 20_480,
            ..
        }
    ));
    let thresholds = UwfCmd::Thresholds {
        warn_mb: 14_336,
        crit_mb: 18_432,
    };
    assert_eq!(list[1..3], [thresholds, UwfCmd::ProtectVolume]);
    let excluded = |path: &str| list.contains(&UwfCmd::FileExclusion(path.into()));
    assert!(excluded(&a.dir.display().to_string()) && excluded(r"C:\LinorData"));
    assert_eq!(list.last(), Some(&UwfCmd::FilterEnable));
    assert_eq!(a.platform.prepared.load(Ordering::SeqCst), 1);
    assert_eq!(
        *a.platform.powers.lock().unwrap(),
        [(PowerAction::Restart, 30)]
    );
    let notice = ui.recv().await;
    assert!(matches!(notice, Some(UiMsg::Notice { code, params })
        if code == "reboot_soon" && params["seconds"] == "30"));
    let off = a.platform.updaters.lock().unwrap().clone();
    assert_eq!(
        (off.windows, off.store, off.tasks[0].enabled),
        (Some(1), Some(2), false)
    );
    let profile = state_file(&a.dir, FROZEN_PROFILE_FILE);
    assert!(profile.exists());
    let got = ok(&rpc, "freeze.get", json!({})).await;
    assert_eq!(
        (&got["current"], &got["next"]),
        (&json!("thawed"), &json!("frozen"))
    );

    let bad = json!({"mode": "thawed", "thaw_boots": 11});
    assert_eq!(code(&rpc, "freeze.set", bad).await, ErrCode::BadRequest);
    ok(
        &rpc,
        "freeze.set",
        json!({"mode": "thawed", "thaw_boots": 2}),
    )
    .await;
    assert_eq!(cmds(&a).last(), Some(&UwfCmd::FilterDisable));
    let status = ok(&rpc, "freeze.get", json!({})).await;
    assert_eq!(
        (&status["next"], &status["thaw_boots_left"]),
        (&json!("thawed"), &json!(2))
    );
    assert_eq!(counters(&a)["fail_mode"], "open");
    // The computer updates itself again.
    wait_for("the profile stays", || !profile.exists()).await;
    assert_eq!(*a.platform.updaters.lock().unwrap(), updaters());
    assert_eq!(freeze_modes(&a), ["frozen", "thawed"]);
}

#[tokio::test]
async fn thawed_starts_are_counted() {
    for (left, after, modes) in [(0, 0, 0), (1, 0, 1), (3, 2, 0)] {
        let mut thawed = uwf(false);
        thawed.volume_next = true;
        let a = start(
            thawed,
            Updaters::default(),
            json!({"thaw_boots_left": left}),
        )
        .await;
        assert_eq!(counters(&a)["thaw_boots_left"], after);
        assert_eq!(freeze_modes(&a).len(), modes);
        assert_eq!(cmds(&a).contains(&UwfCmd::FilterEnable), left == 1);
    }
    // A frozen computer does not count.
    let a = start(
        uwf(true),
        Updaters::default(),
        json!({"thaw_boots_left": 1}),
    )
    .await;
    assert_eq!(counters(&a)["thaw_boots_left"], 1);
}

#[tokio::test]
async fn profile_of_a_frozen_session_is_stored() {
    let mut off = updaters();
    off.store = Some(2);
    let a = start(uwf(true), off, json!({})).await;
    let done = || a.platform.updaters.lock().unwrap().windows == Some(1);
    wait_for("the profile is not applied", || {
        done() && !cmds(&a).is_empty()
    })
    .await;
    let key = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU";
    let commit = UwfCmd::RegistryCommit {
        key: key.into(),
        value: "NoAutoUpdate".into(),
    };
    // Only the value that had to be changed.
    assert_eq!(cmds(&a), [commit]);

    // Every session of a user is told once.
    let mut ui = a.app.ui.attach();
    for session in [1, 1, 2] {
        a.app.ui_ready(session);
    }
    let mut told = 0;
    while let Ok(msg) = ui.try_recv() {
        told += u32::from(matches!(msg, UiMsg::Notice { code, .. } if code == "frozen_info"));
    }
    assert_eq!(told, 2);
}

#[tokio::test]
async fn full_overlay_and_disk_are_reported() {
    let platform = FakePlatform::default();
    let mut full = uwf(true);
    full.used_mb = 6000;
    *platform.uwf.lock().unwrap() = Some(full);
    platform.free.store(4 << 30, Ordering::SeqCst);
    let a = TestAgent::start_on(true, LONG, platform, json!({})).await;
    let overlay = || {
        let rows = a.events().into_iter().filter(|(kind, _)| kind == "overlay");
        rows.map(|(_, d)| d).collect::<Vec<_>>()
    };
    wait_for("nothing is reported", || overlay().len() == 2).await;
    let row = |level: &str| json!({"level": level, "used_mb": 6000});
    assert_eq!(overlay(), [row("warning"), row("disk_low")]);
    // A teacher who connects later still learns it.
    let levels = a.app.overlay_now().into_iter().map(|e| e.level);
    assert_eq!(levels.collect::<Vec<_>>(), ["warning", "disk_low"]);
}

#[tokio::test]
async fn maintenance_window() {
    let a = start(uwf(true), Updaters::default(), json!({})).await;
    let t = a.teacher("Anna", &[Teacher, Admin]).await;
    let (rpc, admin) = (a.session(&t).await, a.admin(&t).await);
    let request = a.dir.join(TMP_DIR).join(MAINT_REQUEST_FILE);
    // `freeze.set` wakes the loop; the state does not change.
    let wake = json!({"mode": "frozen"});
    let ask = || std::fs::write(&request, "").unwrap();
    let servicing = || cmds(&a).contains(&UwfCmd::ServicingEnable);

    let lesson_id = Uuid::new_v4();
    ok(&rpc, "lesson.claim", claim(lesson_id, false)).await;
    ask();
    ok(&admin, "freeze.set", wake.clone()).await;
    wait_for("the request stays", || !request.exists()).await;
    ok(&rpc, "lesson.release", json!({ "lesson_id": lesson_id })).await;
    assert!(!servicing());

    // A request of an earlier night.
    ask();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 3600);
    let file = std::fs::File::options().write(true).open(&request).unwrap();
    file.set_modified(old).unwrap();
    drop(file);
    ok(&admin, "freeze.set", wake.clone()).await;
    wait_for("the old request stays", || !request.exists()).await;
    assert!(!servicing());

    ask();
    ok(&admin, "freeze.set", wake).await;
    let restart = [(PowerAction::Restart, 60)];
    let begun = || *a.platform.powers.lock().unwrap() == restart;
    wait_for("maintenance does not begin", begun).await;
    assert!(servicing());
    assert_eq!(counters(&a)["maint_state"], "servicing");
    let refused = rpc
        .call::<Value>("lesson.claim", &claim(lesson_id, true))
        .await;
    let Err(RpcError::Remote { code, extra, .. }) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(
        (code, &extra["owner_name"]),
        (ErrCode::Busy, &json!("maintenance"))
    );
}

#[tokio::test]
async fn maintenance_sessions() {
    let expected = json!({"maint_state": "servicing", "maint_started_ms": 1});
    let mut servicing = uwf(true);
    servicing.current_enabled = false;
    servicing.servicing = true;
    let mut off = updaters();
    (off.windows, off.store) = (Some(1), Some(2));
    let a = start(servicing, off, expected.clone()).await;
    let allowed = || a.platform.updaters.lock().unwrap().windows.is_none();
    wait_for("the updates stay off", allowed).await;
    assert!(a.app.in_maintenance());
    assert_eq!(counters(&a)["maint_state"], "servicing");

    let a = start(uwf(true), Updaters::default(), expected).await;
    assert_eq!(counters(&a)["maint_state"], "idle");
    assert_eq!(freeze_modes(&a), ["maintenance_done"]);
    assert!(!a.app.in_maintenance());
}

#[tokio::test]
async fn unknown_state_changes_nothing() {
    let platform = FakePlatform::default();
    *platform.uwf.lock().unwrap() = None;
    let counted = json!({"thaw_boots_left": 1});
    let a = TestAgent::start_on(true, LONG, platform, counted).await;
    let t = a.teacher("Admin", &[Admin]).await;
    let rpc = a.admin(&t).await;
    let got = ok(&rpc, "freeze.get", json!({})).await;
    assert_eq!(got["current"], "unavailable");
    assert_eq!(
        code(&rpc, "freeze.set", json!({"mode": "thawed"})).await,
        ErrCode::Internal
    );
    assert_eq!(counters(&a)["thaw_boots_left"], 1);
    assert!(a.app.db.meta_get("last_boot").unwrap().is_none());
}

/// Without the exclusion of its folder the agent would lose its state with every restart.
#[tokio::test]
async fn a_failed_preparation_does_not_freeze() {
    let a = start(uwf(false), Updaters::default(), json!({})).await;
    let folder = UwfCmd::FileExclusion(a.dir.display().to_string());
    *a.platform.uwf_failure.lock().unwrap() = Some(folder.clone());
    let t = a.teacher("Anna", &[Admin]).await;
    let admin = a.admin(&t).await;
    let set = json!({"mode": "frozen", "reboot": true});
    assert_eq!(code(&admin, "freeze.set", set).await, ErrCode::Internal);
    let done = cmds(&a);
    assert!(done.contains(&folder) && !done.contains(&UwfCmd::FilterEnable));
    assert!(a.platform.powers.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_maintenance_that_cannot_begin_lets_lessons_go_on() {
    let a = start(uwf(true), Updaters::default(), json!({})).await;
    *a.platform.uwf_failure.lock().unwrap() = Some(UwfCmd::ServicingEnable);
    let t = a.teacher("Anna", &[Teacher, Admin]).await;
    let (rpc, admin) = (a.session(&t).await, a.admin(&t).await);
    std::fs::write(a.dir.join(TMP_DIR).join(MAINT_REQUEST_FILE), "").unwrap();
    ok(&admin, "freeze.set", json!({"mode": "frozen"})).await;
    let asked = || cmds(&a).contains(&UwfCmd::ServicingEnable);
    wait_for("the maintenance is not tried", asked).await;
    wait_for("the state stays", || counters(&a)["maint_state"] == "idle").await;
    assert!(!a.app.in_maintenance() && a.platform.powers.lock().unwrap().is_empty());
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    // The restart would interrupt it (V12C-12).
    let now = json!({"mode": "thawed", "reboot": true});
    assert_eq!(code(&admin, "freeze.set", now).await, ErrCode::Busy);
}

#[tokio::test]
async fn an_overlay_needs_room() {
    let platform = FakePlatform::default();
    *platform.uwf.lock().unwrap() = Some(uwf(false));
    platform.free.store(7 << 30, Ordering::SeqCst);
    let a = TestAgent::start_on(true, LONG, platform, json!({})).await;
    let t = a.teacher("Anna", &[Admin]).await;
    let admin = a.admin(&t).await;
    let got = code(&admin, "freeze.set", json!({"mode": "frozen"})).await;
    assert_eq!(got, ErrCode::TooLarge);
    assert!(cmds(&a).is_empty());
}

#[tokio::test]
async fn an_overlay_that_is_always_full_thaws_the_computer() {
    for (before, thaws) in [(0, false), (1, true)] {
        let platform = FakePlatform::default();
        let mut full = uwf(true);
        full.used_mb = full.max_mb;
        *platform.uwf.lock().unwrap() = Some(full);
        let counted = json!({"overlay_early": before});
        let a = TestAgent::start_on(true, LONG, platform, counted).await;
        let restarts = || !a.platform.powers.lock().unwrap().is_empty();
        wait_for("the computer does not restart", restarts).await;
        assert_eq!(cmds(&a).contains(&UwfCmd::FilterDisable), thaws);
        assert_eq!(counters(&a)["overlay_early"], 1 - before);
    }
}
