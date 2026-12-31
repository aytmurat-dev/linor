//! Files of the teacher and works of the student (7.4), with a fake student UI on the pipe.
mod common;

use common::{claim, ok, TestAgent};
use linor_agent::pipes::serve_ui;
use linor_core::consts::{
    ALPN_SESSION, COLLECT_MAX_BYTES, COLLECT_MAX_FILES, DISK_MIN_FREE, FILE_MAX_BYTES,
};
use linor_core::doc::Role::Teacher;
use linor_core::proto::{CollectEvent, ErrCode, UiMsg};
use linor_net::frame::{read_bin, read_json, write_bin, write_json, FrameError};
use linor_net::rpc::{RpcClient, RpcError};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::io::DuplexStream;
use tokio::time::timeout;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(5);

fn code<T: std::fmt::Debug>(result: Result<T, RpcError>) -> ErrCode {
    result.unwrap_err().remote_code().unwrap()
}

struct Room {
    a: TestAgent,
    _teacher: common::Teacher,
    rpc: RpcClient,
}

impl Room {
    async fn new() -> Self {
        let a = TestAgent::start(true, 60_000).await;
        let t = a.teacher("A", &[Teacher]).await;
        let (rpc, _) = a.hello(&t, ALPN_SESSION).await.unwrap();
        ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
        Self {
            a,
            _teacher: t,
            rpc,
        }
    }

    fn ui(&self) -> Ui {
        let (ours, theirs) = tokio::io::duplex(1 << 20);
        let app = self.a.app.clone();
        let rx = app.ui.attach();
        tokio::spawn(async move { serve_ui(&app, theirs, rx).await.map_err(|_| ()) });
        Ui(ours)
    }

    async fn push(&self, args: Value, frames: &[&[u8]]) -> Result<Value, RpcError> {
        let mut upload = self.rpc.upload("files.push", &args).await?;
        for frame in frames {
            upload.send(frame).await?;
        }
        upload.finish(WAIT).await
    }

    /// The names of the files and whether the end came.
    async fn collect(&self) -> Result<(Vec<(String, Vec<u8>)>, Option<u32>), RpcError> {
        let args = json!({"folder": "Topshiriq"});
        let (_, _send, mut recv) = self
            .rpc
            .open_stream::<Value>("files.collect", &args)
            .await?;
        let mut files = Vec::new();
        loop {
            let event = timeout(WAIT, read_json(&mut recv)).await.unwrap();
            match event {
                Ok(CollectEvent::File { rel_path, size }) => {
                    let mut bytes = Vec::new();
                    while (bytes.len() as u64) < size {
                        match read_bin(&mut recv).await {
                            Ok(part) => bytes.extend(part),
                            Err(_) => return Ok((files, None)),
                        }
                    }
                    files.push((rel_path, bytes));
                }
                Ok(CollectEvent::Done { skipped, .. }) => return Ok((files, Some(skipped))),
                Err(FrameError::Eof) => return Ok((files, None)),
                Err(e) => panic!("{e}"),
            }
        }
    }

    fn logged(&self) -> Vec<Value> {
        let events = self.a.events().into_iter();
        events
            .filter(|(k, _)| k == "file")
            .map(|(_, d)| d)
            .collect()
    }
}

struct Ui(DuplexStream);

impl Ui {
    async fn next(&mut self) -> UiMsg {
        loop {
            let msg = timeout(WAIT, read_json(&mut self.0)).await.unwrap();
            let msg = msg.unwrap();
            if !matches!(
                msg,
                UiMsg::Tray { .. } | UiMsg::Config(_) | UiMsg::FileNext { .. }
            ) {
                return msg;
            }
        }
    }

    async fn send(&mut self, msg: UiMsg) {
        write_json(&mut self.0, &msg).await.unwrap();
    }

    async fn re(&mut self, rid: Uuid, msg: &str, skipped: u32) {
        self.send(UiMsg::Re {
            rid,
            ok: msg.is_empty(),
            msg: msg.into(),
            count: 0,
            skipped,
        })
        .await;
    }

    /// Answers `file.save` and returns the bytes and `commit`.
    async fn save(&mut self) -> (Vec<u8>, bool) {
        let UiMsg::FileSave { rid, name, .. } = self.next().await else {
            panic!("file.save expected");
        };
        assert_eq!(name, "a.txt");
        self.re(rid, "", 0).await;
        let mut bytes = Vec::new();
        loop {
            match self.next().await {
                UiMsg::FileChunk { rid: r } if r == rid => {
                    bytes.extend(read_bin(&mut self.0).await.unwrap());
                }
                UiMsg::FileEnd { rid: r, commit } if r == rid => {
                    self.re(rid, "", 0).await;
                    return (bytes, commit);
                }
                other => panic!("{other:?}"),
            }
        }
    }

    async fn asked(&mut self) -> Uuid {
        match self.next().await {
            UiMsg::FileCollect { rid, folder, .. } if folder == "Topshiriq" => rid,
            other => panic!("{other:?}"),
        }
    }

    async fn file(&mut self, rid: Uuid, rel_path: &str, size: u64) {
        let rel_path = rel_path.into();
        self.send(UiMsg::FileData {
            rid,
            rel_path,
            size,
        })
        .await;
    }

    /// Waits until the agent wants more.
    async fn passed(&mut self, rid: Uuid) {
        loop {
            let msg = timeout(WAIT, read_json(&mut self.0)).await.unwrap();
            if matches!(msg.unwrap(), UiMsg::FileNext { rid: r } if r == rid) {
                return;
            }
        }
    }

