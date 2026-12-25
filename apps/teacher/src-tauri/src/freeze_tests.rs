//! The freeze sheet against real agent cores with a simulated UWF (3.7.8).

use crate::engine::{Link, PcInfo};
use crate::freeze::{set, status, PcFreeze};
use crate::lesson_tests::{Pc, Room, ALL};
use crate::{app::App, lesson, lesson::Targets};
use linor_agent::events::Event;
use linor_core::consts::{DISK_LOW_MB, MAINT_REQUEST_FILE, TMP_DIR};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::freeze::{Level, UwfStatus};
use linor_core::proto::{
    FreezeGetData, FreezeMode, FreezeSetArgs, FreezeState, LessonState, OverlayEvent, PowerAction,
    StatusData,
};
use linor_core::time::now_ms;
use serde_json::{json, Value};
use std::time::Duration;
use uuid::Uuid;

const FREEZE: FreezeSetArgs = FreezeSetArgs {
    mode: FreezeMode::Frozen,
    thaw_boots: 0,
    reboot: false,
};

fn uwf(frozen: bool, used_mb: u64) -> UwfStatus {
    UwfStatus {
        feature_enabled: true,
        current_enabled: frozen,
        next_enabled: frozen,
        volume_current: frozen,
        volume_next: frozen,
        max_mb: 1000,
        used_mb,
        ..UwfStatus::off()
    }
}

fn simulate(pc: &Pc, uwf: Option<UwfStatus>) {
    *pc.platform.uwf.lock().unwrap() = uwf;
}

async fn row(room: &Room, pc: &Pc) -> PcFreeze {
    room.see(pc);
    let rows = status(&room.app, room.room_id).await.unwrap();
    rows.into_iter().find(|r| r.agent_pk == pc.pk).unwrap()
}

async fn set_error(room: &Room, pc: &Pc, args: &FreezeSetArgs) -> Option<String> {
    room.see(pc);
    let one = Targets::Some(vec![pc.pk.clone()]);
    let results = set(&room.app, room.room_id, &one, args).await.unwrap();
    assert!(results.len() == 1 && results[0].agent_pk == pc.pk);
    results[0].error.clone()
}

