//! Pipe client: receives commands from the agent.

use crate::screen::{self, Job};
use anyhow::{ensure, Context, Result};
use linor_core::consts::{
    ACTIVE_WINDOW_MS, AGENT_EXE, APP_CLOSE_MS, CLIPBOARD_INTERVAL_MS, IDLE_AFTER_MS,
    INPUT_SILENCE_MS, MUTE_INTERVAL_MS, OPEN_MAX,
};
use linor_core::lock_screen::{parse_color, Ground};
use linor_core::logging::{keep_lines, Lines};
use linor_core::policy::base::LockPolicy;
use linor_core::proto::{HelperMsg, InputEvent, InputMode};
use linor_core::time::now_ms;
use linor_net::frame::{read_json, write_bin, write_json};
use linor_net::img::decode_jpeg;
use linor_net::tiles::{write_tile_frame, TileFrame};
use linor_win::clipboard;
use linor_win::input::Control;
use linor_win::lock::{
    enable_dpi_awareness, leave_strange_desktop, lock_state, open_abandoned, wait_unlocked,
    LockScreen,
};
use linor_win::pipe::{server_pid, server_session_id, PipeClient};
use linor_win::process::{process_exe_path, process_is_system, restrict_dll_search, session_of};
use linor_win::session::active_session;
use linor_win::sound::Mute;
use linor_win::window::{
    active_window, close_programs, hidden_from_pictures, idle_ms, open_programs,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc as jobs, Arc};
use std::time::Duration;
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::windows::named_pipe::NamedPipeClient;
use tokio::sync::mpsc;
use tokio::time::{sleep, Instant, MissedTickBehavior};

const RETRY: Duration = Duration::from_secs(1);
const GIVE_UP: Duration = Duration::from_secs(30);
const LOCK_STATE_EVERY: Duration = Duration::from_millis(250);
const UNSEEN_EVERY: Duration = Duration::from_secs(1);
const PROGRAMS_EVERY: Duration = Duration::from_secs(3);
/// The teacher needs time to notice that the student was on another desktop.
const STRANGE_DESKTOP: Duration = Duration::from_secs(60);
/// So many failures in a row: a program keeps the clipboard on purpose.
const CLIPBOARD_STUCK: u32 = 10;
const MAX_USER_TEXT: usize = 260;
/// Messages that wait for the pipe. A slow pipe stops the camera, so a view skips pictures.
const QUEUE: usize = 4;

/// One element of the queue to the agent; its frames are never mixed with others (4.1.5).
pub enum Out {
    Json(HelperMsg),
    Thumb(HelperMsg, Vec<u8>),
    Tiles(TileFrame),
}

pub fn run(pipe: &str) -> Result<()> {
    let lines = keep_lines();
    restrict_dll_search()?;
    enable_dpi_awareness();
    // Winlogon may refuse; an agent that wants a lock sends it again.
    let _ = open_abandoned();
    let (mute, wanted) = jobs::channel();
    let sound = std::thread::Builder::new()
        .name("sound".into())
        .spawn(move || {
            let mut sound = Mute::default();
            // Without a sound device there is nothing to do; the next turn tries again.
            keep(&wanted, Duration::from_millis(MUTE_INTERVAL_MS), |on| {
                let _ = sound.set(on);
            });
        })?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(client_loop(pipe, &mute, lines));
    // The sound comes back too.
    drop(mute);
    let _ = sound.join();
    wait_unlocked();
    Ok(())
}

/// Ends when the agent cannot be reached for 30 seconds. The lock starts to open with the return.
async fn client_loop(pipe: &str, mute: &jobs::Sender<bool>, lines: &Lines) {
    let mut screen = None;
    let mut lost = Instant::now();
    while lost.elapsed() < GIVE_UP {
        if let Ok(client) = connect(pipe) {
            if let Err(e) = serve(client, &mut screen, mute, lines).await {
                tracing::warn!("pipe: {e:#}");
            }
            lost = Instant::now();
        }
        sleep(RETRY).await;
    }
}

