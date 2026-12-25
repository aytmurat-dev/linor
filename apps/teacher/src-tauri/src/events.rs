//! Events for the pages.

use crate::app::App;
use crate::db;
use crate::engine::{snapshot, RoomSnapshot};
use crate::screens::lock;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::{AppHandle, Emitter, Manager};

/// `RoomSnapshot | null`, at most four times a second.
const ROOM_STATE: &str = "room_state";
/// The administration section locked itself.
const ADMIN_LOCKED: &str = "admin_locked";
/// `bool`: the list of revoked permits has to be signed again.
const REVOCATIONS_STALE: &str = "revocations_stale";
/// The file of the database is damaged; told once.
const DB_DAMAGED: &str = "db_damaged";
/// Name of the administrator who took the room.
const TAKEN_OVER: &str = "taken_over";
/// The code for new computers has no answers left.
const PAIR_FULL: &str = "pair_full";
/// The person closes the window while a lesson is running.
const CLOSE_ASKED: &str = "close_asked";
const MAIN: &str = "main";
const EVERY: Duration = Duration::from_millis(250);

fn emit(handle: &AppHandle, name: &str, payload: impl serde::Serialize + Clone) {
    if let Err(e) = handle.emit(name, payload) {
        tracing::error!("{name}: {e}");
    }
}

pub fn ask_close(handle: &AppHandle) {
    emit(handle, CLOSE_ASKED, ());
}

/// The main window can show new PINs and the journal, so the pictures of a demonstration do not
/// contain it. The windows of the screens stay: a teacher may show the work of a student.
pub fn hide_from_demo(handle: &AppHandle, on: bool) {
    let Some(window) = handle.get_webview_window(MAIN) else {
        return;
    };
    if let Err(e) = window.set_content_protected(on) {
        tracing::warn!("the window stays in the pictures: {e}");
    }
}

/// A red point on the taskbar: the class sees or hears the teacher, also while the window is
/// minimized.
fn show_on_air(handle: &AppHandle, on: bool) {
    #[cfg(windows)]
    if let Some(window) = handle.get_webview_window(MAIN) {
        if let Err(e) = window.set_overlay_icon(on.then(red_point)) {
            tracing::warn!("mark on the taskbar: {e}");
        }
    }
    #[cfg(not(windows))]
    let _ = (handle, on);
}

#[cfg_attr(not(windows), allow(dead_code))]
fn red_point() -> Image<'static> {
    const SIDE: i32 = 16;
    let pixels = (0..SIDE * SIDE).flat_map(|i| {
        let (x, y) = (2 * (i % SIDE) + 1 - SIDE, 2 * (i / SIDE) + 1 - SIDE);
        match x * x + y * y <= SIDE * SIDE {
            true => [0xD9, 0x2D, 0x20, 0xFF],
            false => [0; 4],
        }
    });
    Image::new_owned(pixels.collect(), SIDE as u32, SIDE as u32)
}

pub async fn run(handle: AppHandle, app: Arc<App>) {
    let mut last: Option<RoomSnapshot> = None;
    let (mut stale, mut damaged) = (false, false);
    let (mut demo, mut on_air) = (false, false);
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
        let shown = last.as_ref().is_some_and(|s| s.demo.is_some());
        if std::mem::replace(&mut demo, shown) != shown {
            hide_from_demo(&handle, shown);
        }
        let live = shown || last.as_ref().is_some_and(|s| s.audio);
        if std::mem::replace(&mut on_air, live) != live {
            show_on_air(&handle, live);
        }
        let taken = lock(&app.engine.taken_over).take();
        if let Some(owner) = taken {
            emit(&handle, TAKEN_OVER, owner);
        }
        if app.revocations.is_stale() != stale {
            stale = !stale;
            emit(&handle, REVOCATIONS_STALE, stale);
        }
        if !damaged && db::is_damaged() {
            damaged = true;
            emit(&handle, DB_DAMAGED, ());
        }
        if app.pairing.full.swap(false, Ordering::Relaxed) {
            emit(&handle, PAIR_FULL, ());
        }
        if app.admin.lock_if_idle(Instant::now()) {
            emit(&handle, ADMIN_LOCKED, ());
        }
    }
}
