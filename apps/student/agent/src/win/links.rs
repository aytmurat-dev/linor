//! Agent side of the helper and UI pipes (1.5.5).

use crate::app::App;
use crate::nmh::serve_browser;
use crate::pipes::{serve_helper, serve_ui};
use crate::supervisor::Role;
use anyhow::Result;
use linor_core::consts::{
    NMH_EXE, NMH_MAX_CLIENTS, NMH_PIPE_FILE, PIPE_HELPER, PIPE_NMH, PIPE_UI, SDDL_HELPER, SDDL_NMH,
    SDDL_UI,
};
use linor_core::crypto::random_bytes;
use linor_core::state::atomic_write;
use linor_win::pipe::{client_exe_path, client_pid, PipeServer};
use linor_win::process::browser_of;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

/// Decides whether a client process may use the pipe of a role.
pub type Check = Arc<dyn Fn(Role, u32) -> bool + Send + Sync>;

pub struct Pipes {
    helper: PipeServer,
    ui: PipeServer,
    nmh: PipeServer,
    /// The only program that may use the pipe of the browsers.
    nmh_exe: PathBuf,
    pub helper_name: String,
    pub ui_name: String,
}

fn random_name(prefix: &str) -> Result<String> {
    let suffix: String = random_bytes::<16>()?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(format!("{prefix}-{suffix}"))
}

impl Pipes {
    /// Also writes the name of the browsers' pipe into `bin`, the directory of the programs.
    pub fn create(bin: &Path) -> Result<Self> {
        let helper_name = random_name(PIPE_HELPER)?;
        let ui_name = random_name(PIPE_UI)?;
        let nmh_name = random_name(PIPE_NMH)?;
        let nmh = PipeServer::create(&nmh_name, SDDL_NMH)?;
        atomic_write(&bin.join(NMH_PIPE_FILE), nmh_name.as_bytes())?;
        Ok(Self {
            nmh,
            nmh_exe: bin.join(NMH_EXE),
            helper: PipeServer::create(&helper_name, SDDL_HELPER)?,
            ui: PipeServer::create(&ui_name, SDDL_UI)?,
            helper_name,
            ui_name,
        })
    }

    /// Serves the pipes for ever.
    pub fn serve(self, app: Arc<App>, check: Check) -> impl Future<Output = ()> + Send {
        let helper = accept_loop(self.helper, app.clone(), Role::Helper, check.clone());
        let ui = accept_loop(self.ui, app.clone(), Role::Ui, check);
        let nmh = accept_browsers(self.nmh, app, self.nmh_exe);
        async {
            tokio::join!(helper, ui, nmh);
        }
    }
}

/// Any program of the student can connect again and again.
const REFUSED_PAUSE: Duration = Duration::from_millis(100);
const REFUSED_LOG: Duration = Duration::from_secs(60);

/// Lets through one line of the log in a minute.
#[derive(Default)]
struct Refused(Option<Instant>);

impl Refused {
    fn log(&mut self) -> bool {
        let due = self.0.is_none_or(|at| at.elapsed() >= REFUSED_LOG);
        if due {
            self.0 = Some(Instant::now());
        }
        due
    }
}

async fn accept_loop(mut server: PipeServer, app: Arc<App>, role: Role, check: Check) {
    let mut refused = Refused::default();
    loop {
        let pipe = match server.accept().await {
            Ok(pipe) => pipe,
            Err(e) => {
                tracing::error!(?role, "pipe: {e}");
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        };
        let allowed = match client_pid(&pipe) {
            Ok(pid) => {
                let check = check.clone();
                let ok = tokio::task::spawn_blocking(move || check(role, pid)).await;
                if !matches!(ok, Ok(true)) && refused.log() {
                    tracing::warn!(?role, pid, "unexpected process on the pipe, disconnected");
                }
                matches!(ok, Ok(true))
            }
            Err(e) => {
                if refused.log() {
                    tracing::warn!(?role, "client process: {e}");
                }
                false
            }
        };
        if !allowed {
            tokio::time::sleep(REFUSED_PAUSE).await;
            continue;
        }
        // Attaching replaces the previous client; its task then ends.
        let app = app.clone();
        match role {
            Role::Helper => {
                let rx = app.helper.attach();
                tokio::spawn(async move {
                    if let Err(e) = serve_helper(&app, pipe, rx).await {
                        // A client that was replaced by a newer one ends without an error.
                        tracing::info!(?role, "pipe closed: {e}");
                        app.helper_gone();
                    }
                });
            }
            Role::Ui => {
                let rx = app.ui.attach();
                tokio::spawn(async move {
                    if let Err(e) = serve_ui(&app, pipe, rx).await {
                        tracing::info!(?role, "pipe closed: {e}");
                    }
                });
            }
        }
    }
}

/// Browsers start these clients, so the agent knows only the path of their program (5.2.5).
async fn accept_browsers(mut server: PipeServer, app: Arc<App>, exe: PathBuf) {
    let slots = Arc::new(Semaphore::new(NMH_MAX_CLIENTS));
    let mut refused = Refused::default();
    loop {
        let pipe = match server.accept().await {
            Ok(pipe) => pipe,
            Err(e) => {
                tracing::error!("pipe of the browsers: {e}");
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        };
        // A student can start the host without a browser and write anything (V06S-06). A program
        // with the name of a browser still gets through, so the log of pages proves nothing.
        let started = client_pid(&pipe).is_ok_and(|pid| browser_of(pid).is_some());
        match client_exe_path(&pipe) {
            Ok(path) if started && path.as_os_str().eq_ignore_ascii_case(&exe) => {}
            Ok(path) => {
                if refused.log() {
                    tracing::warn!(path = %path.display(), "unexpected program on the pipe of the browsers");
                }
                tokio::time::sleep(REFUSED_PAUSE).await;
                continue;
            }
            Err(e) => {
                if refused.log() {
                    tracing::warn!("client of the browsers' pipe: {e}");
                }
                tokio::time::sleep(REFUSED_PAUSE).await;
                continue;
            }
        }
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            tracing::warn!("too many browsers");
            continue;
        };
        let app = app.clone();
        tokio::spawn(async move {
            if let Err(e) = serve_browser(&app, pipe).await {
                tracing::info!("browser is gone: {e}");
            }
            drop(slot);
        });
    }
}
