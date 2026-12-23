//! Pipe client: receives commands from the agent.

use anyhow::{ensure, Context, Result};
use linor_core::consts::{ACTIVE_WINDOW_MS, AGENT_EXE, IDLE_AFTER_MS};
use linor_core::proto::HelperMsg;
use linor_core::time::now_ms;
use linor_net::frame::{read_json, write_json};
use linor_win::lock::{enable_dpi_awareness, wait_unlocked, LockScreen, LockText};
use linor_win::pipe::{server_pid, server_session_id, PipeClient};
use linor_win::process::{process_exe_path, process_is_system, restrict_dll_search, session_of};
use linor_win::session::active_session;
use linor_win::window::{active_window, idle_ms};
use std::time::Duration;
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::windows::named_pipe::NamedPipeClient;
use tokio::time::{sleep, Instant};

const RETRY: Duration = Duration::from_secs(1);
const GIVE_UP: Duration = Duration::from_secs(30);
const MAX_USER_TEXT: usize = 260;

pub fn run(pipe: &str) -> Result<()> {
    restrict_dll_search()?;
    enable_dpi_awareness();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(client_loop(pipe));
    wait_unlocked();
    Ok(())
}

/// Ends when the agent cannot be reached for 30 seconds. The lock starts to open with the return.
async fn client_loop(pipe: &str) {
    let mut screen = None;
    let mut lost = Instant::now();
    while lost.elapsed() < GIVE_UP {
        if let Ok(client) = connect(pipe) {
            let _ = serve(client, &mut screen).await;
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

async fn serve(pipe: NamedPipeClient, screen: &mut Option<LockScreen>) -> Result<()> {
    let (reader, mut writer) = tokio::io::split(pipe);
    let user = active_session().map(|s| s.user).unwrap_or_default();
    let ready = HelperMsg::Ready {
        session_id: session_of(std::process::id())?,
        user: cut(&user),
    };
    write_json(&mut writer, &ready).await?;
    // Neither side is restarted after a cancellation, so half-read frames do not matter.
    tokio::select! {
        result = obey(reader, screen) => result,
        result = watch_user(writer) => result,
    }
}

/// Carries out the commands of the agent.
async fn obey(mut pipe: ReadHalf<NamedPipeClient>, screen: &mut Option<LockScreen>) -> Result<()> {
    loop {
        if let HelperMsg::Lock {
            on,
            title,
            text,
            pc_name,
        } = read_json(&mut pipe).await?
        {
            let content = LockText {
                title,
                text,
                pc_name,
            };
            match (on, screen.as_ref()) {
                (true, Some(open)) => open.set_text(content),
                (true, None) => *screen = Some(LockScreen::show(content)?),
                (false, _) => *screen = None,
            }
        }
    }
}

/// Reports a new active window and the beginning and the end of a pause (2.6.1, 2.6.2).
async fn watch_user(mut pipe: WriteHalf<NamedPipeClient>) -> Result<()> {
    let mut every = tokio::time::interval(Duration::from_millis(ACTIVE_WINDOW_MS));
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
                write_json(&mut pipe, &msg).await?;
            }
            last = window;
        }
        let idle = idle_ms().is_some_and(|ms| ms >= IDLE_AFTER_MS);
        if idle != was_idle {
            was_idle = idle;
            let ts_ms = now_ms();
            write_json(&mut pipe, &HelperMsg::Idle { idle, ts_ms }).await?;
        }
    }
}
