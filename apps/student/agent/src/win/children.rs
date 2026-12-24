//! Starts and stops the helper and the student UI (1.5.4–1.5.6).

use crate::app::{lock, App};
use crate::run::backoff;
use crate::supervisor::{decide, Action, Role, RoleState};
use linor_core::consts::{HELPER_EXE, STUDENT_UI_EXE};
use linor_win::process::{process_exe_path, stop_programs_in, ChildProcess};
use linor_win::session::{active_session, spawn_as_system_in_session, spawn_as_user};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::time::MissedTickBehavior;

const PERIOD: Duration = Duration::from_secs(2);
/// A program that ran so long did not fail at its start.
const STABLE: Duration = Duration::from_secs(60);
/// Starts without a pause: somebody may just have closed the program.
const FREE_RETRIES: u32 = 3;
const RETRY_MAX: Duration = Duration::from_secs(30);

struct Child {
    process: ChildProcess,
    session: u32,
    started: Instant,
}

/// One supervised program.
struct Slot {
    exe: PathBuf,
    pipe: String,
    child: Option<Child>,
    /// Starts in a row that did not last.
    failures: u32,
    retry_at: Option<Instant>,
}

impl Slot {
    fn state(&self) -> RoleState {
        let child = self.child.as_ref().filter(|c| c.process.is_running());
        RoleState {
            running_in: child.map(|c| c.session),
            available: self.exe.is_file(),
        }
    }

    /// A program that ends at once again and again must not keep the computer busy.
    fn failed(&mut self) {
        self.failures += 1;
        let pause = match self.failures.checked_sub(FREE_RETRIES) {
            None | Some(0) => Duration::ZERO,
            Some(n) => backoff(n, RETRY_MAX),
        };
        self.retry_at = Some(Instant::now() + pause);
    }

    /// Forgets a program that has ended by itself.
    fn check(&mut self) {
        let Some(child) = self.child.take_if(|c| !c.process.is_running()) else {
            return;
        };
        if child.started.elapsed() >= STABLE {
            self.failures = 0;
        }
        self.failed();
        tracing::warn!(failures = self.failures, "{} has ended", self.exe.display());
    }

    fn stop(&mut self) {
        // Another user may have what this one lacked.
        self.failures = 0;
        self.retry_at = None;
        if let Some(child) = self.child.take() {
            if let Err(e) = child.process.kill() {
                tracing::error!("cannot stop {}: {e}", self.exe.display());
            }
        }
    }
}

struct Slots {
    helper: Slot,
    ui: Slot,
}

impl Slots {
    fn slot(&mut self, role: Role) -> &mut Slot {
        match role {
            Role::Helper => &mut self.helper,
            Role::Ui => &mut self.ui,
        }
    }
}

pub struct Children(Mutex<Slots>);

/// Windows compares file names without case.
fn same_path(a: &Path, b: &Path) -> bool {
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    lower(a) == lower(b)
}

/// A student can start the UI by hand, and it would stand beside the real one.
fn stop_copies(ui: &Path) {
    let bin = ui.parent().and_then(Path::parent);
    if let Some(Err(e)) = bin.map(|bin| stop_programs_in(bin, &[STUDENT_UI_EXE])) {
        tracing::error!("copies of the student UI: {e}");
    }
}

impl Children {
    /// `dir`: the directory of the agent itself.
    pub fn new(dir: &Path, helper_pipe: &str, ui_pipe: &str) -> Self {
        let slot = |exe: &str, pipe: &str| Slot {
            exe: dir.join(exe),
            pipe: pipe.to_owned(),
            child: None,
            failures: 0,
            retry_at: None,
        };
        Self(Mutex::new(Slots {
            helper: slot(HELPER_EXE, helper_pipe),
            ui: slot(STUDENT_UI_EXE, ui_pipe),
        }))
    }

    /// The process was started by this agent for this role from the expected file.
    pub fn is_expected(&self, role: Role, pid: u32) -> bool {
        let mut slots = lock(&self.0);
        let slot = slots.slot(role);
        let started = slot.child.as_ref().is_some_and(|c| c.process.pid() == pid);
        started && process_exe_path(pid).is_ok_and(|path| same_path(&path, &slot.exe))
    }

    /// One supervision step; returns the active session. `ui_blocked` counts the starts of
    /// the student UI in a row that AppLocker has stopped.
    pub fn step(&self, ui_blocked: &AtomicU32) -> Option<u32> {
        let session = active_session().map(|s| s.id);
        let mut slots = lock(&self.0);
        slots.helper.check();
        slots.ui.check();
        for action in decide(session, slots.helper.state(), slots.ui.state()) {
            match action {
                Action::Stop(role) => slots.slot(role).stop(),
                Action::Start(role, session) => {
                    let slot = slots.slot(role);
                    if slot.retry_at.is_some_and(|at| Instant::now() < at) {
                        continue;
                    }
                    if role == Role::Ui {
                        stop_copies(&slot.exe);
                    }
                    let args = ["--pipe", &slot.pipe];
                    let started = match role {
                        Role::Helper => spawn_as_system_in_session(&slot.exe, &args, session),
                        Role::Ui => spawn_as_user(&slot.exe, &args, session),
                    };
                    if role == Role::Ui {
                        match &started {
                            Ok(_) => ui_blocked.store(0, Ordering::SeqCst),
                            Err(e) if e.is_blocked_program() => {
                                ui_blocked.fetch_add(1, Ordering::SeqCst);
                            }
                            Err(_) => {}
                        }
                    }
                    match started {
                        Ok(process) => {
                            tracing::info!(?role, session, pid = process.pid(), "started");
                            slot.child = Some(Child {
                                process,
                                session,
                                started: Instant::now(),
                            });
                        }
                        Err(e) => {
                            tracing::error!(?role, session, "cannot start: {e}");
                            slot.failed();
                        }
                    }
                }
            }
        }
        session
    }

    pub fn stop_all(&self) {
        let mut slots = lock(&self.0);
        slots.helper.stop();
        slots.ui.stop();
    }
}

pub async fn supervise(app: Arc<App>, children: Arc<Children>) {
    let mut every = tokio::time::interval(PERIOD);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        let (children, here) = (children.clone(), app.clone());
        let step = move || children.step(&here.ui_blocked);
        if let Ok(session) = tokio::task::spawn_blocking(step).await {
            app.session_changed(session);
        }
    }
}