    async fn bytes(&mut self, rid: Uuid, bytes: &[u8]) {
        self.send(UiMsg::FileChunk { rid }).await;
        write_bin(&mut self.0, bytes).await.unwrap();
    }
}

fn args(text: &str) -> Value {
    let sha256 = hex::encode(Sha256::digest(text));
    json!({"name": "a.txt", "folder": "Dars", "size": text.len(), "sha256": sha256})
}

fn with(name: &str, value: Value) -> Value {
    let mut args = args("salom");
    args[name] = value;
    args
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_goes_to_the_student() {
    let room = Room::new().await;
    let refused = room.push(args("salom"), &[b"salom"]).await;
    assert_eq!(code(refused), ErrCode::NotFound);

    let mut ui = room.ui();
    let frames: [&[u8]; 2] = [b"sal", b"om"];
    let (done, saved) = tokio::join!(room.push(args("salom"), &frames), ui.save());
    done.unwrap();
    assert_eq!(saved, (b"salom".to_vec(), true));
    // Other bytes, fewer and more of them.
    for frames in [
        &[b"salon" as &[u8]] as &[&[u8]],
        &[b"sal"],
        &[b"salom", b"!"],
    ] {
        let (done, saved) = tokio::join!(room.push(args("salom"), frames), ui.save());
        assert_eq!(code(done), ErrCode::BadRequest);
        assert!(!saved.1);
    }
    assert_eq!(
        room.logged(),
        [json!({"dir": "push", "name": "a.txt", "size": 5})]
    );

    let bad = [
        (with("name", json!("../a")), ErrCode::BadRequest),
        (with("folder", json!(r"C:\Windows")), ErrCode::BadRequest),
        (with("size", json!(FILE_MAX_BYTES + 1)), ErrCode::TooLarge),
    ];
    for (args, expected) in bad {
        assert_eq!(code(room.push(args, &[]).await), expected);
    }
    room.a
        .platform
        .free
        .store(DISK_MIN_FREE - 1, Ordering::SeqCst);
    assert_eq!(code(room.push(args("salom"), &[]).await), ErrCode::TooLarge);
    room.a.platform.free.store(DISK_MIN_FREE, Ordering::SeqCst);

    let link = async {
        let UiMsg::FileSave { rid, .. } = ui.next().await else {
            panic!("file.save expected");
        };
        ui.re(rid, "unsafe_path", 0).await;
    };
    let (done, ()) = tokio::join!(room.push(args("salom"), &[b"salom"]), link);
    assert_eq!(code(done), ErrCode::Forbidden);

    // The student UI ends in the middle.
    let gone = async {
        assert!(matches!(ui.next().await, UiMsg::FileSave { .. }));
        drop(ui);
    };
    let (done, ()) = tokio::join!(room.push(args("salom"), &[b"salom"]), gone);
    assert_eq!(code(done), ErrCode::Internal);
}

#[tokio::test(flavor = "multi_thread")]
async fn works_come_to_the_teacher() {
    let room = Room::new().await;
    assert_eq!(code(room.collect().await), ErrCode::NotFound);
    let mut ui = room.ui();
    let student = async {
        let rid = ui.asked().await;
        ui.file(rid, "x/a.txt", 5).await;
        ui.bytes(rid, b"sal").await;
        ui.bytes(rid, b"om").await;
        ui.file(rid, "empty", 0).await;
        ui.re(rid, "", 3).await;
    };
    let (result, ()) = tokio::join!(room.collect(), student);
    let files = vec![
        ("x/a.txt".to_owned(), b"salom".to_vec()),
        ("empty".to_owned(), vec![]),
    ];
    assert_eq!(result.unwrap(), (files, Some(3)));
    assert_eq!(room.logged().len(), 2);
    assert_eq!(room.logged()[0]["name"], "x/a.txt");

    let link = async {
        let rid = ui.asked().await;
        ui.re(rid, "unsafe_path", 0).await;
    };
    let (result, ()) = tokio::join!(room.collect(), link);
    assert_eq!(code(result), ErrCode::Forbidden);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_student_ui_is_not_trusted() {
    let room = Room::new().await;
    let mut ui = room.ui();
    // Before the first good file the answer is an error, later the stream has no end.
    for bad in ["../a", r"C:\a", "", "a//b"] {
        let student = async {
            let rid = ui.asked().await;
            ui.file(rid, bad, 0).await;
            ui.re(rid, "", 0).await;
        };
        let (result, ()) = tokio::join!(room.collect(), student);
        assert_eq!(code(result), ErrCode::Internal);
    }
    let student = async {
        let rid = ui.asked().await;
        ui.file(rid, "a", COLLECT_MAX_BYTES + 1).await;
    };
    let (result, ()) = tokio::join!(room.collect(), student);
    assert_eq!(code(result), ErrCode::Internal);

    let mut ui = room.ui();
    let student = async {
        let rid = ui.asked().await;
        for n in 0..=COLLECT_MAX_FILES {
            ui.file(rid, &n.to_string(), 0).await;
            if n < COLLECT_MAX_FILES {
                ui.passed(rid).await;
            }
        }
        ui.re(rid, "", 0).await;
    };
    let (result, ()) = tokio::join!(room.collect(), student);
    let (files, end) = result.unwrap();
    assert_eq!((files.len(), end), (COLLECT_MAX_FILES, None));

    let student = async {
        let rid = ui.asked().await;
        ui.file(rid, "a", 2).await;
        ui.bytes(rid, b"123").await;
    };
    let (result, ()) = tokio::join!(room.collect(), student);
    assert_eq!(result.unwrap(), (Vec::new(), None));
}
