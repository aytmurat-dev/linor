//! Taking the computer out of its room (8.5.1).

use crate::app::App;
use crate::commands::{blocking, empty, log_admin, Reply};
use crate::conn::ConnCtx;
use crate::state::state_file;
use anyhow::{Context, Result};
use linor_core::consts::{
    LISTS_DIR, MEMBERSHIP_FILE, POLICY_BASE_FILE, POLICY_LESSON_FILE, POLICY_PREV_FILE, PUBLIC_DIR,
    ROOM_FILE, ROSTER_FILE, SOFT_JOBS_FILE, STATE_DIR, TEMPLATES_DIR, UPSTREAM_DNS_FILE,
    WALLPAPER_FILE,
};
use linor_core::state::remove_bad;
use linor_store::Db;
use std::io::{ErrorKind, Result as IoResult};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// Time for the answer to leave before the endpoints close.
const ANSWER_TIME: Duration = Duration::from_millis(500);

/// Deletes the binding and restarts the agent. The rest goes at the start, when no task can
/// write it again.
pub async fn unpair(app: &Arc<App>, ctx: &ConnCtx) -> Reply {
    let here = app.clone();
    blocking(move || -> Result<()> {
        // First the approval: an interruption leaves a computer that waits for approval.
        for name in [MEMBERSHIP_FILE, ROOM_FILE] {
            gone(std::fs::remove_file(state_file(&here.cfg.data_dir, name))).context(name)?;
        }
        Ok(())
    })
    .await?;
    log_admin(app, ctx, "unpaired", None);
    tracing::info!("taken out of the room");
    restart_after_answer(app);
    empty()
}

pub(crate) fn restart_after_answer(app: &Arc<App>) {
    let app = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(ANSWER_TIME).await;
        app.update.restart.store(true, Ordering::SeqCst);
        app.shutdown.send_replace(true);
    });
}

/// Called at the start, before the files are read. Without a room and an approval nothing of
/// the old room may stay. The firewall and the browsers follow from the missing policy.
pub fn clean(data_dir: &Path, db: &Db, restore_dns: impl FnOnce() -> Result<()>) {
    let file = |name| state_file(data_dir, name);
    // A damaged `room.json` is not an order to forget the room: its approval is still there.
    if file(ROOM_FILE).exists() || file(MEMBERSHIP_FILE).exists() {
        return;
    }
    let log = |name: &str, done: IoResult<()>| {
        if let Err(e) = gone(done) {
            tracing::error!("{name}: {e}");
        }
    };
    for name in [
        POLICY_BASE_FILE,
        POLICY_PREV_FILE,
        POLICY_LESSON_FILE,
        ROSTER_FILE,
        SOFT_JOBS_FILE,
        WALLPAPER_FILE,
    ] {
        log(name, std::fs::remove_file(file(name)));
    }
    log("damaged files", remove_bad(&data_dir.join(STATE_DIR)));
    for name in [TEMPLATES_DIR, LISTS_DIR] {
        log(name, std::fs::remove_dir_all(file(name)));
    }
    log(
        PUBLIC_DIR,
        std::fs::remove_dir_all(data_dir.join(PUBLIC_DIR)),
    );
    // Names and sites of the students are not for the next room.
    if let Err(e) = db.clear_events() {
        tracing::error!("log of the old room: {e}");
    }
    let dns = file(UPSTREAM_DNS_FILE);
    if dns.exists() {
        match restore_dns() {
            // The next policy has to save the setting of that time.
            Ok(()) => log(UPSTREAM_DNS_FILE, std::fs::remove_file(dns)),
            Err(e) => tracing::error!("DNS: {e:#}"),
        }
    }
}

pub(crate) fn gone(result: IoResult<()>) -> IoResult<()> {
    match result {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
