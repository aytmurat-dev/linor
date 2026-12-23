//! Pipe client: receives commands from the agent.

use anyhow::{ensure, Context, Result};
use linor_core::consts::AGENT_EXE;
use linor_core::proto::HelperMsg;
use linor_net::frame::{read_json, write_json};
use linor_win::lock::{enable_dpi_awareness, wait_unlocked, LockScreen, LockText};
use linor_win::pipe::{server_pid, server_session_id, PipeClient};
use linor_win::process::{process_exe_path, process_is_system, restrict_dll_search, session_of};
use linor_win::session::active_session;
use std::time::Duration;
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

async fn serve(mut pipe: NamedPipeClient, screen: &mut Option<LockScreen>) -> Result<()> {
    let user = active_session().map(|s| s.user).unwrap_or_default();
    let ready = HelperMsg::Ready {
        session_id: session_of(std::process::id())?,
        user: user.chars().take(MAX_USER_TEXT).collect(),
    };
    write_json(&mut pipe, &ready).await?;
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
