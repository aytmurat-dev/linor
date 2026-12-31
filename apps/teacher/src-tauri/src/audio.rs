//! The voice of the teacher on the students' computers (6.7). The page records and encodes
//! it. It is so small that every computer gets its own stream, also over the internet.

use crate::app::App;
use crate::error::{AppError, Result};
use crate::lesson::Targets;
use crate::screens::{lock, Stream, RETRY};
use linor_core::consts::{AUDIO_CHANNELS, AUDIO_PACKET_MAX, AUDIO_QUEUE, AUDIO_RATE};
use linor_core::crypto::Pk;
use linor_core::proto::{AudioArgs, AudioStartArgs, ErrCode, Request};
use linor_net::frame::{read_json, write_bin, write_json};
use linor_net::rpc::RpcClient;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast::{self, error::RecvError};
use uuid::Uuid;

/// Packets of the microphone. A slow computer loses the oldest ones and holds up nobody.
pub struct Audio {
    packets: broadcast::Sender<(Uuid, Arc<Vec<u8>>)>,
    /// Label of the window whose microphone is on; another one must not speak into it.
    source: Mutex<String>,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            packets: broadcast::Sender::new(AUDIO_QUEUE),
            source: Mutex::default(),
        }
    }
}

/// Changes the wanted voice of the lesson.
fn set(app: &App, id: Option<Uuid>, to: Option<BTreeSet<Pk>>) -> Result<()> {
    let mut state = app.engine.state();
    let lesson = state.lesson.as_mut();
    let desired = &mut lesson.ok_or_else(|| AppError::new("no_lesson"))?.desired;
    desired.audio = id;
    desired.audio_to = to;
    drop(state);
    app.engine.changed.send_replace(());
    Ok(())
}

pub fn start(app: &App, window: &str, targets: &Targets) -> Result<()> {
    targets.check()?;
    let to = match targets {
        Targets::All(_) => None,
        Targets::Some(pks) => Some(pks.iter().cloned().collect()),
    };
    set(app, Some(Uuid::new_v4()), to)?;
    window.clone_into(&mut lock(&app.audio.source));
    Ok(())
}

/// Without a lesson there is nothing to stop.
pub fn stop(app: &App) {
    let _ = set(app, None, None);
}

/// The window has gone, and its microphone with it.
pub fn window_closed(app: &App, window: &str) {
    if *lock(&app.audio.source) == window {
        stop(app);
    }
}

/// One Opus packet from the page. An error tells the page to release the microphone.
pub fn packet(app: &App, window: &str, bytes: &[u8]) -> Result<()> {
    if bytes.len() > AUDIO_PACKET_MAX {
        return Err(AppError::internal("audio packet"));
    }
    if *lock(&app.audio.source) != window {
        return Err(AppError::new("no_lesson"));
    }
    let state = app.engine.state();
    let id = state.lesson.as_ref().and_then(|l| l.desired.audio);
    let id = id.ok_or_else(|| AppError::new("no_lesson"))?;
    // Fails when no computer listens.
    let _ = app.audio.packets.send((id, Arc::new(bytes.to_vec())));
    Ok(())
}

// ---- one computer ----

fn wanted(app: &App, pk: &Pk) -> Option<Uuid> {
    let state = app.engine.state();
    let lesson = state.lesson.as_ref()?;
    let id = lesson.desired.voice(pk)?;
    state.owns(pk, lesson.lesson_id).then_some(id)
}

