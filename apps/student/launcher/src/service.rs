//! Service body: starts the agent, restarts it when it ends, stops it on request.

use crate::backoff::next_delay;
use anyhow::{bail, Context, Result};
use linor_core::consts::{AGENT_EXE, BIN_DIR, CURRENT_FILE, LOGS_DIR, STOP_EVENT};
use linor_win::event::NamedEvent;
use linor_win::paths::data_dir;
use linor_win::proc::system_dir;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const STOP_WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);

pub fn run() -> Result<()> {
    let _guard = linor_core::logging::init(&data_dir().join(LOGS_DIR), "launcher.log", false)?;
    tracing::info!("launcher {} starts", env!("CARGO_PKG_VERSION"));
    linor_win::service::run(body)?;
    tracing::info!("launcher ends");
    Ok(())
}

fn body(stop: &Receiver<()>) {
    match create_stop_event() {
        Ok(event) => supervise(&data_dir(), &event, stop),
        Err(e) => tracing::error!("stop event: {e:#}"),
    }
}

/// Creates the stop event. If it already exists, an agent of a crashed launcher is still
/// running: it is asked to stop first, otherwise two agents would fight for the ports.
fn create_stop_event() -> Result<NamedEvent> {
    let deadline = Instant::now() + STOP_WAIT;
    loop {
        let event = NamedEvent::create(STOP_EVENT)?;
        if !event.existed() {
            return Ok(event);
        }
        if Instant::now() >= deadline {
            tracing::error!("the stop event is still held by another process");
            event.reset()?;
            return Ok(event);
        }
        event.set()?;
        drop(event);
        std::thread::sleep(POLL);
    }
}

fn agent_path(data: &Path) -> Result<PathBuf> {
    let file = data.join(CURRENT_FILE);
    let text = std::fs::read_to_string(&file).with_context(|| file.display().to_string())?;
    let version = text.trim();
    let valid = !version.is_empty()
        && !version.starts_with('.')
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b));
    if !valid {
        bail!("{} holds an invalid version", file.display());
    }
    Ok(data.join(BIN_DIR).join(version).join(AGENT_EXE))
}

fn start_agent(data: &Path) -> Result<Child> {
    let exe = agent_path(data)?;
    let child = Command::new(&exe)
        .current_dir(system_dir())
        .spawn()
        .with_context(|| exe.display().to_string())?;
    tracing::info!(pid = child.id(), "agent started: {}", exe.display());
    Ok(child)
}

/// Waits for a stop request. A closed channel also means stop.
fn stop_requested(stop: &Receiver<()>, wait: Duration) -> bool {
    !matches!(stop.recv_timeout(wait), Err(RecvTimeoutError::Timeout))
}

fn supervise(data: &Path, event: &NamedEvent, stop: &Receiver<()>) {
    let mut failures = 0;
    loop {
        let started = Instant::now();
        let code = match start_agent(data) {
            Ok(mut child) => loop {
                match child.try_wait() {
                    Ok(Some(status)) => break status.code(),
                    Ok(None) => {}
                    Err(e) => tracing::error!("waiting for the agent: {e}"),
                }
                if stop_requested(stop, POLL) {
                    stop_agent(&mut child, event);
                    return;
                }
            },
            Err(e) => {
                tracing::error!("cannot start the agent: {e:#}");
                None
            }
        };
        let delay = next_delay(&mut failures, started.elapsed(), code);
        tracing::warn!(?code, ?delay, "agent is not running, restart");
        if !delay.is_zero() && stop_requested(stop, delay) {
            return;
        }
    }
}

fn stop_agent(child: &mut Child, event: &NamedEvent) {
    if let Err(e) = event.set() {
        tracing::error!("stop event: {e}");
    }
    let deadline = Instant::now() + STOP_WAIT;
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            tracing::info!(code = ?status.code(), "agent stopped");
            return;
        }
        std::thread::sleep(POLL);
    }
    tracing::warn!("agent did not stop in time, terminating it");
    let _ = child.kill();
    let _ = child.wait();
}
