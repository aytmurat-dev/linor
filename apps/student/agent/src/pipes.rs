//! What the agent and its two local programs say to each other (E.7). Works on any stream.

use crate::app::App;
use crate::demo::{DemoOut, DemoOutput};
use crate::files::{FromUi, ToUi};
use crate::installs;
use crate::screen::Thumb;
use linor_core::consts::{AUDIO_CHANNELS, AUDIO_RATE};
use linor_core::logging::short_text;
use linor_core::proto::{HelperMsg, TilesHeader, UiMsg};
use linor_net::frame::{read_bin, read_json, write_bin, write_json, FrameError};
use linor_net::tiles::{read_tiles, write_tile_frame, TileError};
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc::Receiver;

const LOG_LINES: u32 = 20;
const LOG_TIME: Duration = Duration::from_secs(60);

/// Writes the lines of a local program to the log. A student can speak for the UI, so
/// there is a limit.
struct Foreign {
    from: &'static str,
    since: Instant,
    lines: u32,
}

impl Foreign {
    fn new(from: &'static str) -> Self {
        Self {
            from,
            since: Instant::now(),
            lines: 0,
        }
    }

    fn write(&mut self, text: &str) {
        if self.since.elapsed() >= LOG_TIME {
            *self = Self::new(self.from);
        }
        self.lines += 1;
        if self.lines <= LOG_LINES {
            tracing::warn!(from = self.from, "{}", short_text(text));
        }
    }
}

/// Serves one connected helper until its pipe closes or a newer one replaces it.
pub async fn serve_helper(
    app: &App,
    pipe: impl AsyncRead + AsyncWrite,
    mut rx: Receiver<HelperMsg>,
) -> Result<(), TileError> {
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let mut foreign = Foreign::new("helper");
    let read = async {
        loop {
            let value: Value = read_json(&mut reader).await?;
            if value.get("ev").is_some() {
                let header: TilesHeader =
                    serde_json::from_value(value).map_err(FrameError::from)?;
                let frame = read_tiles(&mut reader, header).await?;
                app.view_tiles(&frame);
                continue;
            }
            match serde_json::from_value(value).map_err(FrameError::from)? {
                HelperMsg::Ready { session_id, .. } => {
                    tracing::info!(session_id, "helper is ready");
                    app.helper_ready();
                }
                HelperMsg::Log { text } => foreign.write(&text),
                HelperMsg::LockState { shown, error } => app.lock_state(shown, &error),
                HelperMsg::Unseen {
                    desktop,
                    window,
                    clipboard,
                } => app.unseen(desktop, &window, clipboard),
                HelperMsg::ActiveWindow { exe, title, .. } => app.window_changed(exe, title),
                HelperMsg::Programs { exes } => app.programs_changed(exes),
                HelperMsg::Idle { idle, .. } => app.idle_changed(idle),
                HelperMsg::Re { rid, ok, msg, w, h } => {
                    let thumb = if ok {
                        let jpeg = read_bin(&mut reader).await?;
                        Thumb::Picture { w, h, jpeg }
                    } else if msg == "locked" {
                        Thumb::Locked
                    } else {
                        tracing::debug!("no picture: {msg}");
                        Thumb::Failed
                    };
                    app.thumb_answer(rid, thumb);
                }
                _ => {}
            }
        }
    };
    let write = async {
        while let Some(msg) = rx.recv().await {
            write_json(&mut writer, &msg).await?;
        }
        Ok(())
    };
    // Neither side is restarted after a cancellation, so half-read frames do not matter.
    tokio::select! {
        result = read => result,
        result = write => result,
    }
}

