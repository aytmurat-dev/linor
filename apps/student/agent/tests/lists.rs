//! Receiving category lists (5.4.4, 5.4.5).
mod common;

use common::{code, wait_for, TestAgent};
use linor_agent::state::state_file;
use linor_core::consts::{LISTS_DIR, LIST_MAX_BYTES};
use linor_core::crypto::sha256_hex;
use linor_core::doc::{Role::Admin, Role::Teacher};
use linor_core::lists::build_fst;
use linor_core::policy::Action;
use linor_core::proto::ErrCode;
use linor_net::rpc::{RpcClient, RpcError};
use serde_json::{json, Value};
use std::time::Duration;

fn list(domains: &[&str]) -> Vec<u8> {
    build_fst(domains.iter().map(|d| (*d).to_owned()).collect()).unwrap()
}

fn args(name: &str, bytes: &[u8], count: usize) -> Value {
    json!({"name": name, "size": bytes.len(), "sha256": sha256_hex(bytes), "count": count})
}

async fn put(rpc: &RpcClient, args: &Value, bytes: &[u8]) -> Result<(), ErrCode> {
    let mut upload = rpc.upload("lists.put", args).await.unwrap();
    for chunk in bytes.chunks(20) {
        if !upload.send(chunk).await.unwrap() {
            break;
        }
    }
    match upload.finish::<Value>(Duration::from_secs(20)).await {
        Err(RpcError::Remote { code, .. }) => Err(code),
        reply => {
            reply.unwrap();
            Ok(())
        }
    }
}

fn action(a: &TestAgent, host: &str) -> Action {
    a.app.guard.engine().unwrap().decide(host).action
}

#[tokio::test]
async fn a_list_blocks_after_it_arrives() {
    let a = TestAgent::start(true, 120_000).await;
    let t = a.teacher("Admin", &[Admin]).await;
    let rpc = a.admin(&t).await;
    let settings = json!({"guard": {"categories": {"games": "hard", "ai": "off"}}});
    a.put_policy(1, settings).await;
    // Without a file the category is empty.
    assert_eq!(action(&a, "www.poki.com"), Action::Allow);

    let first = list(&["poki.com", "y8.com"]);
    put(&rpc, &args("games", &first, 2), &first).await.unwrap();
    assert_eq!(action(&a, "www.poki.com"), Action::Block);
    assert_eq!(action(&a, "notpoki.com"), Action::Allow);

    // A newer file replaces the old one.
    let second = list(&["friv.com"]);
    put(&rpc, &args("games", &second, 1), &second)
        .await
        .unwrap();
    assert_eq!(action(&a, "poki.com"), Action::Allow);
    assert_eq!(action(&a, "friv.com"), Action::Block);

    // A list may come before the policy that uses it.
    let ai = list(&["chat.example.com"]);
    put(&rpc, &args("ai", &ai, 1), &ai).await.unwrap();
    assert_eq!(action(&a, "chat.example.com"), Action::Allow);
    a.put_policy(2, json!({"guard": {"categories": {"ai": "block"}}}))
        .await;
    assert_eq!(action(&a, "chat.example.com"), Action::Block);
    assert_eq!(action(&a, "friv.com"), Action::Allow);
}

#[tokio::test]
async fn wrong_lists_leave_nothing() {
    let a = TestAgent::start(true, 120_000).await;
    let t = a.teacher("Admin", &[Admin, Teacher]).await;
    let rpc = a.admin(&t).await;
    let good = list(&["poki.com", "y8.com"]);
    let bad = |code| Err::<(), _>(code);

    for name in ["", "Games", "../games", "a/b", "a.b"] {
        let refused = put(&rpc, &args(name, &good, 2), &good).await;
        assert_eq!(refused, bad(ErrCode::BadRequest), "{name}");
    }
    let mut large = args("games", &good, 2);
    large["size"] = json!(LIST_MAX_BYTES + 1);
    assert_eq!(put(&rpc, &large, &good).await, bad(ErrCode::TooLarge));

    let count = args("games", &good, 3);
    let hash = args("games", b"other", 2);
    let text = b"not a list".to_vec();
    let mut short = args("games", &good, 2);
    short["size"] = json!(good.len() - 1);
    for (args, bytes) in [
        (count, &good),
        (hash, &good),
        (args("games", &text, 2), &text),
        (short, &good),
    ] {
        assert_eq!(put(&rpc, &args, bytes).await, bad(ErrCode::BadRequest));
    }
    let dir = state_file(&a.dir, LISTS_DIR);
    let empty = || std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_none());
    wait_for("a file stays", empty).await;

    let session = a.session(&t).await;
    let refused = code(&session, "membership.put", json!({})).await;
    assert_eq!(refused, ErrCode::Unsupported);
    // A teacher brings only the content that the signed policy names.
    let named = args("games", &good, 2);
    let forbidden = bad(ErrCode::Forbidden);
    assert_eq!(put(&session, &named, &good).await, forbidden);
    let settings = json!({"guard": {"categories": {"games": "hard"}},
        "lists": {"games": named["sha256"]}});
    a.put_policy(1, settings).await;
    let empty = list(&["x.uz"]);
    let other = args("games", &empty, 1);
    assert_eq!(put(&session, &other, &empty).await, forbidden);
    // An administrator too: an emptied list would open the category without a new policy.
    assert_eq!(put(&rpc, &other, &empty).await, forbidden);
    put(&session, &named, &good).await.unwrap();
    assert_eq!(action(&a, "poki.com"), Action::Block);
}
