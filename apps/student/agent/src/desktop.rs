//! What the student may change in Windows (Phase 11), and the picture of the room on the
//! desktop (11.6).

use crate::app::{lock, App};
use crate::commands::{
    blocking, check, check_caller, data, log_admin, owned_lesson, parse, CmdError, Reply,
};
use crate::conn::ConnCtx;
use crate::state::state_file;
use crate::update::{receive, TempFile};
use anyhow::{Context, Result};
use linor_core::consts::{ENSURE_STATE_INTERVAL_MS, PROBLEM_FOREIGN, PUBLIC_DIR, WALLPAPER_FILE};
use linor_core::policy::base::WindowsPolicy;
use linor_core::proto::{ErrCode, UiMsg};
use linor_core::restrict::{wanted, Picture};
use linor_core::state::{atomic_write, read_json_opt};
use linor_core::wallpaper::{jpeg_size, Wallpaper, WallpaperStyle};
use linor_net::frame::write_bin;
use linor_net::iroh::endpoint::{RecvStream, SendStream};
use linor_net::rpc::reply_ok;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use uuid::Uuid;

/// Before the next attempt after a failure, for example while a student is logging on.
const RETRY: Duration = Duration::from_secs(5);

pub struct Desktop {
    /// Held while a picture is received.
    gate: tokio::sync::Mutex<()>,
    wallpaper: Mutex<Option<Wallpaper>>,
    /// What the present student UI knows already.
    told: Mutex<Option<(WindowsPolicy, UiMsg)>>,
    pub wake: Notify,
}

impl Desktop {
    pub fn load(data_dir: &Path) -> Self {
        let file = state_file(data_dir, WALLPAPER_FILE);
        let wallpaper = read_json_opt(&file).unwrap_or_else(|e| {
            tracing::error!("{}: {e}", file.display());
            None
        });
        Self {
            gate: tokio::sync::Mutex::default(),
            wallpaper: Mutex::new(wallpaper),
            told: Mutex::default(),
            wake: Notify::new(),
        }
    }

    /// What the teachers have set last.
    pub fn wallpaper(&self) -> Option<Wallpaper> {
        lock(&self.wallpaper).clone()
    }

    pub(crate) fn ui_ready(&self) {
        *lock(&self.told) = None;
        self.wake.notify_one();
    }
}

fn public_dir(app: &App) -> PathBuf {
    app.cfg.data_dir.join(PUBLIC_DIR)
}

/// A new name for every picture: Windows remembers the old one by its name.
fn picture_file(app: &App, sha256: &str) -> PathBuf {
    public_dir(app).join(format!("wallpaper-{sha256}.jpg"))
}

// ---- restrictions ----

/// Returns whether the user is an administrator, and whether somebody else has decided a value.
fn restrict(app: &App, policy: &WindowsPolicy, picture: Option<Picture>) -> Result<(bool, bool)> {
    let user = app.platform.session_user()?;
    let admin = user.as_ref().is_some_and(|u| u.admin);
    let mut wanted = wanted(policy, picture);
    if admin {
        // An administrator works freely, also when this account belonged to a student before.
        wanted.retain(|(place, _)| !place.user);
    }
    let foreign = app
        .platform
        .restrict(user.as_ref().map(|u| u.sid.as_str()), &wanted)?;
    Ok((admin, foreign))
}

async fn apply(app: &Arc<App>) -> Result<()> {
    let policy = app.guard.policy();
    let policy = policy.map_or_else(WindowsPolicy::default, |p| p.base.settings.windows);
    let wallpaper = app.desktop.wallpaper().filter(Wallpaper::has_picture);
    let style = wallpaper.as_ref().map_or(WallpaperStyle::Fill, |w| w.style);
    let path = wallpaper.map_or_else(String::new, |w| {
        picture_file(app, &w.sha256).to_string_lossy().into_owned()
    });

    let (here, windows, picture) = (app.clone(), policy, path.clone());
    let (admin, foreign) = tokio::task::spawn_blocking(move || {
        let picture = (!picture.is_empty()).then_some(Picture {
            path: &picture,
            style: style.policy(),
        });
        restrict(&here, &windows, picture)
    })
    .await??;
    app.inner().user_admin = admin;
    app.set_problem(PROBLEM_FOREIGN, foreign);

    let msg = UiMsg::Desktop {
        path: if admin { String::new() } else { path },
        style,
        locked: policy.wallpaper_locked && !admin,
    };
    let next = Some((policy, msg));
    let mut told = lock(&app.desktop.told);
    if *told != next {
        let sent = next.as_ref().is_some_and(|(_, m)| app.ui.send(m.clone()));
        *told = next.filter(|_| sent);
    }
    Ok(())
}

