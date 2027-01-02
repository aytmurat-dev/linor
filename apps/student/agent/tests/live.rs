//! Log and live state (2.6).
mod common;

use common::{claim, code, ok, wait_for, TestAgent};
use linor_agent::commands::dispatch;
use linor_agent::conn::ConnCtx;
use linor_agent::dns::handler::Rules;
use linor_agent::ops::Via;
use linor_core::consts::{ALPN_SESSION, LOG_PULL_NET_MAX, MAX_EVENT_STREAMS};
use linor_core::doc::Role::Teacher;
use linor_core::proto::{AgentEvent, ErrCode, StatusData};
use linor_net::frame::read_json;
use linor_net::iroh::endpoint::RecvStream;
use linor_net::rpc::RpcClient;
use serde_json::{json, Value};
use std::time::Duration;
use uuid::Uuid;

const LONG: u64 = 120_000;

/// What the DNS server does for one query.
fn visit(a: &TestAgent, host: &str) {
    let decision = a.app.guard.engine().unwrap().decide(host);
    a.app.seen(host, &decision);
}

fn rows(a: &TestAgent, kind: &str) -> Vec<Value> {
    a.app.db.flush().unwrap();
    let rows = a.app.db.events_after(0, 5000).unwrap();
    rows.into_iter()
        .filter(|r| r.kind == kind)
        .map(|r| {
            let detail = r.detail.map(|d| serde_json::from_str::<Value>(&d).unwrap());
            json!([r.host, detail])
        })
        .collect()
}

async fn subscribe(rpc: &RpcClient) -> RecvStream {
    let (_, _, recv) = rpc
        .open_stream::<Value>("events.sub", &json!({}))
        .await
        .unwrap();
    recv
}

async fn next(recv: &mut RecvStream) -> AgentEvent {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(8), read_json(recv));
        let event = frame.await.expect("no event").unwrap();
        // Every stream begins with the state of the hand.
        if !matches!(event, AgentEvent::Hand(_)) {
            return event;
        }
    }
}

