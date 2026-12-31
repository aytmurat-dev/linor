//! Pipe client: receives messages from the agent.

use crate::files::{Files, Out};
use crate::login::Asked;
use crate::state::UiState;
use crate::{audio, demo, files, installs, login, tray, windows};
use anyhow::Result;
use linor_core::consts::{FILE_WINDOW, LINOR_DATA_DIR};
use linor_core::logging::Lines;
use linor_core::proto::{TilesHeader, TrayState, UiMsg, NO_PROGRAM};
use linor_net::frame::{read_bin, read_json, write_bin, write_json};
use linor_net::tiles::read_tiles;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use uuid::Uuid;

/// Duration of a notice without a countdown.
const NOTICE_S: u32 = 30;
/// Notices that the student only has to see.
pub const SHORT_S: u32 = 8;
const HAND_UP: &str = "hand_up";
const WATCHED: &str = "watched";
const RETRY: Duration = Duration::from_secs(1);
/// Lines of the log go to the agent this often.
const LOG_EVERY: Duration = Duration::from_secs(1);

/// Connects again for ever.
pub async fn run(app: AppHandle, pipe: String, lines: &'static Lines) {
    loop {
        if let Ok((client, session_id)) = connect(&pipe) {
            if let Err(e) = serve(&app, client, session_id, lines).await {
                tracing::info!("pipe closed: {e}");
            }
            // Without the agent there is neither a lesson nor a viewer.
            {
                let state = app.state::<UiState>();
                let mut state = state.lock();
                state.tray = TrayState::Normal;
                state.teacher.clear();
                state.disconnected();
            }
            demo::stop(&app);
            audio::stop(&app);
            // Nobody could answer a login now. The agent asks again when it is back.
            login::ask(&app, None);
            windows::update_poll(&app);
            windows::update_control(&app);
            update_tray(&app);
            let _ = app.emit("changed", ());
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
    lines: &Lines,
) -> Result<()> {
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let (agent, mut queue) = mpsc::unbounded_channel();
    agent.send(UiMsg::Ready { session_id })?;
    app.state::<UiState>().lock().agent = Some(agent);
    let (files_out, mut works) = mpsc::channel(FILE_WINDOW);
    // Lives as long as the connection: without the agent an unfinished file is useless.
    let mut files = Files::new(Path::new(LINOR_DATA_DIR), files_out);
    let read = async {
        loop {
            let value: Value = read_json(&mut reader).await?;
            if value.get("ev").is_some() {
                let header: TilesHeader = serde_json::from_value(value)?;
                demo::show(app, &read_tiles(&mut reader, header).await?);
                continue;
            }
            match serde_json::from_value(value)? {
                UiMsg::FileChunk { rid } => files.chunk(rid, &read_bin(&mut reader).await?),
                UiMsg::FileNext { rid } => {
                    let state = app.state::<UiState>();
                    let upload = state.lock().upload.take_if(|u| u.rid == rid);
                    if let Some(upload) = upload {
                        files.send(rid, upload.file);
                    }
                    files.next(rid);
                }
                UiMsg::AudioChunk => audio::play(app, read_bin(&mut reader).await?),
                msg => handle(app, &mut files, msg),
            }
        }
    };
    let write = async {
        let mut log = tokio::time::interval(LOG_EVERY);
        loop {
            tokio::select! {
                biased;
                msg = queue.recv() => match msg {
                    Some(msg) => write_json(&mut writer, &msg).await?,
                    None => return Ok(()),
                },
                Some(work) = works.recv() => match work {
                    Out::Msg(msg) => write_json(&mut writer, &msg).await?,
                    Out::Chunk(rid, bytes) => {
                        write_json(&mut writer, &UiMsg::FileChunk { rid }).await?;
                        write_bin(&mut writer, &bytes).await?;
                    }
                },
                _ = log.tick() => for text in lines.take() {
                    write_json(&mut writer, &UiMsg::Log { text }).await?;
                },
            }
        }
    };
    // Neither side is restarted after a cancellation, so half-read frames do not matter.
    tokio::select! {
        result = read => result,
        result = write => result,
    }
}

/// A browser may need seconds to start; the messages of the agent do not wait for it.
#[cfg(windows)]
fn start(
    app: &AppHandle,
    rid: Uuid,
    work: impl FnOnce() -> linor_win::error::Result<()> + Send + 'static,
) {
    let app = app.clone();
    std::thread::spawn(move || {
        let done = work().map_err(|e| {
            tracing::warn!("start: {e}");
            if e.is_missing() {
                NO_PROGRAM
            } else {
                "start"
            }
        });
        answer(&app, rid, done);
    });
}

/// Windows may need seconds for a large picture. One change at a time, in their order.
#[cfg(windows)]
fn desktop(path: String, style: linor_core::wallpaper::WallpaperStyle, locked: bool) {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::PoisonError;
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    static NEWEST: AtomicU32 = AtomicU32::new(0);
    let turn = NEWEST.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        if NEWEST.load(Ordering::SeqCst) != turn {
            return;
        }
        linor_win::wallpaper::tell_windows();
        if let Err(e) = linor_win::wallpaper::apply(&path, style, locked) {
            tracing::warn!("desktop: {e}");
        }
    });
}