fn audit(app: &App) -> Vec<(String, Value)> {
    let rows = app.db.audit_rows("freeze_set").into_iter();
    rows.map(|(pk, detail)| (pk, serde_json::from_str(&detail).unwrap()))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn freezing_and_thawing() {
    let room = Room::new().await;
    let pc1 = room.add("PC-01").await;
    let pc2 = room.add("PC-02").await;
    simulate(&pc1, Some(uwf(false, 0)));

    let before = row(&room, &pc1).await;
    let data = before.data.unwrap();
    assert_eq!(
        (data.current, data.next),
        (FreezeState::Thawed, FreezeState::Thawed)
    );
    assert_eq!(data.disk_free_mb, 1 << 20);
    assert!(before.online && before.first && before.error.is_none());
    let off = row(&room, &pc2).await.data.unwrap();
    assert_eq!(off.current, FreezeState::Unavailable);

    // The whole room; Windows of the second computer has no such feature.
    room.see(&pc1);
    room.see(&pc2);
    let now = FreezeSetArgs {
        reboot: true,
        ..FREEZE
    };
    let results = set(&room.app, room.room_id, &ALL, &now).await.unwrap();
    let errors: Vec<_> = results.iter().map(|r| r.error.as_deref()).collect();
    assert_eq!(errors, [None, Some("freeze_unavailable")]);
    assert_eq!(*pc1.platform.power.lock().unwrap(), [PowerAction::Restart]);
    let frozen = json!({"mode": "frozen", "thaw_boots": 0, "reboot": true});
    assert_eq!(audit(&room.app), [(pc1.pk.to_string(), frozen)]);
    let after = row(&room, &pc1).await;
    assert_eq!(after.data.unwrap().next, FreezeState::Frozen);
    assert!(!after.first && row(&room, &pc2).await.first);

    // A restart would stop the lesson; without it the change is allowed (V12C-12).
    lesson::start(&room.app, room.room_id, None).await.unwrap();
    let error = set_error(&room, &pc1, &now).await;
    assert_eq!(error.as_deref(), Some("lesson_active"));
    let failed = room.app.db.audit_rows("freeze_failed");
    assert_eq!(failed.last().unwrap().1, "lesson_active");
    assert_eq!(room.app.db.audit_rows("freeze_ask").len(), 3);
    lesson::end(&room.app).await.unwrap();

    let thaw = FreezeSetArgs {
        mode: FreezeMode::Thawed,
        thaw_boots: 3,
        reboot: false,
    };
    assert_eq!(set_error(&room, &pc1, &thaw).await, None);
    let thawed = row(&room, &pc1).await;
    let data = thawed.data.unwrap();
    assert_eq!((data.next, data.thaw_boots_left), (FreezeState::Thawed, 3));
    // It was frozen once, so the checklist does not come back.
    assert!(!thawed.first);
    assert_eq!(audit(&room.app)[1].1["thaw_boots"], 3);
    assert_eq!(pc1.platform.power.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn refusals() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    simulate(&pc, None);
    assert_eq!(
        set_error(&room, &pc, &FREEZE).await.as_deref(),
        Some("internal")
    );
    let many = FreezeSetArgs {
        mode: FreezeMode::Thawed,
        thaw_boots: 11,
        reboot: false,
    };
    let app = &room.app;
    let error = set(app, room.room_id, &ALL, &many).await.unwrap_err();
    assert_eq!(error.code, "bad_request");

    pc.stop().await;
    app.engine.state().seen.clear();
    let results = set(app, room.room_id, &ALL, &FREEZE).await.unwrap();
    assert_eq!(results[0].error.as_deref(), Some("offline"));
    let rows = status(app, room.room_id).await.unwrap();
    assert!(!rows[0].online && rows[0].data.is_none() && rows[0].error.is_none());
    assert!(audit(app).is_empty());

    app.admin.lock();
    let error = set(app, room.room_id, &ALL, &FREEZE).await.unwrap_err();
    assert_eq!(error.code, "admin_locked");
    let error = status(app, room.room_id).await.unwrap_err();
    assert_eq!(error.code, "admin_locked");
}

#[tokio::test(flavor = "multi_thread")]
async fn marks_of_the_card() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected && !p.frozen)
        .await;
    simulate(&pc, Some(uwf(true, 750)));
    row(&room, &pc).await;
    room.wait_pcs("frozen", |p| p.frozen).await;
    // The computer measures only every few minutes, so its events are sent from here.
    for level in ["critical", "disk_low"] {
        let _ = pc.app.events.send(Event::Overlay(overlay(level)));
    }
    let marks = |p: &PcInfo| (p.frozen, p.overlay, p.disk_low);
    room.wait_pcs("marks", |p| marks(p) == (true, Level::Critical, true))
        .await;

    // A better measurement ends them.
    simulate(&pc, Some(uwf(true, 100)));
    row(&room, &pc).await;
    assert_eq!(marks(&room.snapshot().pcs[0]), (true, Level::Normal, false));
}

fn link_status(value: Value) -> StatusData {
    let mut all = json!({"pc_name": "PC-01", "agent_ver": "", "uptime_ms": 0, "user": null,
        "locked": false, "lesson": null});
    let part = value.as_object().unwrap().clone();
    all.as_object_mut().unwrap().extend(part);
    serde_json::from_value(all).unwrap()
}

fn overlay(level: &str) -> OverlayEvent {
    OverlayEvent {
        used_mb: 0,
        max_mb: 0,
        level: level.into(),
    }
}