async fn feed(app: &App, pk: &Pk, rpc: &RpcClient, id: Uuid) -> anyhow::Result<()> {
    let mut packets = app.audio.packets.subscribe();
    let (mut send, mut recv) = rpc.connection().open_bi().await?;
    let request = Request {
        id: Uuid::new_v4(),
        op: "audio.frames".into(),
        args: serde_json::to_value(AudioArgs { audio_id: id })?,
    };
    write_json(&mut send, &request).await?;
    let write = async {
        loop {
            match packets.recv().await {
                Ok((from, bytes)) if from == id => {
                    write_bin(&mut send, &bytes).await?;
                    app.traffic.add(Stream::Audio, pk, bytes.len());
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return anyhow::Ok(()),
            }
        }
    };
    tokio::select! {
        result = write => result,
        // The computer answers only when it wants no more.
        answer = read_json::<_, Value>(&mut recv) => anyhow::bail!("answer: {}", answer?),
    }
}

/// Runs beside one connection; a computer that comes late hears the running voice.
pub async fn run(app: Arc<App>, pk: Pk, rpc: RpcClient) {
    loop {
        app.engine.until(|| wanted(&app, &pk).is_some()).await;
        let Some(id) = wanted(&app, &pk) else {
            continue;
        };
        let args = AudioStartArgs {
            audio_id: id,
            sample_rate: AUDIO_RATE,
            channels: AUDIO_CHANNELS,
        };
        // Never cut off, so that `audio.stop` cannot overtake it.
        let result = match rpc.call::<Value>("audio.start", &args).await {
            Ok(_) => tokio::select! {
                result = feed(&app, &pk, &rpc, id) => result,
                () = app.engine.until(|| wanted(&app, &pk) != Some(id)) => Ok(()),
            },
            // An older program on the computer.
            Err(e) if e.remote_code() == Some(ErrCode::Unsupported) => return,
            Err(e) => Err(e.into()),
        };
        let stopped = rpc
            .call::<Value>("audio.stop", &AudioArgs { audio_id: id })
            .await;
        if let Err(e) = result {
            tracing::info!(agent = %pk, "voice: {e:#}");
            tokio::time::sleep(RETRY).await;
        } else if let Err(e) = stopped {
            // The end of the lesson has stopped it already.
            tracing::debug!(agent = %pk, "audio.stop: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lesson::{self, AllWord};
    use crate::lesson_tests::{Pc, Room};
    use linor_agent::audio::Packet;
    use std::time::Duration;
    use tokio::sync::broadcast::Receiver;

    /// Speaks until the computer hears this packet.
    async fn heard(app: &App, pc: &mut Receiver<Packet>, bytes: &[u8]) {
        let mut left = 200;
        loop {
            packet(app, "main", bytes).unwrap();
            tokio::time::sleep(Duration::from_millis(50)).await;
            while let Ok((_, got)) = pc.try_recv() {
                if *got == bytes {
                    return;
                }
            }
            left -= 1;
            assert!(left > 0, "the voice has not come");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn voice_of_a_lesson() {
        let room = Room::new().await;
        let app = &room.app;
        let first = room.add("PC-01").await;
        room.wait_pcs("connected", |p| p.connected).await;
        let all = Targets::All(AllWord::All);
        assert_eq!(start(app, "main", &all).unwrap_err().code, "no_lesson");
        assert_eq!(packet(app, "main", b"x").unwrap_err().code, "no_lesson");
        lesson::start(app, room.room_id, None).await.unwrap();
        assert!(packet(app, "main", b"x").is_err() && !room.snapshot().audio);

        start(app, "main", &all).unwrap();
        assert!(room.snapshot().audio);
        let hears = |pc: &Pc| pc.app.audio.packets.subscribe();
        heard(app, &mut hears(&first), b"one").await;
        // A computer that comes late.
        let second = room.add("PC-02").await;
        heard(app, &mut hears(&second), b"two").await;
        heard(app, &mut hears(&first), b"three").await;
        assert!(packet(app, "main", &[0; AUDIO_PACKET_MAX + 1]).is_err());

        let silent = |pc: &Pc| pc.app.audio.running.borrow().is_none();
        stop(app);
        room.wait("silence", |s| !s.audio && silent(&first) && silent(&second))
            .await;
        // Only for the chosen computer.
        assert!(start(app, "main", &Targets::Some(Vec::new())).is_err());
        start(app, "main", &Targets::Some(vec![first.pk.clone()])).unwrap();
        heard(app, &mut hears(&first), b"four").await;
        assert!(silent(&second));
        // The microphone of another window is not heard, and only its own window ends the voice.
        assert!(packet(app, "view-1", b"x").is_err());
        window_closed(app, "view-1");
        assert!(room.snapshot().audio);
        let listening = room.snapshot().pcs.into_iter().filter(|p| p.hears);
        assert_eq!(listening.map(|p| p.pc_name).collect::<Vec<_>>(), ["PC-01"]);
        lesson::end(app).await.unwrap();
        room.wait("the end of the lesson", |s| !s.audio && silent(&first))
            .await;
        assert!(packet(app, "main", b"x").is_err());
    }
}
