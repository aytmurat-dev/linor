//! Files with a simulated student UI (7.4.8).
mod common;

use common::{claim, code, next, ok, ui_until, TestAgent};
use linor_agent::commands::check_caller;
use linor_agent::conn::ConnCtx;
use linor_agent::ops::Via;
use linor_core::consts::ALPN_SESSION;
use linor_core::doc::Role;
use linor_core::proto::{ErrCode, Response, UiMsg};
use linor_core::tools::{CollectDone, CollectEvent, CollectFile, FILE_CHUNK};
use linor_net::frame::{read_bin, read_json, write_bin, write_json};
use linor_net::rpc::RpcClient;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::io::DuplexStream;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(10);

async fn lesson() -> (TestAgent, RpcClient) {
    let a = TestAgent::start(true, 60_000).await;
    let t = a.teacher("T", &[Role::Teacher]).await;
    let rpc = a.session(&t).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    (a, rpc)
}

fn re(rid: Uuid, msg: &str) -> UiMsg {
    UiMsg::Re {
        rid,
        ok: msg.is_empty(),
        msg: msg.into(),
        count: 9,
        skipped: 1,
    }
}

fn push_args(bytes: &[u8]) -> Value {
    json!({"name": "a.txt", "folder": "Dars", "size": bytes.len(),
        "sha256": hex::encode(Sha256::digest(bytes))})
}

/// Takes one file like the UI. Returns its bytes and whether it was committed.
async fn take(ui: &mut DuplexStream) -> (Vec<u8>, bool) {
    let save = |m: &UiMsg| match m {
        UiMsg::FileSave { rid, .. } => Some(*rid),
        _ => None,
    };
    let id = ui_until(ui, save).await;
    write_json(ui, &re(id, "")).await.unwrap();
    let mut all = Vec::new();
    loop {
        match next::<UiMsg>(ui).await {
            UiMsg::FileChunk { rid } if rid == id => all.extend(read_bin(ui).await.unwrap()),
            UiMsg::FileEnd { rid, commit } if rid == id => {
                if commit {
                    write_json(ui, &re(id, "")).await.unwrap();
                }
                return (all, commit);
            }
            _ => {}
        }
    }
}

async fn push(rpc: &RpcClient, args: &Value, bytes: &[u8]) -> Result<Value, ErrCode> {
    let mut upload = rpc.upload("files.push", args).await.unwrap();
    for chunk in bytes.chunks(FILE_CHUNK) {
        if !upload.send(chunk).await.unwrap() {
            break;
        }
    }
    let done = upload.finish::<Value>(WAIT).await;
    done.map_err(|e| e.remote_code().unwrap())
}

#[tokio::test]
async fn a_file_reaches_the_student() {
    let (a, rpc) = lesson().await;
    let bytes: Vec<u8> = (0..FILE_CHUNK * 2 + 7).map(|i| (i % 251) as u8).collect();
    let args = push_args(&bytes);
    assert_eq!(push(&rpc, &args, &bytes).await, Err(ErrCode::NotFound));
    let mut ui = a.ui().await;
    let (sent, taken) = tokio::join!(push(&rpc, &args, &bytes), take(&mut ui));
    assert_eq!(sent, Ok(json!({})));
    assert!(taken == (bytes.clone(), true));

    // Another hash, and fewer bytes than announced.
    let mut wrong = args.clone();
    wrong["sha256"] = json!("00");
    let (sent, (_, commit)) = tokio::join!(push(&rpc, &wrong, &bytes), take(&mut ui));
    assert_eq!((sent, commit), (Err(ErrCode::BadRequest), false));
    let short = &bytes[..FILE_CHUNK];
    let (sent, (_, commit)) = tokio::join!(push(&rpc, &args, short), take(&mut ui));
    assert_eq!((sent, commit), (Err(ErrCode::BadRequest), false));

    let events = a.events();
    let files: Vec<_> = events.iter().filter(|(kind, _)| kind == "file").collect();
    let detail = json!({"dir": "push", "name": "a.txt", "size": bytes.len()});
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].1, detail);
}

#[tokio::test]
async fn refused_files() {
    let (a, rpc) = lesson().await;
    let mut ui = a.ui().await;
    let args = push_args(b"abc");
    for (field, value, wanted) in [
        ("name", json!("../a"), ErrCode::BadRequest),
        ("folder", json!("a\\b"), ErrCode::BadRequest),
        ("size", json!(200 * 1024 * 1024 + 1), ErrCode::TooLarge),
    ] {
        let mut args = args.clone();
        args[field] = value;
        assert_eq!(push(&rpc, &args, b"").await, Err(wanted), "{field}");
    }
    a.platform.free.store((2 << 30) - 1, Ordering::SeqCst);
    assert_eq!(push(&rpc, &args, b"abc").await, Err(ErrCode::TooLarge));
    a.platform.free.store(2 << 30, Ordering::SeqCst);
    // The UI found a link in the place of the folder.
    let refuse = async {
        let save = |m: &UiMsg| match m {
            UiMsg::FileSave { rid, .. } => Some(*rid),
            _ => None,
        };
        let rid = ui_until(&mut ui, save).await;
        write_json(&mut ui, &re(rid, "unsafe_path")).await.unwrap();
    };
    let (sent, ()) = tokio::join!(push(&rpc, &args, b"abc"), refuse);
    assert_eq!(sent, Err(ErrCode::Forbidden));

    let over_net = ConnCtx {
        peer_pk: a.app.agent_pk(),
        holder_name: "T".into(),
        roles: vec![Role::Teacher],
        serial: Uuid::nil(),
        via: Via::Net,
        alpn: ALPN_SESSION,
        thumbs: std::sync::Arc::new(tokio::sync::watch::Sender::new(Uuid::nil())),
    };
    for op in ["files.push", "files.collect"] {
        let error = check_caller(&a.app, &over_net, op).unwrap_err();
        assert_eq!(error.code, ErrCode::LanOnly);
    }
}

