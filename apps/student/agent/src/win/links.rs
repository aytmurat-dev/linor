//! Agent side of the helper and UI pipes (1.5.5).

use crate::app::{App, Link};
use crate::supervisor::Role;
use anyhow::Result;
use linor_core::consts::{PIPE_HELPER, PIPE_UI, SDDL_HELPER, SDDL_UI};
use linor_core::crypto::random_bytes;
use linor_core::proto::{HelperMsg, UiMsg};
use linor_net::frame::{read_json, write_json, FrameError};
use linor_win::pipe::{client_pid, PipeServer};
use serde::{de::DeserializeOwned, Serialize};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc::UnboundedReceiver;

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
        let helper = accept_loop(
            self.helper,
            app.clone(),
            Role::Helper,
            check.clone(),
            |app| &app.helper,
            |app, msg| match msg {
                HelperMsg::Ready { session_id, .. } => {
                    tracing::info!(session_id, "helper is ready");
                    app.helper_ready();
                }
                HelperMsg::ActiveWindow { exe, title, .. } => app.window_changed(exe, title),
                HelperMsg::Idle { idle, .. } => app.idle_changed(idle),
                HelperMsg::Lock { .. } | HelperMsg::Unknown => {}
            },
            App::helper_gone,
        );
        let ui = accept_loop(
            self.ui,
            app,
            Role::Ui,
            check,
            |app| &app.ui,
            |app, msg| {
                if let UiMsg::Ready { session_id } = msg {
                    tracing::info!(session_id, "student UI is ready");
                    app.ui_ready(session_id);
                }
            },
            |_| {},
        );
        async {
            tokio::join!(helper, ui);
        }
    }
}

async fn accept_loop<T>(
    mut server: PipeServer,
    app: Arc<App>,
    role: Role,
    check: Check,
    link: fn(&App) -> &Link<T>,
    on_msg: fn(&App, T),
    on_lost: fn(&App),
) where
    T: Serialize + DeserializeOwned + Send + Sync + 'static,
{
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
        let rx = link(&app).attach();
        let app = app.clone();
        tokio::spawn(async move {
            if let Err(e) = serve_client(pipe, rx, |msg| on_msg(&app, msg)).await {
                // A client that was replaced by a newer one ends without an error.
                tracing::info!(?role, "pipe closed: {e}");
                on_lost(&app);
            }
        });
    }
}

async fn serve_client<T>(
    pipe: impl AsyncRead + AsyncWrite,
    mut rx: UnboundedReceiver<T>,
    on_msg: impl Fn(T),
) -> Result<(), FrameError>
where
    T: Serialize + DeserializeOwned,
{
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let read = async {
        loop {
            on_msg(read_json::<_, T>(&mut reader).await?);
        }
    };
    let write = async {
        while let Some(msg) = rx.recv().await {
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
