//! Browser extension (Stage 5.2).

mod common;

use common::*;
use linor_agent::nmh::serve_browser;
use linor_core::doc::Role;
use linor_core::policy::base::GuardMode;
use linor_core::policy::Action;
use linor_core::proto::{AgentEvent, NmhMsg};
use linor_net::frame::{read_json, write_json};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::DuplexStream;
use uuid::Uuid;

fn browser(a: &TestAgent) -> DuplexStream {
    let (ours, theirs) = tokio::io::duplex(1 << 16);
    let app = a.app.clone();
    tokio::spawn(async move { serve_browser(&app, theirs).await });
    ours
}

async fn read(pipe: &mut DuplexStream) -> NmhMsg {
    tokio::time::timeout(Duration::from_secs(8), read_json(pipe))
        .await
        .expect("no message")
        .unwrap()
}

/// `(version, mode, block)`
async fn rules(pipe: &mut DuplexStream) -> (u32, GuardMode, Vec<String>) {
    match read(pipe).await {
        NmhMsg::Rules {
            version,
            mode,
            block,
            allow,
            lang,
            tabs,
        } => {
            assert!(tabs);
            assert!(allow.is_empty() && !lang.is_empty());
            (
                version,
                mode,
                block.iter().map(ToString::to_string).collect(),
            )
        }
        other => panic!("{other:?}"),
    }
}