#[test]
fn end_of_the_marks() {
    let me = KeyPair::generate().unwrap().public();
    let mut link = Link::default();
    let hour = 3_600_000;
    let state = |uptime: i64, current: &str| {
        link_status(json!({"uptime_ms": uptime,
            "freeze": {"current": current, "next": "frozen", "thaw_boots_left": 0}}))
    };
    let mark = |link: &mut Link| {
        link.overlay_event(&overlay("critical"));
        link.overlay_event(&overlay("disk_low"));
        link.overlay_event(&overlay("later version"));
    };
    link.status(state(hour, "frozen"), &me);
    mark(&mut link);
    // A lost connection does not end them: the computer does not repeat its events.
    link.disconnect();
    link.status(state(hour, "frozen"), &me);
    assert!(link.frozen && link.overlay == Level::Critical && link.disk_low);
    link.status(state(1_000, "frozen"), &me);
    assert!(link.overlay == Level::Normal && !link.disk_low);
    mark(&mut link);
    link.status(state(1_000, "thawed"), &me);
    assert!(!link.frozen && link.overlay == Level::Normal && link.disk_low);

    // The computer keeps its level until five points under the limit.
    let limits = Default::default();
    let mut measure = |used_mb: u64, disk_free_mb: u64| {
        let data = json!({"current": "frozen", "next": "frozen", "thaw_boots_left": 0,
            "overlay": {"type": "disk", "max_mb": 100, "used_mb": used_mb},
            "disk_free_mb": disk_free_mb});
        let data: FreezeGetData = serde_json::from_value(data).unwrap();
        link.measured(&data, &limits);
        (link.overlay, link.disk_low)
    };
    assert_eq!(measure(71, DISK_LOW_MB + 1), (Level::Warning, true));
    assert_eq!(measure(67, DISK_LOW_MB * 2), (Level::Warning, false));
    assert_eq!(measure(60, DISK_LOW_MB - 1), (Level::Normal, true));
}

#[tokio::test(flavor = "multi_thread")]
async fn maintenance_is_not_a_foreign_lesson() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    let busy = |owner: &str| LessonState {
        lesson_id: Uuid::nil(),
        owner_pk: Pk::from_bytes(&[0; 32]),
        owner_name: owner.into(),
        until_ms: now_ms(),
    };
    let me = room.app.teacher.public();
    let mut link = Link::default();
    link.refused_lesson(busy("maintenance"));
    // The status tells nothing about it, so the text would blink.
    link.status(link_status(json!({})), &me);
    assert!(link.busy.is_some());
    link.refused_lesson(busy("Karim"));
    link.status(link_status(json!({})), &me);
    assert!(link.busy.is_none());

    let refuse = |owner: &str| {
        let mut state = room.app.engine.state();
        state
            .links
            .get_mut(&pc.pk)
            .unwrap()
            .refused_lesson(busy(owner));
    };
    refuse("maintenance");
    let shown = room.snapshot();
    assert_eq!(shown.pcs[0].busy_owner.as_deref(), Some("maintenance"));
    assert!(shown.lesson.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn lesson_begins_without_a_computer_in_maintenance() {
    let room = Room::new().await;
    let pc1 = room.add("PC-01").await;
    let pc2 = room.add("PC-02").await;
    room.wait_pcs("connected", |p| p.connected).await;
    simulate(&pc2, Some(uwf(true, 0)));
    std::fs::create_dir_all(pc2.dir.join(TMP_DIR)).unwrap();
    std::fs::write(pc2.dir.join(TMP_DIR).join(MAINT_REQUEST_FILE), "").unwrap();
    // Wakes the loop of the computer.
    assert_eq!(set_error(&room, &pc2, &FREEZE).await, None);
    for _ in 0..200 {
        if pc2.app.in_maintenance() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(pc2.app.in_maintenance());

    lesson::start(&room.app, room.room_id, None).await.unwrap();
    let locks = room.snapshot().pcs;
    assert_eq!(locks[0].busy_owner, None);
    assert_eq!(locks[1].busy_owner.as_deref(), Some("maintenance"));
    assert!(pc1.app.inner().lesson.is_some() && pc2.app.inner().lesson.is_none());
    lesson::end(&room.app).await.unwrap();
}
