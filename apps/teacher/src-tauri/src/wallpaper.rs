//! The picture of the room on the desktops (11.6). The newest one that anybody has set belongs
//! to the whole room: the application of whoever teaches there gives it to the computers that
//! have missed it.

use crate::app::App;
use crate::db::{wallpaper_key, M_MY_NAME};
use crate::engine::{active_rows, Link};
use crate::error::{AppError, Result};
use crate::way::Path as Way;
use linor_core::consts::PROBLEM_ADMIN;
use linor_core::crypto::{sha256_hex, Pk};
use linor_core::proto::ErrCode;
use linor_core::state::atomic_write;
use linor_core::time::now_ms;
use linor_core::wallpaper::{jpeg_size, Wallpaper, WallpaperStyle};
use linor_net::frame::read_bin;
use linor_net::rpc::{RpcClient, RpcError};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use uuid::Uuid;

const SYNC_EVERY: Duration = Duration::from_secs(5);
/// One frame may be 8 MiB, but a slow Wi-Fi takes its pictures in parts.
const FRAME: usize = 256 * 1024;
const ANSWER_WAIT: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Wallpapers {
    pub wake: Notify,
}

/// What the page shows about the selected room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WallpaperInfo {
    /// What holds in the room; without a picture everybody has the own one.
    pub now: Option<Wallpaper>,
    /// `wallpaper_previous` has something to bring back.
    pub previous: bool,
    /// Computers that have it, of those that are connected.
    pub have: usize,
    pub connected: usize,
    /// Computers with an older program.
    pub old: usize,
    /// There the student is an administrator, so the picture is not shown.
    pub admins: usize,
}

fn dir(app: &App, room_id: Uuid) -> PathBuf {
    app.dir.join("wallpaper").join(room_id.to_string())
}

fn file(app: &App, room_id: Uuid, sha256: &str) -> PathBuf {
    dir(app, room_id).join(format!("{sha256}.jpg"))
}

/// The present picture of the room and the one before, as this application knows them.
fn rows(app: &App, room_id: Uuid) -> Result<Vec<Wallpaper>> {
    let text = app.db.meta(&wallpaper_key(room_id))?;
    Ok(text
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default())
}

/// The newest of what is known here and what the computers of the room have.
fn newest(app: &App, room_id: Uuid) -> Result<Option<Wallpaper>> {
    let mut list = rows(app, room_id)?;
    let computers = active_rows(app, room_id)?;
    let state = app.engine.state();
    let links = computers
        .iter()
        .filter_map(|c| state.links.get(&c.agent_pk));
    list.extend(links.filter_map(|l| l.wallpaper.clone()));
    drop(state);
    Ok(list.into_iter().max_by_key(|w| w.set_ms))
}

