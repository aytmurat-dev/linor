//! Restrictions of Windows and the picture of the room (Phase 11), on a computer that is not
//! real.
mod common;

use common::{claim, code, ok, wait_for, TestAgent};
use linor_agent::desktop::Desktop;
use linor_agent::pipes::serve_ui;
use linor_core::consts::{PUBLIC_DIR, WALLPAPER_AHEAD_MS, WALLPAPER_MAX_BYTES};
use linor_core::crypto::sha256_hex;
use linor_core::doc::Role::{Admin, Teacher};
use linor_core::proto::{ErrCode, UiMsg};
use linor_core::restrict::ActiveUser;
use linor_net::frame::{read_bin, read_json, write_json};
use linor_net::rpc::{RpcClient, RpcError};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::time::timeout;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(10);

fn user(sid: &str, admin: bool) -> Option<ActiveUser> {
    let sid = sid.into();
    Some(ActiveUser { sid, admin })
}

fn logs_on(a: &TestAgent, session: u32, user: Option<ActiveUser>) {
    *a.platform.user.lock().unwrap() = user;
    a.app.session_changed(Some(session));
}

/// Names of the values that were set last, and for whom.
fn restricted(a: &TestAgent) -> (Option<String>, Vec<&'static str>) {
    let list = a.platform.restricted.lock().unwrap();
    let (sid, wanted) = list.last().cloned().unwrap_or_default();
    (sid, wanted.iter().map(|(place, _)| place.name).collect())
}

fn has(a: &TestAgent, problem: &str) -> bool {
    a.app.problems().iter().any(|p| p == problem)
}

fn jpeg(mark: u8) -> Vec<u8> {
    vec![
        0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 9, 0, 16, 1, 1, 0x11, 0, mark,
    ]
}

fn args(bytes: &[u8], set_ms: i64) -> Value {
    json!({
        "sha256": sha256_hex(bytes), "size": bytes.len(), "set_ms": set_ms, "style": "fill",
        "by": "A",
    })
}

async fn set(rpc: &RpcClient, args: Value, bytes: &[u8]) -> Result<Value, (ErrCode, String)> {
    let mut upload = rpc.upload("wallpaper.set", &args).await.unwrap();
    if !bytes.is_empty() {
        upload.send(bytes).await.unwrap();
    }
    match upload.finish(WAIT).await {
        Err(RpcError::Remote { code, msg, .. }) => Err((code, msg)),
        reply => Ok(reply.unwrap()),
    }
}

fn files(a: &TestAgent) -> usize {
    std::fs::read_dir(a.dir.join(PUBLIC_DIR)).map_or(0, Iterator::count)
}

