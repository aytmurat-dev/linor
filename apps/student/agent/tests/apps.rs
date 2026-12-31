//! Forbidden programs (5.6.2).
mod common;

use common::{claim, ok, wait_for, TestAgent};
use linor_agent::events::Event;
use linor_core::doc::Role::Teacher;
use linor_core::proto::UiMsg;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn forbidden_programs_are_closed() {
    let a = TestAgent::start(true, 120_000).await;
    let programs = |list: &[(u32, &str)]| {
        let list = list.iter().map(|(p, n)| (*p, (*n).to_owned())).collect();
        *a.platform.programs.lock().unwrap() = list;
    };
    let running = || {
        let list = a.platform.programs.lock().unwrap();
        list.iter().map(|(pid, _)| *pid).collect::<Vec<_>>()
    };
    let mut ui = a.app.ui.attach();
    let mut events = a.app.events.subscribe();
    // The teacher hears at once what was closed, and whether the lesson can allow it.
    let mut told = move || {
        let found = std::iter::from_fn(|| events.try_recv().ok());
        let found = found.filter_map(|event| match event {
            Event::Blocked(b) => Some((b.host, b.rule)),
            _ => None,
        });
        found.collect::<Vec<_>>()
    };
    programs(&[
        (1, "Telegram.exe"),
        (2, "chrome.exe"),
        (3, "telegram.exe"),
        (4, "game.exe"),
    ]);
    let settings = json!({"apps": {"deny_exe": ["telegram.exe"]}});
    a.put_policy(1, settings).await;
    wait_for("the programs stay", || running() == [2, 4]).await;
    wait_for("no row", || {
        a.events().iter().any(|(kind, _)| kind == "app_block")
    })
    .await;
    let rows = a.events();
    let rows: Vec<_> = rows.iter().filter(|(k, _)| k == "app_block").collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, json!({"exe": "telegram.exe", "source": "guard"}));
    let shown = loop {
        if let Some(UiMsg::Notice { code, params }) = ui.recv().await {
            break (code, params);
        }
    };
    assert_eq!(shown.0, "app_blocked");
    assert_eq!(shown.1["app"], "telegram.exe");
    assert_eq!(told(), [("telegram.exe".into(), "app_base".into())]);

    // The lesson adds its own.
    let teacher = a.teacher("T", &[Teacher]).await;
    let rpc = a.session(&teacher).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let layer = json!({"layer": {"block_exe": ["game.exe"]}});
    ok(&rpc, "guard.lesson.apply", layer).await;
    wait_for("the game stays", || running() == [2]).await;
    let told = std::cell::RefCell::new(told);
    wait_for("the teacher is not told", || {
        told.borrow_mut()() == [("game.exe".to_owned(), "app".to_owned())]
    })
    .await;

    // Only some programs: the one in front that is not among them ends.
    programs(&[(1, "Paint.exe"), (2, "chrome.exe"), (3, "explorer.exe")]);
    let layer = json!({"layer": {"only_exe": true, "allow_exe": ["paint.exe"]}});
    ok(&rpc, "guard.lesson.apply", layer).await;
    let front = |exe: &str| a.app.window_changed(exe.into(), String::new());
    front("paint.exe");
    front("explorer.exe");
    front("chrome.exe");
    wait_for("the browser stays", || running() == [1, 3]).await;
}