fn answer(app: &AppHandle, rid: Uuid, result: std::result::Result<(), &str>) {
    app.state::<UiState>().lock().send(UiMsg::Re {
        rid,
        ok: result.is_ok(),
        msg: result.err().unwrap_or_default().into(),
        count: 0,
        skipped: 0,
    });
}

fn handle(app: &AppHandle, files: &mut Files, msg: UiMsg) {
    let state = app.state::<UiState>();
    let student = || state.lock().student.as_ref().map(|s| s.id);
    match msg {
        UiMsg::Config(config) => {
            state.lock().config = Some(config);
            windows::update_pending(app);
        }
        UiMsg::Tray {
            state: tray,
            teacher,
        } => {
            let mut state = state.lock();
            let before = std::mem::replace(&mut state.tray, tray);
            state.teacher = teacher;
            state.forget_notice(WATCHED);
            // After the control the teacher still sees the screen, which is nothing new.
            let new = !matches!(before, TrayState::Viewing | TrayState::Control);
            if tray == TrayState::Viewing && new {
                state.add_notice(WATCHED, BTreeMap::new(), SHORT_S);
            }
            drop(state);
            windows::update_notice(app);
            windows::update_control(app);
        }
        UiMsg::Msg { text, duration_s } => {
            state.lock().set_message(text, duration_s);
            windows::open(app, windows::Msg);
        }
        UiMsg::Notice { code, params } => {
            state
                .lock()
                .add_notice(&code, params.into_iter().collect(), NOTICE_S);
            windows::update_notice(app);
        }
        UiMsg::DemoStart { mode, .. } => demo::start(app, mode),
        UiMsg::DemoStop => demo::stop(app),
        UiMsg::AudioStart { .. } => audio::start(app),
        UiMsg::AudioStop => audio::stop(app),
        UiMsg::LoginShow { classes, students } => {
            let hello = None;
            login::ask(
                app,
                Some(Asked::Login {
                    classes,
                    students,
                    hello,
                }),
            );
        }
        UiMsg::LoginAssign { student_id, name } => {
            login::ask(app, Some(Asked::Confirm { student_id, name }));
        }
        UiMsg::LoginState { student } => login::student(app, student),
        UiMsg::FileSave {
            rid, folder, name, ..
        } => {
            answer(app, rid, files.save(student(), rid, &folder, &name));
            return;
        }
        UiMsg::FileEnd { rid, commit } => {
            let file = files.end(rid, commit);
            answer(app, rid, file.as_ref().map(|_| ()).map_err(|e| *e));
            if let Ok(Some(file)) = file {
                files::received(app, &file);
            }
            return;
        }
        UiMsg::FileCollect { rid, folder, more } => {
            files.collect(student(), rid, folder, more);
            return;
        }
        UiMsg::InstallState(new) => installs::state(app, new),
        UiMsg::PollShow(poll) => {
            state.lock().poll = Some(poll.into());
            windows::update_poll(app);
        }
        UiMsg::Hand { on } => {
            let mut state = state.lock();
            state.hand = on;
            state.forget_notice(HAND_UP);
            if on {
                state.add_notice(HAND_UP, BTreeMap::new(), SHORT_S);
            }
            drop(state);
            windows::update_notice(app);
        }
        UiMsg::PollStop { poll_id } => {
            state.lock().stop_poll(poll_id);
            windows::update_poll(app);
        }
        UiMsg::Open { rid, url } => {
            #[cfg(windows)]
            start(app, rid, move || linor_win::shell::open_url(&url));
            #[cfg(not(windows))]
            drop((rid, url));
            return;
        }
        UiMsg::Run { rid, path, args } => {
            #[cfg(windows)]
            start(app, rid, move || {
                linor_win::shell::run(Path::new(&path), &args)
            });
            #[cfg(not(windows))]
            drop((rid, path, args));
            return;
        }
        UiMsg::Desktop {
            path,
            style,
            locked,
        } => {
            #[cfg(windows)]
            desktop(path, style, locked);
            #[cfg(not(windows))]
            drop((path, style, locked));
            return;
        }
        UiMsg::Re {
            rid,
            ok,
            msg,
            count: wait_s,
            ..
        } => {
            let result = match (ok, wait_s) {
                (true, _) => Ok(()),
                (false, 0) => Err(msg),
                (false, _) => Err(format!("{msg} {wait_s}")),
            };
            files.sent(rid);
            state.lock().answered(rid, result);
            return;
        }
        UiMsg::Ready { .. }
        | UiMsg::LoginTry { .. }
        | UiMsg::LoginConfirm { .. }
        | UiMsg::PollAnswer(_)
        | UiMsg::InstallAsk { .. }
        | UiMsg::InstallCode { .. }
        | UiMsg::InstallCancel
        | UiMsg::FileChunk { .. }
        | UiMsg::FileNext { .. }
        | UiMsg::Log { .. }
        | UiMsg::AudioChunk
        | UiMsg::FileData { .. }
        | UiMsg::FileLeft { .. }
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
