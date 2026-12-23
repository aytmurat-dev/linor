//! What the agent and its two local programs say to each other (E.7). Works on any stream.

use crate::app::App;
use crate::demo::{DemoOut, DemoOutput};
use crate::files::FileOut;
use crate::screen::Thumb;
use linor_core::proto::{HelperMsg, TilesHeader, UiMsg};
use linor_core::tools::{CollectDone, CollectFile};
use linor_net::frame::{read_bin, read_json, write_bin, write_json, FrameError};
use linor_net::tiles::{read_tiles, write_tile_frame, TileError};
use serde_json::Value;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc::UnboundedReceiver;

/// Serves one connected helper until its pipe closes or a newer one replaces it.
pub async fn serve_helper(
    app: &App,
    pipe: impl AsyncRead + AsyncWrite,
    mut rx: UnboundedReceiver<HelperMsg>,
) -> Result<(), TileError> {
    let (mut reader, mut writer) = tokio::io::split(pipe);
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
                HelperMsg::ActiveWindow { exe, title, .. } => app.window_changed(exe, title),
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
    mut rx: UnboundedReceiver<UiMsg>,
) -> Result<(), TileError> {
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let (_attached, mut files) = app.files.attach();
    let read = async {
        loop {
            match read_json(&mut reader).await? {
                UiMsg::Ready { session_id } => {
                    tracing::info!(session_id, "student UI is ready");
                    app.ui_ready(session_id);
                }
                UiMsg::Hand(hand) => app.hand(hand.on),
                UiMsg::PollAnswer(answer) => app.poll_answer(answer),
                UiMsg::LoginConfirm { ok } => app.login_confirm(ok),
                UiMsg::LoginTry {
                    rid,
                    student_id,
                    pin,
                } => {
                    let trying = app.clone();
                    let result =
                        tokio::task::spawn_blocking(move || trying.login_try(student_id, &pin));
                    let error = match result.await {
                        Ok(Ok(())) => None,
                        Ok(Err(reason)) => Some(reason),
                        Err(_) => Some("internal"),
                    };
                    app.ui.send(UiMsg::Re {
                        rid,
                        ok: error.is_none(),
                        msg: error.unwrap_or_default().into(),
                        count: 0,
                        skipped: 0,
                    });
                }
                UiMsg::Re {
                    rid,
                    ok,
                    msg,
                    count,
                    skipped,
                } => {
                    let done = CollectDone { count, skipped };
                    app.files.answered(rid, (!ok).then_some(msg), done).await;
                }
                UiMsg::FileData {
                    rid,
                    rel_path,
                    size,
                } => {
                    let file = CollectFile { rel_path, size };
                    app.files.receive(&mut reader, rid, file).await?;
                }
                _ => {}
            }
        }
    };
    let write = async {
        let mut changed = app.demo.watch();
        changed.mark_changed();
        let mut demo = DemoOutput::default();
        loop {
            tokio::select! {
                biased;
                msg = rx.recv() => match msg {
                    Some(msg) => write_json(&mut writer, &msg).await?,
                    None => return Ok(()),
                },
                Some(out) = files.recv() => match out {
                    FileOut::Msg(msg) => write_json(&mut writer, &msg).await?,
                    FileOut::Chunk(rid, bytes) => {
                        write_json(&mut writer, &UiMsg::FileChunk { rid }).await?;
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
