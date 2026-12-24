//! The voice of the teacher on this computer (6.7). The student's microphone is never used.

use crate::app::{lock, App};
use crate::commands::{check, check_caller, empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use linor_core::consts::{AUDIO_PACKET_MAX, AUDIO_QUEUE};
use linor_core::proto::{AudioArgs, AudioStartArgs, ErrCode};
use linor_net::frame::read_bin;
use linor_net::iroh::endpoint::RecvStream;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, watch};
use uuid::Uuid;

/// The microphone sends 50 packets a second, so after such a silence the teacher has gone.
const SILENCE: Duration = Duration::from_secs(30);

/// One Opus packet and the voice it belongs to.
pub type Packet = (Uuid, Arc<Vec<u8>>);

pub struct Audio {
    pub running: watch::Sender<Option<Uuid>>,
    /// A slow student UI loses the oldest packets.
    pub packets: broadcast::Sender<Packet>,
    last: Mutex<Instant>,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            running: watch::Sender::new(None),
            packets: broadcast::Sender::new(AUDIO_QUEUE),
            last: Mutex::new(Instant::now()),
        }
    }
}

impl Audio {
    fn is(&self, id: Uuid) -> bool {
        *self.running.borrow() == Some(id)
    }

    /// Later calls do nothing.
    pub(crate) fn stop(&self) {
        self.running.send_if_modified(|id| id.take().is_some());
    }

    /// Called once a second.
    pub(crate) fn expire(&self) {
        if self.running.borrow().is_some() && lock(&self.last).elapsed() > SILENCE {
            tracing::warn!("the voice has stopped without a message");
            self.stop();
        }
    }
}

pub fn start(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: AudioStartArgs = parse(args)?;
    check(args.check())?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "audio.start")?;
    *lock(&app.audio.last) = Instant::now();
    // Another one is replaced.
    app.audio.running.send_replace(Some(args.audio_id));
    empty()
}

pub fn stop(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: AudioArgs = parse(args)?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "audio.stop")?;
    // A late message must not end a newer voice.
    if app.audio.is(args.audio_id) {
        app.audio.stop();
    }
    empty()
}

/// Receives `audio.frames` until the teacher ends the stream or the voice is over.
pub async fn frames(app: &Arc<App>, ctx: &ConnCtx, args: Value, recv: &mut RecvStream) -> Reply {
    check_caller(app, ctx, "audio.frames")?;
    let id = parse::<AudioArgs>(args)?.audio_id;
    let over = || CmdError::new(ErrCode::NotFound, "no such voice");
    let mut running = app.audio.running.subscribe();
    loop {
        let packet = tokio::select! {
            biased;
            // A cancelled read is never started again: the stream ends here.
            _ = running.wait_for(|now| *now != Some(id)) => return Err(over()),
            packet = read_bin(recv) => packet,
        };
        match packet {
            Ok(packet) if packet.len() <= AUDIO_PACKET_MAX => {
                *lock(&app.audio.last) = Instant::now();
                // Fails when no student UI is connected.
                let _ = app.audio.packets.send((id, Arc::new(packet)));
            }
            Ok(_) => return Err(CmdError::new(ErrCode::BadRequest, "packet")),
            // The end of the stream; `audio.stop` or the silence ends the voice.
            Err(e) => {
                tracing::debug!("voice: {e}");
                return empty();
            }
        }
    }
}