async fn next_status(recv: &mut RecvStream) -> StatusData {
    match next(recv).await {
        AgentEvent::Status(status) => *status,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn hosts_in_the_log() {
    let a = TestAgent::start(true, LONG).await;
    a.put_policy(1, json!({"guard": {"block": ["bad.com"]}}))
        .await;
    for _ in 0..3 {
        visit(&a, "good.com");
        visit(&a, "x.bad.com");
    }
    assert_eq!(rows(&a, "dns_ok"), [json!(["good.com", null])]);
    let block = json!(["x.bad.com", {"rule": "base"}]);
    assert_eq!(rows(&a, "dns_block"), std::slice::from_ref(&block));
    a.clock.advance(10_000);
    visit(&a, "good.com");
    visit(&a, "x.bad.com");
    assert_eq!(rows(&a, "dns_ok").len(), 1);
    assert_eq!(rows(&a, "dns_block"), [block.clone(), block]);

    // Without site names only the refused ones are written.
    a.put_policy(
        2,
        json!({"guard": {"block": ["bad.com"]}, "logs": {"sites": false}}),
    )
    .await;
    visit(&a, "new.com");
    visit(&a, "y.bad.com");
    assert_eq!(rows(&a, "dns_ok").len(), 1);
    assert_eq!(rows(&a, "dns_block").len(), 3);
}

#[tokio::test]
async fn everything_open_in_the_log() {
    let a = TestAgent::start(true, LONG).await;
    a.put_policy(1, json!({})).await;
    let open = |exes: &[&str]| {
        a.app
            .programs_changed(exes.iter().map(ToString::to_string).collect());
    };
    let apps = || -> Vec<Value> {
        let rows = rows(&a, "open").into_iter();
        rows.map(|row| row[1]["apps"].clone()).collect()
    };
    // Nothing is open, and the programs of Windows do not count.
    a.app.tick();
    open(&["explorer.exe"]);
    assert!(apps().is_empty());
    open(&["word.exe", "explorer.exe", "chrome.exe"]);
    // The next change waits for five seconds, and of several ones the last is written.
    open(&["word.exe"]);
    open(&["telegram.exe", "word.exe"]);
    a.app.tick();
    assert_eq!(apps(), [json!(["chrome.exe", "word.exe"])]);
    a.clock.advance(5_000);
    a.app.tick();
    a.app.tick();
    assert_eq!(apps()[1..], [json!(["telegram.exe", "word.exe"])]);
    // The same list comes again for a student who came meanwhile, but not in a pause.
    a.clock.advance(240_000);
    a.app.tick();
    assert_eq!(apps().len(), 3);
    a.app.idle_changed(true);
    a.clock.advance(240_000);
    a.app.tick();
    assert_eq!(apps().len(), 3);
    a.app.idle_changed(false);
    a.app.tick();
    assert_eq!(apps().len(), 4);
    a.put_policy(2, json!({"logs": {"apps": false}})).await;
    a.clock.advance(240_000);
    a.app.tick();
    a.app.tick();
    assert_eq!(apps()[4..], [json!([])]);
}

#[tokio::test]
async fn windows_in_the_log_and_in_guard_now() {
    let a = TestAgent::start(true, LONG).await;
    a.put_policy(1, json!({})).await;
    let t = a.teacher("A", &[Teacher]).await;
    let rpc = a.session(&t).await;
    let empty = ok(&rpc, "guard.now", json!({})).await;
    assert_eq!(empty, json!({"active": null, "hosts": []}));

    let now = a.app.clock.now_ms();
    a.app.window_changed("chrome.exe".into(), "ў".repeat(200));
    visit(&a, "a.com");
    let live = ok(&rpc, "guard.now", json!({})).await;
    assert_eq!(
        live,
        json!({
            "active": {"exe": "chrome.exe", "title": "ў".repeat(200), "since_ms": now},
            "hosts": [{"ts_ms": now, "host": "a.com", "action": "allow"}]
        })
    );
    assert_eq!(
        rows(&a, "app"),
        [json!([null, {"exe": "chrome.exe", "title": "ў".repeat(120)}])]
    );

    a.put_policy(2, json!({"logs": {"titles": false}})).await;
    a.clock.advance(5_000);
    a.app.window_changed("notepad.exe".into(), "maxfiy".into());
    let status = ok(&rpc, "status.get", json!({})).await;
    assert_eq!(status["active"], json!({"exe": "notepad.exe", "title": ""}));
    let last = rows(&a, "app").pop().unwrap();
    assert_eq!(last, json!([null, {"exe": "notepad.exe", "title": ""}]));

    // A long work in one window is written again; a pause ends it, and then it begins anew.
    a.clock.advance(240_000);
    a.app.tick();
    assert_eq!(rows(&a, "app").len(), 3);
    a.app.idle_changed(true);
    assert_eq!(rows(&a, "app_end").len(), 1);
    a.clock.advance(240_000);
    a.app.tick();
    assert_eq!(rows(&a, "app").len(), 3);
    a.app.idle_changed(false);
    a.app.tick();
    assert_eq!(rows(&a, "app").len(), 4);

    a.put_policy(3, json!({"logs": {"apps": false}})).await;
    a.clock.advance(5_000);
    a.app.window_changed("calc.exe".into(), String::new());
    assert_eq!(rows(&a, "app").len(), 4);
    a.app.helper_gone();
    let status = ok(&rpc, "status.get", json!({})).await;
    assert_eq!(status["active"], Value::Null);
}

#[tokio::test]
async fn stream_sends_the_state_and_refused_hosts() {
    let a = TestAgent::start(true, LONG).await;
    a.put_policy(1, json!({"guard": {"block": ["bad.com"]}}))
        .await;
    let t = a.teacher("A", &[Teacher]).await;
    let rpc = a.session(&t).await;
    let mut recv = subscribe(&rpc).await;
    let status = next_status(&mut recv).await;
    assert_eq!((status.locked, status.guard.base_serial), (false, 1));

    visit(&a, "bad.com");
    visit(&a, "bad.com");
    let AgentEvent::Blocked(blocked) = next(&mut recv).await else {
        panic!("a refused host is expected");
    };
    assert_eq!(
        (blocked.host.as_str(), blocked.rule.as_str()),
        ("bad.com", "base")
    );

    // Several changes at once arrive as one status, soon.
    let start = std::time::Instant::now();
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    ok(&rpc, "lock.set", json!({"on": true})).await;
    let status = next_status(&mut recv).await;
    assert!(status.locked && status.lesson.is_some());
    assert!(start.elapsed() < Duration::from_secs(2));
    // Then nothing changes and the regular one comes.
    next_status(&mut recv).await;
    assert!(start.elapsed() > Duration::from_secs(4));
}

#[tokio::test]
async fn four_streams_at_most() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[Teacher]).await;
    let rpc = a.session(&t).await;
    let mut open = Vec::new();
    for _ in 0..MAX_EVENT_STREAMS {
        open.push(subscribe(&rpc).await);
    }
    assert_eq!(code(&rpc, "events.sub", json!({})).await, ErrCode::Busy);
    // The owner of the lesson needs no place.
    let owner = a.teacher("B", &[Teacher]).await;
    let owner = a.session(&owner).await;
    ok(&owner, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    subscribe(&owner).await;
    // A closed stream frees its place.
    open.pop();
    wait_for("the place stays taken", || {
        a.app.streams.available_permits() == 1
    })
    .await;
    subscribe(&rpc).await;
}

#[tokio::test]
async fn log_is_read_in_pages() {
    let a = TestAgent::start(true, LONG).await;
    let t = a.teacher("A", &[Teacher]).await;
    let rpc = a.session(&t).await;
    for i in 0..1200 {
        a.app
            .db
            .log_event("dns_ok", Some(&format!("h{i}.com")), None);
    }
    a.app.db.flush().unwrap();
    let pull = |after_id: i64, limit: u32| json!({"after_id": after_id, "limit": limit});
    let page = ok(&rpc, "log.pull", pull(0, 1000)).await;
    assert_eq!(page["events"].as_array().unwrap().len(), 1000);
    assert_eq!(page["events"][0]["host"], "h0.com");
    let last = page["last_id"].as_i64().unwrap();
    let page = ok(&rpc, "log.pull", pull(last, 1000)).await;
    assert_eq!(page["events"].as_array().unwrap().len(), 200);
    assert_eq!(page["events"][0]["id"], last + 1);
    let last = page["last_id"].as_i64().unwrap();
    let page = ok(&rpc, "log.pull", pull(last, 1000)).await;
    assert_eq!(
        (&page["events"], &page["last_id"]),
        (&json!([]), &json!(last))
    );
    assert_eq!(page["newest_id"], last);

    for limit in [0, 5001] {
        let got = code(&rpc, "log.pull", pull(0, limit)).await;
        assert_eq!(got, ErrCode::BadRequest);
    }
    let net = ConnCtx {
        peer_pk: t.key.public(),
        holder_name: "A".into(),
        roles: vec![Teacher],
        serial: Uuid::nil(),
        via: Via::Net,
        alpn: ALPN_SESSION,
        not_after_ms: i64::MAX,
        demo_id: None,
        log_told: Default::default(),
        thumbs: std::sync::Arc::default(),
    };
    // Over the internet only for the owner of the lesson.
    for op in ["log.pull", "guard.now"] {
        let refused = dispatch(&a.app, &net, op, pull(0, 5000)).await;
        assert_eq!(refused.unwrap_err().code, ErrCode::NotOwner);
    }
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let page = dispatch(&a.app, &net, "log.pull", pull(0, 5000)).await;
    let page = page.unwrap()["events"].as_array().unwrap().len();
    assert_eq!(page, LOG_PULL_NET_MAX as usize);
}
