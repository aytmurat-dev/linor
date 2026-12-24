//! Events for the pages.

use crate::app::App;
use crate::engine::{snapshot, RoomSnapshot};
use crate::screens::lock;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// `RoomSnapshot | null`, at most four times a second.
const ROOM_STATE: &str = "room_state";
/// The administration section locked itself.
const ADMIN_LOCKED: &str = "admin_locked";
/// `bool`: the list of revoked permits has to be signed again.
const REVOCATIONS_STALE: &str = "revocations_stale";
/// Name of the administrator who took the room.
const TAKEN_OVER: &str = "taken_over";
/// The code for new computers has no answers left.
const PAIR_FULL: &str = "pair_full";
/// The person closes the window while a lesson is running.
const CLOSE_ASKED: &str = "close_asked";
const EVERY: Duration = Duration::from_millis(250);

fn emit(handle: &AppHandle, name: &str, payload: impl serde::Serialize + Clone) {
    if let Err(e) = handle.emit(name, payload) {
        tracing::error!("{name}: {e}");
    }
}

pub fn ask_close(handle: &AppHandle) {
    emit(handle, CLOSE_ASKED, ());
}

pub async fn run(handle: AppHandle, app: Arc<App>) {
    let mut last: Option<RoomSnapshot> = None;
    let mut stale = false;
    let mut every = tokio::time::interval(EVERY);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        match snapshot(&app) {
            Ok(now) if now != last => {
                emit(&handle, ROOM_STATE, now.clone());
                last = now;
            }
            Ok(_) => {}
            Err(e) => tracing::error!("snapshot: {e}"),
        }
        let taken = lock(&app.engine.taken_over).take();
        if let Some(owner) = taken {
            emit(&handle, TAKEN_OVER, owner);
        }
        if app.revocations.is_stale() != stale {
            stale = !stale;
            emit(&handle, REVOCATIONS_STALE, stale);
        }
        if app.pairing.full.swap(false, Ordering::Relaxed) {
            emit(&handle, PAIR_FULL, ());
        }
        if app.admin.lock_if_idle(Instant::now()) {
            emit(&handle, ADMIN_LOCKED, ());
        }
    }
}