async fn check(pipe: &mut DuplexStream, host: &str, path: &str) -> (bool, Action, String) {
    let rid = Uuid::new_v4();
    write_json(
        pipe,
        &json!({"t": "check", "rid": rid, "host": host, "path": path}),
    )
    .await
    .unwrap();
    match read(pipe).await {
        NmhMsg::Re {
            rid: re,
            ok,
            action,
            reason,
        } => {
            assert_eq!(re, rid);
            (ok, action, reason)
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn rules_and_decisions() {
    let a = TestAgent::start(true, 60_000).await;
    let mut pipe = browser(&a);
    write_json(
        &mut pipe,
        &json!({"t": "hello", "browser": "chrome", "ext_ver": "1"}),
    )
    .await
    .unwrap();
    let (first, mode, block) = rules(&mut pipe).await;
    assert_eq!((mode, block.len()), (GuardMode::Blocklist, 0));
    assert_eq!(check(&mut pipe, "a.uz", "/").await.1, Action::Allow);

    a.put_policy(
        1,
        json!({"guard": {"block": ["youtube.com/shorts", "bad.uz"], "hard": ["worst.uz"]}}),
    )
    .await;
    let (second, _, block) = rules(&mut pipe).await;
    assert!(second > first);
    assert_eq!(block, ["youtube.com/shorts"]);

    let allow = (true, Action::Allow, String::new());
    let block = |reason: &str| (true, Action::Block, reason.to_owned());
    for (host, path, expected) in [
        ("www.youtube.com", "/", allow.clone()),
        ("www.youtube.com", "/shorts/1", block("path")),
        ("WWW.youtube.com.", "/Shorts", block("path")),
        ("bad.uz", "/", block("base")),
        ("x.worst.uz", "/a", block("hard")),
        ("localhost", "/", allow.clone()),
        ("a b", "/", (false, Action::Allow, String::new())),
    ] {
        assert_eq!(check(&mut pipe, host, path).await, expected, "{host}{path}");
    }

    a.put_policy(
        2,
        json!({"guard": {"mode": "allowlist", "allow": ["a.uz"]}}),
    )
    .await;
    assert_eq!(rules(&mut pipe).await.1, GuardMode::Allowlist);
    assert_eq!(check(&mut pipe, "b.uz", "/").await, block("base_allowlist"));
    // The rules of DNS do not reach an address without a name, the extension does.
    assert_eq!(
        check(&mut pipe, "93.184.216.34", "/").await,
        block("base_allowlist")
    );
    assert_eq!(check(&mut pipe, "127.0.0.1", "/").await, allow);
    assert_eq!(check(&mut pipe, "server.lan", "/").await, allow);
}

#[tokio::test]
async fn a_browser_without_the_extension_is_reported() {
    let a = TestAgent::start(true, 60_000).await;
    a.put_policy(1, json!({"guard": {"block": ["youtube.com/shorts"]}}))
        .await;
    a.app.window_changed("chrome.exe".into(), String::new());
    let reported = || a.app.problems().contains(&"extension".to_owned());
    for _ in 0..200 {
        if reported() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(reported());
    let mut pipe = browser(&a);
    let hello = json!({"t": "hello", "browser": "chrome", "ext_ver": "1"});
    write_json(&mut pipe, &hello).await.unwrap();
    wait_for("still reported", || !reported()).await;
    // Another program in front is no browser.
    drop(pipe);
    a.app.window_changed("notepad.exe".into(), String::new());
    assert!(!reported());
}

#[tokio::test]
async fn the_open_sites() {
    let a = TestAgent::start(true, 60_000).await;
    let sites = || {
        let status = a.app.open_sites();
        (status.0.unwrap_or_default(), status.1.join(" "))
    };
    let (mut chrome, mut edge) = (browser(&a), browser(&a));
    for (pipe, name, front, hosts) in [
        (&mut chrome, "chrome", "b.uz", vec!["a.uz", "B.uz", "a b"]),
        (&mut edge, "edge", "", vec!["c.uz", "a.uz"]),
    ] {
        let hello = json!({"t": "hello", "browser": name, "ext_ver": "1"});
        write_json(pipe, &hello).await.unwrap();
        let tabs = json!({"t": "tabs", "front": front, "hosts": hosts});
        write_json(pipe, &tabs).await.unwrap();
        rules(pipe).await;
        check(pipe, "a.uz", "/").await;
    }
    // Another program is in front.
    assert_eq!(sites(), (String::new(), "a.uz b.uz c.uz".into()));
    a.app.window_changed("chrome.exe".into(), String::new());
    assert_eq!(sites(), ("b.uz".into(), "b.uz a.uz c.uz".into()));
    a.app.window_changed("msedge.exe".into(), String::new());
    assert_eq!(sites().0, "");
    drop(chrome);
    wait_for("the sites stay", || sites().1 == "c.uz a.uz").await;
}

#[tokio::test]
async fn pages_in_the_log() {
    let a = TestAgent::start(true, 60_000).await;
    let mut pipe = browser(&a);
    let page = |tab: i64, path: &str| {
        json!({"t": "page", "host": "a.uz", "path": path, "title": "T".repeat(500),
               "tab_id": tab, "ts_ms": 1, "active": true})
    };
    let logged = |a: &TestAgent| -> Vec<Value> {
        let events = a.events();
        events
            .into_iter()
            .filter(|(k, _)| k == "page")
            .map(|(_, d)| d)
            .collect()
    };
    a.put_policy(1, json!({"logs": {"sites": false}})).await;
    write_json(&mut pipe, &page(1, "/hidden")).await.unwrap();
    check_barrier(&mut pipe).await;
    assert!(logged(&a).is_empty());

    a.put_policy(2, json!({"logs": {"sites": true, "titles": true}}))
        .await;
    let mut pipe = browser(&a);
    for (tab, path) in [(1, "/x?secret=1"), (1, "/x"), (2, "/x"), (1, "/y")] {
        write_json(&mut pipe, &page(tab, path)).await.unwrap();
    }
    write_json(&mut pipe, &json!({"t": "later_version", "x": 1}))
        .await
        .unwrap();
    check_barrier(&mut pipe).await;
    let rows = logged(&a);
    let paths: Vec<_> = rows.iter().map(|d| d["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["/x", "/x", "/y"]);
    assert_eq!(rows[0]["title"].as_str().unwrap().len(), 120);

    // A page that loads behind, and then the student goes to it.
    let mut behind = page(3, "/z");
    behind["active"] = false.into();
    write_json(&mut pipe, &behind).await.unwrap();
    write_json(&mut pipe, &page(3, "/z")).await.unwrap();
    let tabs = json!({"t": "tabs", "front": "a.uz", "hosts": ["b.uz", "a.uz"]});
    write_json(&mut pipe, &tabs).await.unwrap();
    assert!(check(&mut pipe, "a.uz", "/").await.0);
    let rows = logged(&a);
    let told: Vec<_> = rows[3..].iter().map(|d| &d["behind"]).collect();
    assert_eq!(told, [&json!(true), &Value::Null]);
    let events = a.events();
    let open = events.iter().find(|(kind, _)| kind == "open").unwrap();
    assert_eq!(open.1, json!({"apps": [], "sites": ["a.uz", "b.uz"]}));
}

/// Everything sent before was handled when the answer arrives.
async fn check_barrier(pipe: &mut DuplexStream) {
    write_json(
        pipe,
        &json!({"t": "hello", "browser": "edge", "ext_ver": "1"}),
    )
    .await
    .unwrap();
    rules(pipe).await;
    assert!(check(pipe, "a.uz", "/").await.0);
}

#[tokio::test]
async fn access_requests_reach_the_teacher() {
    let a = TestAgent::start(true, 60_000).await;
    let teacher = a.teacher("T", &[Role::Teacher]).await;
    let rpc = a.session(&teacher).await;
    let (_, _, mut events) = rpc
        .open_stream::<Value>("events.sub", &json!({}))
        .await
        .unwrap();
    let guard = json!({"guard": {"block": ["bad.uz", "part.uz/x", "uz"]}});
    a.put_policy(1, guard).await;
    let mut pipe = browser(&a);
    let hello = json!({"t": "hello", "browser": "chrome", "ext_ver": "1"});
    write_json(&mut pipe, &hello).await.unwrap();
    rules(&mut pipe).await;
    // Without a lesson nobody gets the request, and the student has to know it.
    assert!(!request(&mut pipe, "bad.uz").await);
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    for (host, sent) in [
        ("Bad.uz", true),
        ("bad.uz", true),
        ("b/ad", false),
        ("open.com", false),
        ("uz", false),
        ("part.uz", true),
    ] {
        assert_eq!(request(&mut pipe, host).await, sent, "{host}");
    }
    let mut hosts = Vec::new();
    while hosts.len() < 2 {
        let event = tokio::time::timeout(Duration::from_secs(8), read_json(&mut events));
        if let AgentEvent::AccessRequest(request) = event.await.expect("no event").unwrap() {
            hosts.push(request.host);
        }
    }
    assert_eq!(hosts, ["bad.uz", "part.uz"]);
}

async fn request(pipe: &mut DuplexStream, host: &str) -> bool {
    let ask = json!({"t": "request_access", "rid": Uuid::new_v4(), "host": host});
    write_json(pipe, &ask).await.unwrap();
    match read_json(pipe).await.unwrap() {
        NmhMsg::Re { ok, .. } => ok,
        other => panic!("{other:?}"),
    }
}