/// Connects and proves that the server is the agent. Nothing is read before that.
fn connect(pipe: &str) -> Result<NamedPipeClient> {
    let client = PipeClient::connect(pipe)?;
    ensure!(server_session_id(&client)? == 0, "server session");
    let pid = server_pid(&client)?;
    ensure!(process_is_system(pid)?, "server account");
    let own = process_exe_path(std::process::id())?;
    let agent = own.parent().context("own directory")?.join(AGENT_EXE);
    let lower = |p: &std::path::Path| p.to_string_lossy().to_lowercase();
    ensure!(
        lower(&process_exe_path(pid)?) == lower(&agent),
        "server program"
    );
    Ok(client)
}

fn cut(text: &str) -> String {
    text.chars().take(MAX_USER_TEXT).collect()
}

/// Work of the thread that holds the mouse and the keyboard.
enum Input {
    Mode(InputMode),
    Event(InputEvent),
}

/// Remote control (7.8). It ends with the connection and after a time without events, so the
/// student never loses the computer for good.
fn control(work: &jobs::Receiver<Input>) {
    let mut control = Control::default();
    let mut last = std::time::Instant::now();
    loop {
        let next = if control.is_on() {
            work.recv_timeout(Duration::from_secs(1))
        } else {
            work.recv().map_err(Into::into)
        };
        match next {
            Ok(work) => {
                last = std::time::Instant::now();
                match work {
                    Input::Mode(mode) => control.set(mode),
                    Input::Event(event) => control.event(&event),
                }
            }
            Err(jobs::RecvTimeoutError::Timeout) => {}
            // `control` gives the computer back.
            Err(jobs::RecvTimeoutError::Disconnected) => return,
        }
        if last.elapsed() >= Duration::from_millis(INPUT_SILENCE_MS) {
            control.set(InputMode::None);
        }
        control.hold();
    }
}

/// Repeats `set(true)` while it is wanted (7.5.4, 7.9.4); the end of the channel means `false`.
fn keep(wanted: &jobs::Receiver<bool>, every: Duration, mut set: impl FnMut(bool)) {
    let mut on = false;
    loop {
        let next = if on {
            wanted.recv_timeout(every)
        } else {
            wanted.recv().map_err(Into::into)
        };
        let now = match next {
            Ok(now) => now,
            Err(jobs::RecvTimeoutError::Timeout) => on,
            Err(jobs::RecvTimeoutError::Disconnected) => false,
        };
        if now || on {
            set(now);
        }
        on = now;
        if matches!(next, Err(jobs::RecvTimeoutError::Disconnected)) {
            return;
        }
    }
}

async fn serve(
    pipe: NamedPipeClient,
    screen: &mut Option<LockScreen>,
    mute: &jobs::Sender<bool>,
    lines: &Lines,
) -> Result<()> {
    let (reader, writer) = tokio::io::split(pipe);
    let user = active_session().map(|s| s.user).unwrap_or_default();
    let ready = HelperMsg::Ready {
        session_id: session_of(std::process::id())?,
        user: cut(&user),
    };
    let (out, queue) = mpsc::channel(QUEUE);
    out.send(Out::Json(ready)).await?;
    let locked = Arc::new(AtomicBool::new(screen.is_some()));
    let covered = locked.clone();
    let (jobs, work) = jobs::channel();
    let pictures = out.clone();
    // Ends after its current picture when `jobs` or `queue` is gone.
    std::thread::Builder::new()
        .name("camera".into())
        .spawn(move || screen::run(covered, &work, &pictures))?;
    let (input, work) = jobs::channel();
    std::thread::Builder::new()
        .name("input".into())
        .spawn(move || control(&work))?;
    let (guard, exam) = jobs::channel();
    let stuck = Arc::new(AtomicBool::new(false));
    let clipboard_stuck = stuck.clone();
    std::thread::Builder::new()
        .name("clipboard".into())
        .spawn(move || {
            let mut failed = 0;
            keep(&exam, Duration::from_millis(CLIPBOARD_INTERVAL_MS), |on| {
                // Another program may use it now; the next turn tries again.
                failed = if on && clipboard::clear().is_err() {
                    failed + 1
                } else {
                    0
                };
                clipboard_stuck.store(failed >= CLIPBOARD_STUCK, Ordering::SeqCst);
            });
        })?;
    // Neither side is restarted after a cancellation, so half-read frames do not matter.
    tokio::select! {
        result = obey(reader, screen, &locked, &jobs, mute, &input, &guard) => result,
        result = watch_lock(out.clone()) => result,
        result = send_lines(out.clone(), lines) => result,
        result = watch_unseen(out.clone(), &stuck) => result,
        result = watch_programs(out.clone()) => result,
        result = watch_user(out) => result,
        result = write_all(writer, queue) => result,
    }
}

