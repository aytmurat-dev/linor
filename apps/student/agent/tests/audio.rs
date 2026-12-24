//! The voice of the teacher on its way to the student UI (6.7).
mod common;

use common::{claim, code, ok, wait_for, TestAgent};
use linor_agent::pipes::serve_ui;
use linor_core::consts::AUDIO_PACKET_MAX;
use linor_core::doc::Role::Teacher;
use linor_core::proto::{ErrCode, UiMsg};
use linor_net::frame::{read_bin, read_json, write_bin, write_json};
use linor_net::iroh::endpoint::SendStream;
use linor_net::rpc::RpcClient;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::DuplexStream;
use uuid::Uuid;

fn ui(a: &TestAgent) -> DuplexStream {
    let (ours, theirs) = tokio::io::duplex(1 << 16);
    let app = a.app.clone();
    let rx = app.ui.attach();
    tokio::spawn(async move {
        let _ = serve_ui(&app, theirs, rx).await;
    });
    ours
}

/// The next message about the voice, or the bytes of a packet.
async fn next(ui: &mut DuplexStream) -> Result<Vec<u8>, UiMsg> {
    let read = async {
        loop {
            match read_json(ui).await.unwrap() {
                UiMsg::AudioChunk => return Ok(read_bin(ui).await.unwrap()),
                msg @ (UiMsg::AudioStart { .. } | UiMsg::AudioStop) => return Err(msg),
                _ => {}
            }
        }
    };
    let limit = Duration::from_secs(20);
    tokio::time::timeout(limit, read).await.unwrap()
}

async fn start(rpc: &RpcClient, id: Uuid) -> SendStream {
    let args = json!({"audio_id": id, "sample_rate": 48000, "channels": 1});
    ok(rpc, "audio.start", args).await;
    let (mut send, _) = rpc.connection().open_bi().await.unwrap();
    let args = json!({ "audio_id": id });
    let request = json!({"id": Uuid::new_v4(), "op": "audio.frames", "args": args});
    write_json(&mut send, &request).await.unwrap();
    send
}

const BEGIN: UiMsg = UiMsg::AudioStart {
    sample_rate: 48_000,
    channels: 1,
};

#[tokio::test(flavor = "multi_thread")]
async fn voice_reaches_the_student() {
    let a = TestAgent::start(true, 120_000).await;
    let teacher = a.teacher("T", &[Teacher]).await;
    let rpc = a.session(&teacher).await;
    let id = Uuid::new_v4();
    let args = json!({"audio_id": id, "sample_rate": 48000, "channels": 1});
    assert_eq!(code(&rpc, "audio.start", args).await, ErrCode::NotOwner);
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let args = json!({"audio_id": id, "sample_rate": 8000, "channels": 1});
    assert_eq!(code(&rpc, "audio.start", args).await, ErrCode::BadRequest);
    let missing: Value = json!({ "audio_id": id });
    let missing = code(&rpc, "audio.frames", missing).await;
    assert_eq!(missing, ErrCode::NotFound);

    let mut first = ui(&a);
    let mut send = start(&rpc, id).await;
    assert_eq!(next(&mut first).await, Err(BEGIN));
    write_bin(&mut send, b"one").await.unwrap();
    assert_eq!(next(&mut first).await, Ok(b"one".to_vec()));

    // The student ends the UI: the new one goes on with the voice.
    drop(first);
    let mut second = ui(&a);
    assert_eq!(next(&mut second).await, Err(BEGIN));
    write_bin(&mut send, b"two").await.unwrap();
    assert_eq!(next(&mut second).await, Ok(b"two".to_vec()));

    // A late message about another voice changes nothing.
    ok(&rpc, "audio.stop", json!({"audio_id": Uuid::new_v4()})).await;
    write_bin(&mut send, b"three").await.unwrap();
    assert_eq!(next(&mut second).await, Ok(b"three".to_vec()));
    ok(&rpc, "audio.stop", json!({ "audio_id": id })).await;
    assert_eq!(next(&mut second).await, Err(UiMsg::AudioStop));

    // The end of the lesson ends the voice, and too large packets are refused.
    let mut send = start(&rpc, Uuid::new_v4()).await;
    assert_eq!(next(&mut second).await, Err(BEGIN));
    let large = vec![0; AUDIO_PACKET_MAX + 1];
    write_bin(&mut send, &large).await.unwrap();
    assert!(send.stopped().await.is_ok());
    let lesson = a.app.inner().lesson.as_ref().unwrap().lesson_id;
    ok(&rpc, "lesson.release", json!({ "lesson_id": lesson })).await;
    assert_eq!(next(&mut second).await, Err(UiMsg::AudioStop));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_ui_loses_the_oldest_packets() {
    let a = TestAgent::start(true, 120_000).await;
    let teacher = a.teacher("T", &[Teacher]).await;
    let rpc = a.session(&teacher).await;
    ok(&rpc, "lesson.claim", claim(Uuid::new_v4(), false)).await;
    let mut ui = ui(&a);
    let mut seen = a.app.audio.packets.subscribe();
    let mut send = start(&rpc, Uuid::new_v4()).await;
    assert_eq!(next(&mut ui).await, Err(BEGIN));
    // Much more than the pipe and the queue hold.
    for n in 0..200u8 {
        write_bin(&mut send, &[n; 1000]).await.unwrap();
        while seen.recv().await.is_err() {}
    }
    let mut got = Vec::new();
    while got.last() != Some(&199) {
        got.push(next(&mut ui).await.unwrap()[0]);
    }
    assert!(got.len() < 200 && got.is_sorted(), "{got:?}");
    a.app.audio.running.send_replace(None);
    wait_for("the end", || a.app.audio.running.borrow().is_none()).await;
}
