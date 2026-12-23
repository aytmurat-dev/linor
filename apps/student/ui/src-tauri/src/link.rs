//! Pipe client: receives messages from the agent.

use crate::state::UiState;
use crate::{demo, login, poll, transfer, tray, windows};
use anyhow::Result;
use linor_core::i18n::t;
use linor_core::proto::{TilesHeader, TrayState, UiMsg};
use linor_net::frame::{read_bin, read_json, write_json};
use linor_net::tiles::read_tiles;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Mutex;

/// Duration of a notice without a countdown.
const NOTICE_S: u32 = 30;
const RETRY: Duration = Duration::from_secs(1);

/// Connects again for ever.
pub async fn run(app: AppHandle, pipe: String) {
    loop {
        if let Ok((client, session_id)) = connect(&pipe) {
            if let Err(e) = serve(&app, client, session_id).await {
                tracing::info!("pipe closed: {e}");
            }
            // Without the agent there is neither a lesson nor a viewer.
            app.state::<UiState>().disconnect();
            demo::stop(&app);
            windows::update(&app);
            update_tray(&app);
        }
        tokio::time::sleep(RETRY).await;
    }
}

/// A server outside session 0 cannot be the agent: users cannot start processes there.
#[cfg(windows)]
fn connect(pipe: &str) -> Result<(tokio::net::windows::named_pipe::NamedPipeClient, u32)> {
    use linor_win::pipe::{server_session_id, PipeClient};
    let client = PipeClient::connect(pipe)?;
    anyhow::ensure!(server_session_id(&client)? == 0, "server session");
    Ok((client, linor_win::process::session_of(std::process::id())?))
}

#[cfg(not(windows))]
fn connect(_pipe: &str) -> Result<(tokio::io::DuplexStream, u32)> {
    anyhow::bail!("pipes exist only on Windows")
}

async fn serve(
    app: &AppHandle,
    pipe: impl AsyncRead + AsyncWrite + Send + 'static,
    session_id: u32,
) -> Result<()> {
    let mut queue = app.state::<UiState>().connect();
    let (mut reader, writer) = tokio::io::split(pipe);
    // Held for a complete file: its frames must not be mixed with others.
    let writer = Arc::new(Mutex::new(writer));
    write_json(&mut *writer.lock().await, &UiMsg::Ready { session_id }).await?;
    let read = async {
        loop {
            let value: Value = read_json(&mut reader).await?;
            if value.get("ev").is_some() {
                let header: TilesHeader = serde_json::from_value(value)?;
                demo::show(app, &read_tiles(&mut reader, header).await?);
                continue;
            }
            match serde_json::from_value(value)? {
                UiMsg::FileChunk { rid } => {
                    transfer::chunk(app, rid, &read_bin(&mut reader).await?);
                }
                UiMsg::FileCollect { rid, folder } => {
                    let sending = transfer::collect(app.clone(), writer.clone(), rid, folder);
                    tauri::async_runtime::spawn(sending);
                }
                msg => handle(app, msg),
            }
        }
    };
    let write = async {
        while let Some(msg) = queue.recv().await {
            write_json(&mut *writer.lock().await, &msg).await?;
        }
        Ok(())
    };
    // Neither side is restarted after a cancellation, so half-read frames do not matter.
    tokio::select! {
        result = read => result,
        result = write => result,
    }
}

fn handle(app: &AppHandle, msg: UiMsg) {
    let state = app.state::<UiState>();
    match msg {
        UiMsg::Config(config) => {
            state.lock().config = Some(config);
            windows::update(app);
        }
        UiMsg::Tray { state: tray } => {
            let mut state = state.lock();
            state.tray = tray;
            if tray == TrayState::Normal {
                // The agent has lowered it with the end of the lesson.
                state.hand = false;
            }
        }
        UiMsg::LoginState { student } => login::state(app, student),
        UiMsg::LoginShow { classes, students } => login::show(app, classes, students),
        UiMsg::LoginAssign { name, .. } => login::assign(app, name),
        UiMsg::PollShow(next) => poll::show(app, next),
        UiMsg::PollStop(args) => poll::stop(app, args.poll_id),
        UiMsg::Re { rid, ok, msg, .. } => {
            state.answered(rid, if ok { Ok(()) } else { Err(msg) });
            return;
        }
        UiMsg::FileSave {
            rid, folder, name, ..
        } => return transfer::save(app, rid, &folder, &name),
        UiMsg::FileEnd { rid, commit } => transfer::end(app, rid, commit),
        UiMsg::Open { url } => return transfer::open_url(&url),
        UiMsg::Run { path, args } => return transfer::run(&path, &args),
        UiMsg::Msg { text, duration_s } => {
            state.lock().set_message(text, duration_s);
            windows::open(app, windows::Msg);
        }
        UiMsg::Notice { code, params } => {
            let mut state = state.lock();
            let list: Vec<_> = params.iter().map(|(k, v)| (&**k, &**v)).collect();
            let text = t(state.lang(), &format!("notice.{code}"), &list);
            let seconds = params.get("seconds").and_then(|s| s.parse().ok());
            state.set_message(text, seconds.unwrap_or(NOTICE_S));
            drop(state);
            windows::open(app, windows::Msg);
        }
        UiMsg::DemoStart { mode, .. } => demo::start(app, mode),
        UiMsg::DemoStop => demo::stop(app),
        _ => return,
    }
    update_tray(app);
    let _ = app.emit("changed", ());
}

pub fn update_tray(app: &AppHandle) {
    if let Err(e) = tray::update(app) {
        tracing::error!("tray: {e}");
    }
}
