//! Service body: starts the agent, restarts it when it ends, stops it on request.

use crate::backoff::{next_delay, CrashLoop, Rollback};
use crate::versions;
use crate::watchdog::fails_open;
use anyhow::{ensure, Context, Result};
use linor_core::consts::{
    AGENT_EXE, BIN_DIR, CURRENT_FILE, EARLY_FAILURE_MS, LOGS_DIR, STOP_EVENT,
};
use linor_core::crypto::random_bytes;
use linor_win::event::{NamedEvent, SYSTEM_ONLY};
use linor_win::netcfg::guard_dns_restore;
use linor_win::paths::data_dir;
use linor_win::proc::system_dir;
use linor_win::process::stop_programs_in;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const STOP_WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);

pub fn run() -> Result<()> {
    // Without a log the work goes on.
    let _guard = linor_core::logging::init(&data_dir().join(LOGS_DIR), "launcher.log", false)
        .inspect_err(|e| eprintln!("log: {e}"));
    tracing::info!("launcher {} starts", env!("CARGO_PKG_VERSION"));
    linor_win::service::run(body)?;
    tracing::info!("launcher ends");
    Ok(())
}

fn body(stop: &Receiver<()>) -> bool {
    let data = data_dir();
    match create_stop_event(&data) {
        Ok(event) => {
            supervise(&data, &event, stop);
            true
        }
        Err(e) => {
            tracing::error!("stop event: {e:#}");
            false
        }
    }
}

/// The stop event and the name under which the agent opens it.
struct StopEvent {
    event: NamedEvent,
    name: String,
}

/// Creates the stop event. If it already exists, an agent of a crashed launcher is still
/// running: it is asked to stop first, otherwise two agents would fight for the ports.
///
/// Any user may occupy the fixed name while the service is not running. Such an event is
/// never used: the agent then gets a random name, which nobody can occupy in advance.
fn create_stop_event(data: &Path) -> Result<StopEvent> {
    let deadline = Instant::now() + STOP_WAIT;
    loop {
        match own_event(STOP_EVENT) {
            Ok(event) if !event.existed() => {
                return Ok(StopEvent {
                    event,
                    name: STOP_EVENT.into(),
                })
            }
            Ok(event) if Instant::now() < deadline => {
                event.set()?;
                drop(event);
                std::thread::sleep(POLL);
            }
            Ok(_) => {
                tracing::error!("an old agent does not stop");
                break;
            }
            Err(e) => {
                tracing::error!("{STOP_EVENT} cannot be used: {e:#}");
                break;
            }
        }
    }
    // An old agent that cannot be asked to stop is terminated.
    if let Err(e) = stop_programs_in(&data.join(BIN_DIR), &[AGENT_EXE]) {
        tracing::error!("old agent: {e}");
    }
    let name = random_name()?;
    let event = own_event(&name)?;
    ensure!(!event.existed(), "{name} already exists");
    Ok(StopEvent { event, name })
}

/// Creates the event, or opens the one of another SYSTEM process.
fn own_event(name: &str) -> Result<NamedEvent> {
    let event = NamedEvent::create(name, SYSTEM_ONLY)?;
    ensure!(
        !event.existed() || event.owner_is_system()?,
        "it belongs to another account"
    );
    Ok(event)
}

fn random_name() -> Result<String> {
    let suffix = u128::from_le_bytes(random_bytes()?);
    Ok(format!("{STOP_EVENT}-{suffix:032x}"))
}

fn agent_path(data: &Path) -> Result<PathBuf> {
    let version = versions::read(data, CURRENT_FILE)?;
    Ok(data.join(BIN_DIR).join(version).join(AGENT_EXE))
}

fn start_agent(data: &Path, stop_event: &str) -> Result<Child> {
    let exe = agent_path(data)?;
    let child = Command::new(&exe)
        .args(["--stop-event", stop_event])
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

fn supervise(data: &Path, event: &StopEvent, stop: &Receiver<()>) {
    let mut failures = 0;
    let mut crash_loop = CrashLoop::default();
    let mut rollback = Rollback::default();
    loop {
        let started = Instant::now();
        let mut proved = versions::is_proved(data);
        let code = match start_agent(data, &event.name) {
            Ok(mut child) => loop {
                if !proved && started.elapsed() >= Duration::from_millis(EARLY_FAILURE_MS) {
                    proved = true;
                    if let Err(e) = versions::prove(data) {
                        tracing::error!("{e:#}");
                    }
                }
                match child.try_wait() {
                    Ok(Some(status)) => break status.code(),
                    Ok(None) => {}
                    Err(e) => tracing::error!("waiting for the agent: {e}"),
                }
                if stop_requested(stop, POLL) {
                    stop_agent(&mut child, &event.event);
                    return;
                }
            },
            Err(e) => {
                tracing::error!("cannot start the agent: {e:#}");
                None
            }
        };
        if rollback.due(started.elapsed(), code, proved, Instant::now()) {
            match versions::roll_back(data) {
                Ok(Some((bad, good))) => {
                    tracing::error!(bad, good, "rollback");
                    failures = 0;
                    continue;
                }
                Ok(None) => {}
                Err(e) => tracing::error!("rollback failed: {e:#}"),
            }
        }
        let delay = next_delay(&mut failures, started.elapsed(), code);
        tracing::warn!(?code, ?delay, "agent is not running, restart");
        if crash_loop.report(failures, Instant::now()) {
            tracing::error!(failures, "crash_loop");
        }
        // Every start of the agent sends the adapters to its DNS server again and renews the
        // heartbeat, so the watchdog does not see this.
        if CrashLoop::is_loop(failures) && fails_open(data) {
            if let Err(e) = guard_dns_restore(data) {
                tracing::error!("DNS: {e}");
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs as an ordinary account, which is exactly the case that must be refused.
    #[test]
    fn foreign_event_is_not_used() {
        if linor_win::process::process_is_system(std::process::id()).unwrap() {
            eprintln!("skipped: the test itself is SYSTEM");
            return;
        }
        let name = format!("Local\\linor-test-stop-{}", std::process::id());
        let _squatter = NamedEvent::create(&name, "D:P(A;;GA;;;WD)").unwrap();
        assert!(own_event(&name).is_err());
        assert_ne!(random_name().unwrap(), random_name().unwrap());
    }
}