/// Makes it the present one of this application. Only two pictures are kept.
fn keep(app: &App, room_id: Uuid, new: Wallpaper, bytes: Option<&[u8]>) -> Result<()> {
    std::fs::create_dir_all(dir(app, room_id)).map_err(AppError::file)?;
    if let Some(bytes) = bytes {
        atomic_write(&file(app, room_id, &new.sha256), bytes).map_err(AppError::file)?;
    }
    let mut list = rows(app, room_id)?;
    // Nothing comes back from an entry without a picture.
    list.retain(|w| w.has_picture() && w.sha256 != new.sha256);
    list.insert(0, new);
    list.truncate(2);
    app.db
        .set_meta(&wallpaper_key(room_id), &serde_json::to_string(&list)?)?;
    let kept = list.iter().map(|w| file(app, room_id, &w.sha256));
    let kept: Vec<PathBuf> = kept.collect();
    let files = std::fs::read_dir(dir(app, room_id)).map_err(AppError::file)?;
    for path in files.flatten().map(|e| e.path()) {
        if !kept.contains(&path) {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

pub fn forget_room(app: &App, room_id: Uuid) {
    let _ = std::fs::remove_dir_all(dir(app, room_id));
}

fn selected(app: &App) -> Result<Uuid> {
    let room = app.engine.state().selected;
    room.ok_or_else(|| AppError::new("not_found"))
}

/// Only the owner of the lesson may change the picture.
fn my_room(app: &App) -> Result<Uuid> {
    if !app.engine.lesson_active() {
        return Err(AppError::new("no_lesson"));
    }
    selected(app)
}

fn next(app: &App, room_id: Uuid, sha256: String, size: usize) -> Result<Wallpaper> {
    let before = newest(app, room_id)?.map_or(0, |w| w.set_ms);
    Ok(Wallpaper {
        sha256,
        size: u32::try_from(size).unwrap_or(u32::MAX),
        // The clock of the teacher before may have been a little ahead.
        set_ms: now_ms().max(before + 1),
        style: WallpaperStyle::Fill,
        by: app.db.meta(M_MY_NAME)?.unwrap_or_default(),
    })
}

fn start(app: &App, room_id: Uuid, new: Wallpaper, bytes: Option<&[u8]>) -> Result<()> {
    new.check(now_ms()).map_err(|e| match e {
        "clock" => AppError::new("clock"),
        _ => AppError::new("picture_bad"),
    })?;
    keep(app, room_id, new, bytes)?;
    app.wallpapers.wake.notify_one();
    Ok(())
}

/// `bytes`: a JPEG that the page has made from the chosen picture, so nothing else that was in
/// the file leaves this computer.
pub fn set(app: &App, bytes: &[u8], style: WallpaperStyle) -> Result<()> {
    let room_id = my_room(app)?;
    jpeg_size(bytes).ok_or_else(|| AppError::new("picture_bad"))?;
    let new = next(app, room_id, sha256_hex(bytes), bytes.len())?;
    start(app, room_id, Wallpaper { style, ..new }, Some(bytes))
}

/// The same picture placed in another way.
pub fn restyle(app: &App, style: WallpaperStyle) -> Result<()> {
    let room_id = my_room(app)?;
    let now = newest(app, room_id)?.filter(Wallpaper::has_picture);
    let now = now.ok_or_else(|| AppError::new("not_found"))?;
    let new = next(app, room_id, now.sha256, now.size as usize)?;
    start(app, room_id, Wallpaper { style, ..new }, None)
}

/// Everybody has the own picture again.
pub fn remove(app: &App) -> Result<()> {
    let room_id = my_room(app)?;
    start(app, room_id, next(app, room_id, String::new(), 0)?, None)
}

/// The last picture that is not the present one.
fn before(app: &App, room_id: Uuid) -> Result<Option<Wallpaper>> {
    let now = newest(app, room_id)?.map_or_else(String::new, |w| w.sha256);
    let list = rows(app, room_id)?.into_iter();
    let mut list = list.filter(|w| w.has_picture() && w.sha256 != now);
    Ok(list.find(|w| file(app, room_id, &w.sha256).exists()))
}

pub fn previous(app: &App) -> Result<()> {
    let room_id = my_room(app)?;
    let old = before(app, room_id)?.ok_or_else(|| AppError::new("not_found"))?;
    let new = next(app, room_id, old.sha256, old.size as usize)?;
    let style = old.style;
    start(app, room_id, Wallpaper { style, ..new }, None)
}

pub fn info(app: &App) -> Result<WallpaperInfo> {
    let room_id = selected(app)?;
    let now = newest(app, room_id)?;
    let computers = active_rows(app, room_id)?;
    let previous = before(app, room_id)?.is_some();
    let state = app.engine.state();
    let links = computers
        .iter()
        .filter_map(|c| state.links.get(&c.agent_pk));
    let links: Vec<&Link> = links.filter(|l| l.rpc.is_some()).collect();
    let count = |f: &dyn Fn(&Link) -> bool| links.iter().filter(|l| f(l)).count();
    let is_now = |l: &Link| now.is_some() && l.wallpaper == now;
    Ok(WallpaperInfo {
        previous,
        have: count(&is_now),
        connected: links.len(),
        old: count(&|l| !l.restrict),
        admins: count(&|l| l.problems.iter().any(|p| p == PROBLEM_ADMIN)),
        now: now.filter(Wallpaper::has_picture),
    })
}

/// The bytes of a picture of the selected room, for the page.
pub fn picture(app: &App, sha256: &str) -> Result<Vec<u8>> {
    let room_id = selected(app)?;
    // The name becomes a path.
    if !linor_core::soft::valid_sha256(sha256) {
        return Err(AppError::new("not_found"));
    }
    std::fs::read(file(app, room_id, sha256)).map_err(|_| AppError::new("not_found"))
}

// ---- computers ----

/// An open connection on the local network.
struct There {
    pk: Pk,
    rpc: RpcClient,
    wallpaper: Option<Wallpaper>,
    /// In the own lesson.
    mine: bool,
}

fn linked(app: &App, room_id: Uuid) -> Result<Vec<There>> {
    let computers = active_rows(app, room_id)?;
    let state = app.engine.state();
    let lesson = state.lesson.as_ref().map(|l| l.lesson_id);
    let links = computers.into_iter().filter_map(|c| {
        let link = state.links.get(&c.agent_pk)?;
        let ready = link.restrict && link.path() == Way::Lan;
        let rpc = link.rpc.clone().filter(|_| ready)?;
        Some(There {
            mine: lesson.is_some_and(|id| state.owns(&c.agent_pk, id)),
            wallpaper: link.wallpaper.clone(),
            pk: c.agent_pk,
            rpc,
        })
    });
    Ok(links.collect())
}

async fn download(rpc: &RpcClient, wanted: &Wallpaper) -> Result<Vec<u8>> {
    let (_, _send, mut recv) = rpc
        .open_stream::<Value>("wallpaper.get", &json!({}))
        .await?;
    let bytes = tokio::time::timeout(ANSWER_WAIT, read_bin(&mut recv)).await;
    let bytes = bytes
        .map_err(|_| AppError::new("offline"))?
        .map_err(AppError::internal)?;
    if sha256_hex(&bytes) != wanted.sha256 || jpeg_size(&bytes).is_none() {
        return Err(AppError::new("picture_bad"));
    }
    Ok(bytes)
}

async fn upload(rpc: &RpcClient, wallpaper: &Wallpaper, bytes: &[u8]) -> Result<()> {
    let mut upload = rpc.upload("wallpaper.set", wallpaper).await?;
    for frame in bytes.chunks(FRAME) {
        if !upload.send(frame).await? {
            break;
        }
    }
    match upload.finish::<Value>(ANSWER_WAIT).await {
        // It has a newer one; its status tells which.
        Err(RpcError::Remote {
            code: ErrCode::Conflict,
            ..
        }) => Ok(()),
        result => Ok(result.map(|_| ())?),
    }
}

/// One cycle for the selected room.
pub async fn sync(app: &App) -> Result<()> {
    let Some(room_id) = app.engine.state().selected else {
        return Ok(());
    };
    let Some(newest) = newest(app, room_id)? else {
        return Ok(());
    };
    let links = linked(app, room_id)?;
    let mut bytes = Vec::new();
    if newest.has_picture() {
        match std::fs::read(file(app, room_id, &newest.sha256)) {
            Ok(own) => bytes = own,
            Err(_) => {
                let has = |t: &&There| t.wallpaper.as_ref() == Some(&newest);
                let Some(there) = links.iter().find(has) else {
                    return Ok(());
                };
                bytes = download(&there.rpc, &newest).await?;
                tracing::info!(agent = %there.pk, "the picture of the room is learned");
            }
        }
    }
    if rows(app, room_id)?.first() != Some(&newest) {
        let picture = (!bytes.is_empty()).then_some(&*bytes);
        keep(app, room_id, newest.clone(), picture)?;
    }
    let (newest, bytes) = (&newest, &bytes);
    let late = links.iter().filter(|t| {
        let old = t
            .wallpaper
            .as_ref()
            .is_none_or(|w| w.set_ms < newest.set_ms);
        t.mine && old && !app.wallpaper_refused.holds(&t.pk, newest.set_ms)
    });
    let calls = late.map(|t| async move {
        if let Err(e) = upload(&t.rpc, newest, bytes).await {
            tracing::info!(agent = %t.pk, "picture of the room: {e}");
            app.wallpaper_refused.add(&t.pk, newest.set_ms, &e);
        }
    });
    futures_util::future::join_all(calls).await;
    Ok(())
}

pub async fn sync_loop(app: Arc<App>) {
    loop {
        tokio::select! {
            () = tokio::time::sleep(SYNC_EVERY) => {}
            () = app.wallpapers.wake.notified() => {}
        }
        if let Err(e) = sync(&app).await {
            tracing::warn!("picture of the room: {e}");
        }
    }
}