/// Serves one connected student UI.
pub async fn serve_ui(
    app: &Arc<App>,
    pipe: impl AsyncRead + AsyncWrite,
    mut rx: Receiver<UiMsg>,
) -> Result<(), TileError> {
    let (mut reader, mut writer) = tokio::io::split(pipe);
    // Dropping `out` ends the transfers of this student UI.
    let (files, mut out) = app.files.attach();
    let mut foreign = Foreign::new("student UI");
    let read = async {
        loop {
            match read_json(&mut reader).await? {
                UiMsg::Ready { session_id } => {
                    tracing::info!(session_id, "student UI is ready");
                    app.ui_ready(session_id);
                }
                UiMsg::LoginTry {
                    rid,
                    student_id,
                    pin,
                } => {
                    let state = app.clone();
                    let done =
                        tokio::task::spawn_blocking(move || state.login_try(student_id, &pin));
                    let result = done.await.unwrap_or(Err("internal".into()));
                    let refused = result.err();
                    app.ui.send(UiMsg::Re {
                        rid,
                        ok: refused.is_none(),
                        msg: refused.map_or("", |r| r.code).into(),
                        // Seconds until the next attempt.
                        count: refused.map_or(0, |r| r.wait_s),
                        skipped: 0,
                    });
                }
                UiMsg::Re {
                    rid,
                    ok,
                    msg,
                    skipped,
                    ..
                } => files.answer(rid, FromUi::Re { ok, msg, skipped }),
                UiMsg::FileData {
                    rid,
                    rel_path,
                    size,
                } => files.answer(rid, FromUi::File { rel_path, size }),
                UiMsg::FileLeft { rid, file } => files.answer(rid, FromUi::Left(file)),
                UiMsg::FileChunk { rid } => {
                    let bytes = read_bin(&mut reader).await?;
                    files.answer(rid, FromUi::Bytes(bytes));
                }
                UiMsg::Log { text } => foreign.write(&text),
                UiMsg::LoginConfirm { ok } => app.login_confirm(ok),
                UiMsg::PollAnswer(answer) => app.poll_answer(answer),
                UiMsg::Hand { on } => app.hand(on),
                UiMsg::InstallAsk { rid, name, size } => {
                    if let Some(ask) = files.begun(rid) {
                        tokio::spawn(installs::ask(app.clone(), ask, name, size));
                    }
                }
                UiMsg::InstallCode { rid, code } => {
                    let state = app.clone();
                    let done = tokio::task::spawn_blocking(move || installs::code(&state, &code));
                    let refused = done.await.unwrap_or(Err("internal".into())).err();
                    app.ui.send(UiMsg::Re {
                        rid,
                        ok: refused.is_none(),
                        msg: refused.map_or("", |r| r.code).into(),
                        count: refused.map_or(0, |r| r.wait_s),
                        skipped: 0,
                    });
                }
                UiMsg::InstallCancel => installs::cancel(app),
                _ => {}
            }
        }
    };
    let write = async {
        let mut changed = app.demo.watch();
        changed.mark_changed();
        let mut demo = DemoOutput::default();
        let mut packets = app.audio.packets.subscribe();
        let mut voice = app.audio.running.subscribe();
        voice.mark_changed();
        let mut playing = None;
        loop {
            tokio::select! {
                biased;
                msg = rx.recv() => match msg {
                    Some(msg) => write_json(&mut writer, &msg).await?,
                    None => return Ok(()),
                },
                Some(item) = out.recv() => match item {
                    ToUi::Msg(msg) => write_json(&mut writer, &msg).await?,
                    ToUi::Chunk(rid, bytes) => {
                        write_json(&mut writer, &UiMsg::FileChunk { rid }).await?;
                        write_bin(&mut writer, &bytes).await?;
                    }
                },
                _ = voice.changed() => {
                    let now = *voice.borrow_and_update();
                    if playing.is_some() && playing != now {
                        write_json(&mut writer, &UiMsg::AudioStop).await?;
                    }
                    if now.is_some() && playing != now {
                        let msg = UiMsg::AudioStart {
                            sample_rate: AUDIO_RATE,
                            channels: AUDIO_CHANNELS,
                        };
                        write_json(&mut writer, &msg).await?;
                    }
                    playing = now;
                }
                // An error: this pipe was slow and has lost the oldest packets.
                packet = packets.recv() => if let Ok((id, bytes)) = packet {
                    if playing == Some(id) {
                        write_json(&mut writer, &UiMsg::AudioChunk).await?;
                        write_bin(&mut writer, &bytes).await?;
                    }
                },
                _ = changed.changed() => {
                    let Some(next) = demo.next(&app.demo) else { continue };
                    // There may be more.
                    changed.mark_changed();
                    match next {
                        DemoOut::Msg(msg) => write_json(&mut writer, &msg).await?,
                        DemoOut::Tiles(frame) => write_tile_frame(&mut writer, &frame).await?,
                    }
                }
            }
        }
    };
    tokio::select! {
        result = read => result,
        result = write => result,
    }
}
