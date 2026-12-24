//! AppLocker policy of the computer and its events (5.6.6-5.6.8).
mod common;

use common::{claim, ok, TestAgent};
use linor_agent::applocker::Applocker;
use linor_core::consts::{APPLOCKER_LOG_MS, APPLOCKER_READ_MS, APPLOCKER_UI_TRIES};
use linor_core::doc::Role::Teacher;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use uuid::Uuid;

const SHARED: &str = r"%OSDRIVE%\LinorData\*";

fn apps(mode: &str) -> Value {
    json!({"apps": {"applocker": mode, "allow_paths": ["D:\\Dars\\"]}})
}

/// The policies that were set since the last call; `None` removes it.
fn set(a: &TestAgent) -> Vec<Option<String>> {
    std::mem::take(&mut *a.platform.applocker.lock().unwrap())
}

#[tokio::test]
async fn policy_follows_the_room_and_the_lesson() {
    let a = TestAgent::start(true, 120_000).await;
    let (mut state, now) = (Applocker::default(), Instant::now());
    // An old policy of this program must go even without a policy of the room.
    state.step(&a.app, now);
    state.step(&a.app, now);
    assert_eq!(set(&a), [None]);

    a.put_policy(1, apps("enforce")).await;
    state.step(&a.app, now);
    state.step(&a.app, now);
    let list = set(&a);
    let [Some(xml)] = &list[..] else {
        panic!("{list:?}")
    };
    assert!(xml.contains("\"Enabled\"") && xml.contains(r"D:\Dars\*") && !xml.contains(SHARED));

    let teacher = a.teacher("T", &[Teacher]).await;
    let rpc = a.session(&teacher).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let layer = json!({"layer": {"dev_mode": true}});
    ok(&rpc, "guard.lesson.apply", layer).await;
    state.step(&a.app, now);
    assert!(set(&a)[0].as_ref().unwrap().contains(SHARED));
    ok(&rpc, "guard.lesson.clear", json!({})).await;
    state.step(&a.app, now);
    assert_eq!(set(&a), [Some(xml.clone())]);

    // The room does not let the teacher use the mode.
    let mut settings = apps("enforce");
    settings["lesson"] = json!({"may_dev_mode": false});
    a.put_policy(2, settings).await;
    let layer = json!({"layer": {"dev_mode": true}});
    ok(&rpc, "guard.lesson.apply", layer).await;
    state.step(&a.app, now);
    assert!(set(&a).is_empty());

    a.put_policy(3, apps("off")).await;
    state.step(&a.app, now);
    assert_eq!(set(&a), [None]);
}

#[tokio::test]
async fn a_blocked_student_ui_ends_the_enforcement() {
    let a = TestAgent::start(true, 120_000).await;
    let (mut state, now) = (Applocker::default(), Instant::now());
    a.put_policy(1, apps("enforce")).await;
    state.step(&a.app, now);
    set(&a);
    a.app
        .ui_blocked
        .store(APPLOCKER_UI_TRIES - 1, Ordering::SeqCst);
    state.step(&a.app, now);
    assert!(set(&a).is_empty());
    a.app.ui_blocked.store(APPLOCKER_UI_TRIES, Ordering::SeqCst);
    state.step(&a.app, now);
    state.step(&a.app, now);
    let list = set(&a);
    assert_eq!(list.len(), 1);
    assert!(list[0].as_ref().unwrap().contains("\"AuditOnly\""));
    // The administrator corrects the policy.
    a.put_policy(2, apps("enforce")).await;
    state.step(&a.app, now);
    assert!(set(&a)[0].as_ref().unwrap().contains("\"Enabled\""));
}

#[tokio::test]
async fn a_failed_change_is_repeated_later() {
    let a = TestAgent::start(true, 120_000).await;
    let (mut state, now) = (Applocker::default(), Instant::now());
    a.platform.applocker_failures.store(1, Ordering::SeqCst);
    state.step(&a.app, now);
    state.step(&a.app, now);
    assert!(set(&a).is_empty());
    state.step(&a.app, now + Duration::from_secs(1));
    assert_eq!(set(&a), [None]);
}

#[tokio::test]
async fn stopped_programs_are_logged() {
    let a = TestAgent::start(true, 120_000).await;
    let (mut state, now) = (Applocker::default(), Instant::now());
    let happen = |paths: &[&str]| {
        let mut list = a.platform.applocker_events.lock().unwrap();
        list.extend(paths.iter().map(|p| (*p).to_owned()));
    };
    let logged = || {
        let rows = a.events().into_iter().filter(|(k, _)| k == "app_block");
        rows.map(|(_, detail)| detail).collect::<Vec<_>>()
    };
    let later = |n: u32| now + Duration::from_millis(APPLOCKER_READ_MS) * n;
    happen(&[r"C:\old.exe"]);
    a.put_policy(1, apps("audit")).await;
    state.step(&a.app, now);
    happen(&[
        r"C:\Users\S\Game.exe",
        r"C:\Users\S\GAME.exe",
        r"C:\Users\S\AppData\Local\Temp\__PSScriptPolicyTest_ab1.cd2.ps1",
    ]);
    state.step(&a.app, now);
    assert!(logged().is_empty());
    state.step(&a.app, later(1));
    let row = json!({"exe": r"C:\Users\S\Game.exe", "source": "applocker"});
    assert_eq!(logged(), std::slice::from_ref(&row));
    happen(&[r"C:\Users\S\Game.exe"]);
    state.step(&a.app, later(2));
    assert_eq!(logged().len(), 1);
    a.clock.advance(APPLOCKER_LOG_MS);
    happen(&[r"C:\Users\S\Game.exe"]);
    state.step(&a.app, later(3));
    assert_eq!(logged(), [row.clone(), row]);
}