async fn asked(ui: &mut DuplexStream) -> Uuid {
    let collect = |m: &UiMsg| match m {
        UiMsg::FileCollect { rid, folder } => Some((*rid, folder.clone())),
        _ => None,
    };
    let (rid, folder) = ui_until(ui, collect).await;
    assert_eq!(folder, "Topshiriq");
    rid
}

async fn give(ui: &mut DuplexStream, rid: Uuid, rel_path: &str, bytes: &[u8]) {
    let message = UiMsg::FileData {
        rid,
        rel_path: rel_path.into(),
        size: bytes.len() as u64,
    };
    write_json(ui, &message).await.unwrap();
    for chunk in bytes.chunks(FILE_CHUNK) {
        write_bin(ui, chunk).await.unwrap();
    }
}

#[tokio::test]
async fn works_are_collected() {
    let (a, rpc) = lesson().await;
    let args = json!({"folder": "Topshiriq"});
    assert_eq!(
        code(&rpc, "files.collect", args.clone()).await,
        ErrCode::NotFound
    );
    let mut ui = a.ui().await;
    let bad = json!({"folder": ".."});
    assert_eq!(code(&rpc, "files.collect", bad).await, ErrCode::BadRequest);
    let big: Vec<u8> = vec![7; FILE_CHUNK + 1];
    let student = async {
        let rid = asked(&mut ui).await;
        give(&mut ui, rid, "a/b.txt", &big).await;
        give(&mut ui, rid, "empty", b"").await;
        write_json(&mut ui, &re(rid, "")).await.unwrap();
    };
    let teacher = async {
        let open = rpc.open_stream::<Value>("files.collect", &args).await;
        let mut recv = open.unwrap().2;
        let file = |rel_path: &str, size| {
            let rel_path = rel_path.into();
            CollectEvent::File(CollectFile { rel_path, size })
        };
        let first: CollectEvent = read_json(&mut recv).await.unwrap();
        assert_eq!(first, file("a/b.txt", big.len() as u64));
        let mut bytes = read_bin(&mut recv).await.unwrap();
        bytes.extend(read_bin(&mut recv).await.unwrap());
        assert!(bytes == big);
        let second: CollectEvent = read_json(&mut recv).await.unwrap();
        assert_eq!(second, file("empty", 0));
        let done: CollectEvent = read_json(&mut recv).await.unwrap();
        // The agent counts itself.
        let counts = CollectDone {
            count: 2,
            skipped: 1,
        };
        assert_eq!(done, CollectEvent::Done(counts));
    };
    tokio::join!(student, teacher);
}

#[tokio::test]
async fn the_agent_does_not_trust_the_ui() {
    let (a, rpc) = lesson().await;
    let args = json!({"folder": "Topshiriq"});
    // A link in the place of the folder.
    let mut ui = a.ui().await;
    let refuse = async {
        let rid = asked(&mut ui).await;
        write_json(&mut ui, &re(rid, "unsafe_path")).await.unwrap();
    };
    let (refused, ()) = tokio::join!(code(&rpc, "files.collect", args.clone()), refuse);
    assert_eq!(refused, ErrCode::Forbidden);

    let error = async || {
        let open = rpc.open_stream::<Value>("files.collect", &args).await;
        let mut recv = open.unwrap().2;
        loop {
            let value: Value = read_json(&mut recv).await.unwrap();
            if value.get("ev").is_none() {
                let response: Response = serde_json::from_value(value).unwrap();
                return response.err.unwrap().code;
            }
        }
    };
    // Ways out of the folder.
    for path in ["../a", "/a", "C:/a", "a//b"] {
        let student = async {
            let rid = asked(&mut ui).await;
            give(&mut ui, rid, path, b"").await;
        };
        let (code, ()) = tokio::join!(error(), student);
        assert_eq!(code, ErrCode::Internal, "{path}");
    }
    // Too many files.
    let student = async {
        let rid = asked(&mut ui).await;
        for i in 0..=200 {
            give(&mut ui, rid, &format!("f{i}"), b"").await;
        }
    };
    let (many, ()) = tokio::join!(error(), student);
    assert_eq!(many, ErrCode::Internal);
    // More bytes than announced: the connection to the UI ends, too.
    let student = async {
        let rid = asked(&mut ui).await;
        let message = UiMsg::FileData {
            rid,
            rel_path: "a".into(),
            size: 2,
        };
        write_json(&mut ui, &message).await.unwrap();
        write_bin(&mut ui, b"abc").await.unwrap();
    };
    let (long, ()) = tokio::join!(async { error().await }, student);
    assert_eq!(long, ErrCode::Internal);
}