#[tokio::test(flavor = "multi_thread")]
async fn students_are_restricted_and_administrators_are_not() {
    let a = TestAgent::start(true, 60_000).await;
    logs_on(&a, 1, user("S-1", false));
    wait_for("nothing is wanted", || {
        restricted(&a) == (Some("S-1".into()), vec![])
    })
    .await;
    let windows = json!({"wallpaper_locked": true, "installs_locked": true});
    a.put_policy(1, json!({ "windows": windows })).await;
    let all = [
        "NoChangingWallPaper",
        "NoThemesTab",
        "ConsentPromptBehaviorUser",
    ];
    wait_for("the policy", || restricted(&a).1 == all).await;

    // The own values of an administrator come back; what is about students in general stays.
    logs_on(&a, 2, user("S-2", true));
    let only = (Some("S-2".to_owned()), vec!["ConsentPromptBehaviorUser"]);
    wait_for("an administrator", || restricted(&a) == only).await;
    // Nobody learns here: this is somebody who looks after the computer.
    a.app.tick();
    assert!(!has(&a, "student_admin"));
    let t = a.teacher("A", &[Teacher]).await;
    ok(
        &a.session(&t).await,
        "lesson.claim",
        claim(Uuid::new_v4(), false),
    )
    .await;
    wait_for("the warning", || has(&a, "student_admin")).await;
    logs_on(&a, 3, user("S-1", false));
    wait_for("a student", || !has(&a, "student_admin")).await;

    a.platform.foreign.store(true, Ordering::SeqCst);
    a.app.desktop.wake.notify_one();
    wait_for("the school decides", || has(&a, "group_policy")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_newest_picture_stays() {
    let a = TestAgent::start(true, 60_000).await;
    logs_on(&a, 1, user("S-1", false));
    let (mut ui, theirs) = tokio::io::duplex(1 << 20);
    let (app, rx) = (a.app.clone(), a.app.ui.attach());
    tokio::spawn(async move { serve_ui(&app, theirs, rx).await.map_err(|_| ()) });
    let ready = UiMsg::Ready { session_id: 1 };
    write_json(&mut ui, &ready).await.unwrap();
    // A message may come twice: a new UI is told everything again.
    let mut last = None;
    let mut desktop = async || loop {
        let msg = timeout(WAIT, read_json(&mut ui)).await.unwrap().unwrap();
        if let UiMsg::Desktop { path, locked, .. } = msg {
            let next = (path, locked);
            if last.as_ref() != Some(&next) {
                last = Some(next.clone());
                return next;
            }
        }
    };
    assert_eq!(desktop().await, (String::new(), false));

    let t = a.teacher("A", &[Teacher, Admin]).await;
    let rpc = a.session(&t).await;
    let (one, two) = (jpeg(1), jpeg(2));
    let now = a.app.clock.now_ms();
    // Only the owner of the lesson.
    let refused = set(&rpc, args(&one, now), &one).await.unwrap_err();
    assert_eq!(refused.0, ErrCode::NotOwner);
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    set(&rpc, args(&one, now), &one).await.unwrap();
    let first = desktop().await.0;
    assert!(first.contains(&sha256_hex(&one)) && std::path::Path::new(&first).exists());
    let status = ok(&rpc, "status.get", json!({})).await;
    assert_eq!(status["wallpaper"], args(&one, now));

    // An older one, the same one, and one from a clock that runs ahead.
    for at in [now - 1, now] {
        let refused = set(&rpc, args(&two, at), &two).await.unwrap_err();
        assert_eq!(refused.0, ErrCode::Conflict);
    }
    let ahead = now + WALLPAPER_AHEAD_MS + 1;
    let refused = set(&rpc, args(&two, ahead), &two).await.unwrap_err();
    assert_eq!(refused, (ErrCode::BadRequest, "clock".into()));
    // Damaged on the way, not a picture, and too large.
    let refused = set(&rpc, args(&two, now + 1), &one).await.unwrap_err();
    assert_eq!(refused.0, ErrCode::BadRequest);
    let text = b"GIF89a....";
    let refused = set(&rpc, args(text, now + 1), text).await.unwrap_err();
    assert_eq!(refused, (ErrCode::BadRequest, "not a picture".into()));
    let mut large = args(&two, now + 1);
    large["size"] = json!(WALLPAPER_MAX_BYTES + 1);
    assert_eq!(
        set(&rpc, large, &[]).await.unwrap_err().0,
        ErrCode::BadRequest
    );
    assert_eq!(files(&a), 1);

    // Another computer of the room can have it.
    let (_, _send, mut recv) = rpc
        .open_stream::<Value>("wallpaper.get", &json!({}))
        .await
        .unwrap();
    assert_eq!(read_bin(&mut recv).await.unwrap(), one);

    set(&rpc, args(&two, now + 1), &two).await.unwrap();
    assert!(desktop().await.0.contains(&sha256_hex(&two)));
    // It is known after a restart too.
    let stored = Desktop::load(&a.dir).wallpaper().unwrap();
    assert_eq!(stored.sha256, sha256_hex(&two));

    a.put_policy(1, json!({"windows": {"wallpaper_locked": true}}))
        .await;
    assert!(desktop().await.1);
    wait_for("its path in the policy", || {
        restricted(&a).1.contains(&"WallpaperStyle")
    })
    .await;

    // Taken away: everybody has the own picture again.
    let mut nothing = args(&two, now + 2);
    (nothing["sha256"], nothing["size"]) = (json!(""), json!(0));
    set(&rpc, nothing, &[]).await.unwrap();
    assert_eq!(desktop().await, (String::new(), true));
    assert_eq!(
        code(&rpc, "wallpaper.get", json!({})).await,
        ErrCode::NotFound
    );
}