/// The only writer of the pipe.
async fn write_all(
    mut pipe: WriteHalf<NamedPipeClient>,
    mut queue: mpsc::Receiver<Out>,
) -> Result<()> {
    while let Some(next) = queue.recv().await {
        match next {
            Out::Json(msg) => write_json(&mut pipe, &msg).await?,
            Out::Thumb(msg, jpeg) => {
                write_json(&mut pipe, &msg).await?;
                write_bin(&mut pipe, &jpeg).await?;
            }
            Out::Tiles(frame) => write_tile_frame(&mut pipe, &frame).await?,
        }
    }
    Ok(())
}

/// A picture that does not open must not leave the screen unlocked: the colour stays.
fn ground(look: &LockPolicy) -> Ground {
    let picture = look.jpeg().map(|jpeg| decode_jpeg(&jpeg)).transpose();
    Ground {
        color: parse_color(&look.color).unwrap_or_default(),
        transparency: look.transparency,
        picture: picture.unwrap_or_else(|e| {
            tracing::warn!("picture of the lock: {e}");
            None
        }),
    }
}

/// Carries out the commands of the agent.
async fn obey(
    mut pipe: ReadHalf<NamedPipeClient>,
    screen: &mut Option<LockScreen>,
    locked: &AtomicBool,
    jobs: &jobs::Sender<Job>,
    mute: &jobs::Sender<bool>,
    input: &jobs::Sender<Input>,
    guard: &jobs::Sender<bool>,
) -> Result<()> {
    loop {
        let job = match read_json(&mut pipe).await? {
            HelperMsg::Lock { on, look } => {
                locked.store(on, Ordering::SeqCst);
                match (on, screen.as_ref()) {
                    (true, Some(open)) => open.set_ground(ground(&look)),
                    (true, None) => *screen = Some(LockScreen::show(ground(&look))?),
                    (false, _) => *screen = None,
                }
                continue;
            }
            HelperMsg::SoundMute { on } => {
                mute.send(on).ok().context("the sound thread has ended")?;
                continue;
            }
            msg @ (HelperMsg::InputMode { .. } | HelperMsg::InputEv(_)) => {
                let work = match msg {
                    HelperMsg::InputMode { mode } => Input::Mode(mode),
                    HelperMsg::InputEv(event) => Input::Event(event),
                    _ => continue,
                };
                input
                    .send(work)
                    .ok()
                    .context("the input thread has ended")?;
                continue;
            }
            HelperMsg::ClipboardGuard { on } => {
                guard
                    .send(on)
                    .ok()
                    .context("the clipboard thread has ended")?;
                continue;
            }
            HelperMsg::AppClose { exe } => {
                let wait = Duration::from_millis(APP_CLOSE_MS);
                std::thread::Builder::new()
                    .name("close".into())
                    .spawn(move || close_programs(&exe, wait))?;
                continue;
            }
            HelperMsg::CapThumb {
                rid,
                max_w,
                quality,
            } => Job::Thumb {
                rid,
                max_w,
                quality,
            },
            HelperMsg::CapViewStart(args) => Job::ViewStart(args),
            HelperMsg::CapViewRefresh => Job::ViewRefresh,
            HelperMsg::CapViewStop => Job::ViewStop,
            _ => continue,
        };
        jobs.send(job).ok().context("the camera has ended")?;
    }
}

