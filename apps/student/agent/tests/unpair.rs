//! Taking the computer out of its room (8.5.1).
mod common;

use common::{code, ok, TestAgent};
use linor_agent::state::load;
use linor_agent::unpair::clean;
use linor_core::consts::{IDENTITY_FILE, STATE_DIR};
use linor_core::doc::Role::{Admin, Teacher};
use linor_core::proto::ErrCode;
use linor_core::time::now_ms;
use linor_store::Db;
use serde_json::json;
use std::cell::Cell;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

const OWN: [&str; 9] = [
    "membership.json",
    "policy_base.json",
    "policy_base.prev.json",
    "policy_lesson.json",
    "room.json",
    "roster.json",
    "upstream_dns.json",
    "lists/x.txt",
    "templates/x.json",
];

fn fill(state: &Path) {
    for name in OWN {
        let path = state.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        if !path.exists() {
            std::fs::write(path, r#"{"adapters":{},"saved_ms":0}"#).unwrap();
        }
    }
}

#[tokio::test]
async fn nothing_of_the_room_stays() {
    let mut a = TestAgent::start(true, 120_000).await;
    let boss = a.teacher("Boss", &[Teacher, Admin]).await;
    let session = a.session(&boss).await;
    let refused = code(&session, "agent.unpair", json!({})).await;
    assert_eq!(refused, ErrCode::Unsupported);
    a.put_policy(1, json!({})).await;
    let state = a.dir.join(STATE_DIR);
    fill(&state);

    // With its room the computer keeps everything.
    clean(&a.dir, &a.app.db, || panic!("DNS"));
    assert!(OWN.iter().all(|name| state.join(name).exists()));
    assert!(!a.events().is_empty());

    let admin = a.admin(&boss).await;
    ok(&admin, "agent.unpair", json!({})).await;
    tokio::time::timeout(Duration::from_secs(10), &mut a.task)
        .await
        .unwrap()
        .unwrap();
    assert!(a.app.update.restart.load(Ordering::SeqCst));
    assert!(!state.join("room.json").exists() && !state.join("membership.json").exists());

    // The next start. The servers stay known until the setting is restored.
    let dns = state.join("upstream_dns.json");
    clean(&a.dir, &a.app.db, || anyhow::bail!("test failure"));
    assert!(dns.exists());
    let restored = Cell::new(0);
    for _ in 0..2 {
        clean(&a.dir, &a.app.db, || {
            restored.set(restored.get() + 1);
            Ok(())
        });
    }
    assert_eq!(restored.get(), 1);
    assert!(a.events().is_empty());
    assert!(!OWN.iter().any(|name| state.join(name).exists()));
    assert!(!state.join("lists").exists() && !state.join("templates").exists());
    let loaded = load(&a.dir, now_ms()).unwrap();
    assert!(loaded.room.is_none() && loaded.policy.is_none());
    assert!(state.join(IDENTITY_FILE).exists());
    assert_eq!(loaded.identity.public(), a.app.agent_pk());
}

#[test]
fn a_damaged_room_file_is_not_an_order() {
    let dir = std::env::temp_dir().join(format!("linor-unpair-{}", uuid::Uuid::new_v4()));
    let state = dir.join(STATE_DIR);
    fill(&state);
    std::fs::remove_file(state.join("room.json")).unwrap();
    let db = Db::open(&dir.join("log.sqlite")).unwrap();
    clean(&dir, &db, || panic!("DNS"));
    drop(db);
    assert!(state.join("policy_base.json").exists());
    std::fs::remove_dir_all(dir).unwrap();
}
