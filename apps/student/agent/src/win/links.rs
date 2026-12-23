//! Agent side of the helper and UI pipes (1.5.5).

use crate::app::App;
use crate::pipes::{serve_helper, serve_ui};
use crate::supervisor::Role;
use anyhow::Result;
use linor_core::consts::{PIPE_HELPER, PIPE_UI, SDDL_HELPER, SDDL_UI};
use linor_core::crypto::random_bytes;
use linor_win::pipe::{client_pid, PipeServer};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

/// Decides whether a client process may use the pipe of a role.
pub type Check = Arc<dyn Fn(Role, u32) -> bool + Send + Sync>;

pub struct Pipes {
    helper: PipeServer,
    ui: PipeServer,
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
    pub fn create() -> Result<Self> {
        let helper_name = random_name(PIPE_HELPER)?;
        let ui_name = random_name(PIPE_UI)?;
        Ok(Self {
            helper: PipeServer::create(&helper_name, SDDL_HELPER)?,
            ui: PipeServer::create(&ui_name, SDDL_UI)?,
            helper_name,
            ui_name,
        })
    }

    /// Serves both pipes for ever.
    pub fn serve(self, app: Arc<App>, check: Check) -> impl Future<Output = ()> + Send {
        let helper = accept_loop(self.helper, app.clone(), Role::Helper, check.clone());
        let ui = accept_loop(self.ui, app, Role::Ui, check);
        async {
            tokio::join!(helper, ui);
        }
    }
}

async fn accept_loop(mut server: PipeServer, app: Arc<App>, role: Role, check: Check) {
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
                if !matches!(ok, Ok(true)) {
                    tracing::warn!(?role, pid, "unexpected process on the pipe, disconnected");
                }
                matches!(ok, Ok(true))
            }
            Err(e) => {
                tracing::warn!(?role, "client process: {e}");
                false
            }
        };
        if !allowed {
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