/// The helper opens no files: its log goes to the agent.
async fn send_lines(out: mpsc::Sender<Out>, lines: &Lines) -> Result<()> {
    loop {
        for text in lines.take() {
            out.send(Out::Json(HelperMsg::Log { text })).await?;
        }
        sleep(RETRY).await;
    }
}

/// Reports whether the lock screen is really there.
async fn watch_lock(out: mpsc::Sender<Out>) -> Result<()> {
    let mut last = None;
    loop {
        let state = lock_state();
        if last.as_ref() != Some(&state) {
            let msg = HelperMsg::LockState {
                shown: state.shown,
                error: state.error.clone(),
            };
            out.send(Out::Json(msg)).await?;
            last = Some(state);
        }
        sleep(LOCK_STATE_EVERY).await;
    }
}

/// Reports what the pictures of the screen do not show (V04S-03, V04S-04).
async fn watch_unseen(out: mpsc::Sender<Out>, clipboard: &AtomicBool) -> Result<()> {
    let mut last = None;
    let mut left: Option<Instant> = None;
    loop {
        if leave_strange_desktop().is_some() {
            left = Some(Instant::now());
        }
        let state = (
            left.is_some_and(|at| at.elapsed() < STRANGE_DESKTOP),
            cut(&hidden_from_pictures().unwrap_or_default()),
            clipboard.load(Ordering::SeqCst),
        );
        if last.as_ref() != Some(&state) {
            let (desktop, window, clipboard) = state.clone();
            let msg = HelperMsg::Unseen {
                desktop,
                window,
                clipboard,
            };
            out.send(Out::Json(msg)).await?;
            last = Some(state);
        }
        sleep(UNSEEN_EVERY).await;
    }
}

/// Reports the programs that are open, also behind the one in front.
async fn watch_programs(out: mpsc::Sender<Out>) -> Result<()> {
    let mut last = Vec::new();
    loop {
        let open = open_programs();
        let exes: Vec<String> = open.iter().take(OPEN_MAX).map(|exe| cut(exe)).collect();
        if exes != last {
            last.clone_from(&exes);
            out.send(Out::Json(HelperMsg::Programs { exes })).await?;
        }
        sleep(PROGRAMS_EVERY).await;
    }
}

/// Reports a new active window and the beginning and the end of a pause (2.6.1, 2.6.2).
async fn watch_user(out: mpsc::Sender<Out>) -> Result<()> {
    let mut every = tokio::time::interval(Duration::from_millis(ACTIVE_WINDOW_MS));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut last = None;
    let mut was_idle = false;
    loop {
        every.tick().await;
        // Without a window in use (for example during a lock) the last one stays.
        let window = active_window().map(|w| (w.exe, w.title, w.pid));
        if window.is_some() && window != last {
            if let Some((exe, title, pid)) = &window {
                let msg = HelperMsg::ActiveWindow {
                    exe: cut(exe),
                    title: cut(title),
                    pid: *pid,
                    ts_ms: now_ms(),
                };
                out.send(Out::Json(msg)).await?;
            }
            last = window;
        }
        let idle = idle_ms().is_some_and(|ms| ms >= IDLE_AFTER_MS);
        if idle != was_idle {
            was_idle = idle;
            let ts_ms = now_ms();
            out.send(Out::Json(HelperMsg::Idle { idle, ts_ms })).await?;
        }
    }
}

/// Writes one small picture of the desktop to a file.
#[cfg(feature = "dev-tools")]
pub fn dump_thumb(file: &str) -> Result<()> {
    enable_dpi_awareness();
    let mut camera = screen::Camera::new(Arc::default());
    let (_, _, jpeg) = camera.thumb(320, 60).map_err(anyhow::Error::msg)?;
    Ok(std::fs::write(file, jpeg)?)
}
