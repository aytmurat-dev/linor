//! Pipe client: receives messages from the agent.

use crate::login::Asked;
use crate::state::UiState;
use crate::{demo, login, tray, windows};
use anyhow::Result;
use linor_core::i18n::t;
use linor_core::proto::{TilesHeader, TrayState, UiMsg};
use linor_net::frame::{read_json, write_json};
use linor_net::tiles::read_tiles;
use serde_json::Value;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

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
            {
                let state = app.state::<UiState>();
                let mut state = state.lock();
                state.tray = TrayState::Normal;
                state.disconnected();
            }
            demo::stop(&app);
            // Nobody could answer a login now. The agent asks again when it is back.
            login::ask(&app, None);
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
    pipe: impl AsyncRead + AsyncWrite + Unpin,
    session_id: u32,
) -> Result<()> {
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let (agent, mut queue) = mpsc::unbounded_channel();
    agent.send(UiMsg::Ready { session_id })?;
    app.state::<UiState>().lock().agent = Some(agent);
    let read = async {
        loop {
            let value: Value = read_json(&mut reader).await?;
            if value.get("ev").is_some() {
                let header: TilesHeader = serde_json::from_value(value)?;
                demo::show(app, &read_tiles(&mut reader, header).await?);
            } else {
                handle(app, serde_json::from_value(value)?);
            }
        }
    };
    let write = async {
        while let Some(msg) = queue.recv().await {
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

fn handle(app: &AppHandle, msg: UiMsg) {
    let state = app.state::<UiState>();
    match msg {
        UiMsg::Config(config) => {
            state.lock().config = Some(config);
            windows::update_pending(app);
        }
        UiMsg::Tray { state: tray } => state.lock().tray = tray,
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
        UiMsg::LoginShow { classes, students } => {
            login::ask(app, Some(Asked::Login { classes, students }));
        }
        UiMsg::LoginAssign { student_id, name } => {
            login::ask(app, Some(Asked::Confirm { student_id, name }));
        }
        UiMsg::LoginState { student } => login::student(app, student),
        UiMsg::Re { rid, ok, msg } => {
            state
                .lock()
                .answered(rid, if ok { Ok(()) } else { Err(msg) });
            return;
        }
        UiMsg::Ready { .. }
        | UiMsg::LoginTry { .. }
        | UiMsg::LoginConfirm { .. }
        | UiMsg::Unknown => return,
    }
    update_tray(app);
    let _ = app.emit("changed", ());
}

fn update_tray(app: &AppHandle) {
    if let Err(e) = tray::update(app) {
        tracing::error!("tray: {e}");
    }
}