/// Keeps the restrictions in place for whoever is logged on.
pub async fn desktop_loop(app: Arc<App>) {
    let mut wait = Duration::ZERO;
    loop {
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = app.desktop.wake.notified() => {}
        }
        wait = match apply(&app).await {
            Ok(()) => Duration::from_millis(ENSURE_STATE_INTERVAL_MS),
            Err(e) => {
                tracing::error!("restrictions of Windows: {e:#}");
                RETRY
            }
        };
    }
}

// ---- picture of the room ----

/// The bytes follow the request. A picture without bytes takes the present one away.
pub async fn set(app: &Arc<App>, ctx: &ConnCtx, args: Value, recv: &mut RecvStream) -> Reply {
    const OP: &str = "wallpaper.set";
    check_caller(app, ctx, OP)?;
    let new: Wallpaper = parse(args)?;
    check(new.check(app.clock.now_ms()))?;
    let _gate = app.desktop.gate.lock().await;
    if let Some(old) = app.desktop.wallpaper() {
        if new.set_ms <= old.set_ms {
            return Err(CmdError::new(ErrCode::Conflict, "a newer picture is here"));
        }
    }
    let mut guard = TempFile(None);
    if new.has_picture() {
        let (platform, dir) = (app.platform.clone(), public_dir(app));
        blocking(move || platform.prepare_public_dir(&dir)).await?;
        let target = picture_file(app, &new.sha256);
        let part = target.with_extension("part");
        guard = TempFile(Some(part.clone()));
        receive(recv, &part, new.size.into(), &new.sha256).await?;
        let from = part.clone();
        let bytes = blocking(move || std::fs::read(from)).await?;
        if jpeg_size(&bytes).is_none() {
            return Err(CmdError::new(ErrCode::BadRequest, "not a picture"));
        }
        // The lesson may have ended during the upload.
        owned_lesson(app, &mut app.inner(), ctx, OP)?;
        blocking(move || std::fs::rename(part, target)).await?;
    }
    let (here, stored) = (app.clone(), new.clone());
    blocking(move || store(&here, stored)).await?;
    guard.keep();
    log_admin(app, ctx, "wallpaper", Some(&new.by));
    app.desktop.wake.notify_one();
    app.changed();
    data(&new)
}

fn store(app: &App, new: Wallpaper) -> Result<()> {
    let file = state_file(&app.cfg.data_dir, WALLPAPER_FILE);
    atomic_write(&file, &serde_json::to_vec(&new)?).context(WALLPAPER_FILE)?;
    let keep = picture_file(app, &new.sha256);
    let old = lock(&app.desktop.wallpaper).replace(new);
    // The one before is on the screen until the student UI has changed it, and Windows has its
    // own copy then.
    let before = old.map(|w| picture_file(app, &w.sha256));
    let Ok(list) = std::fs::read_dir(public_dir(app)) else {
        return Ok(());
    };
    for path in list.flatten().map(|e| e.path()) {
        if path != keep && Some(&path) != before.as_ref() {
            if let Err(e) = std::fs::remove_file(&path) {
                tracing::warn!("{}: {e}", path.display());
            }
        }
    }
    Ok(())
}

/// The present picture, for the computers that have missed it.
pub async fn get(
    app: &Arc<App>,
    ctx: &ConnCtx,
    id: Uuid,
    send: &mut SendStream,
) -> Result<(), CmdError> {
    check_caller(app, ctx, "wallpaper.get")?;
    let missing = || CmdError::new(ErrCode::NotFound, "no picture");
    let wallpaper = app.desktop.wallpaper().filter(Wallpaper::has_picture);
    let wallpaper = wallpaper.ok_or_else(missing)?;
    let file = picture_file(app, &wallpaper.sha256);
    let bytes = blocking(move || std::fs::read(file)).await?;
    let result = async {
        reply_ok(send, id, &wallpaper).await?;
        write_bin(send, &bytes).await
    };
    // The answer has begun, so an error only ends the stream.
    if let Err(e) = result.await {
        tracing::debug!("wallpaper.get: {e}");
    }
    Ok(())
}
