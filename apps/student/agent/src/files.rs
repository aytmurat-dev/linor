//! Files to and from the folder of the student (7.4). The student UI touches the disk in the
//! name of the user (A.5.7); the agent only passes the bytes on and checks them.

use crate::app::{lock, App};
use crate::commands::{check_caller, data, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::update::FRAME_WAIT;
use linor_core::consts::{
    COLLECT_MAX_BYTES, COLLECT_MAX_FILES, COLLECT_MAX_LEFT, DISK_MIN_FREE, FILE_MAX_BYTES,
    FILE_WINDOW,
};
use linor_core::files::{valid_name, valid_rel_path};
use linor_core::proto::{
    CollectEvent, ErrCode, FilesCollectArgs, FilesPushArgs, LeftFile, UiMsg, NO_PROGRAM, NO_UI,
};
use linor_net::frame::{read_bin, write_bin, write_json, FrameError};
use linor_net::iroh::endpoint::{RecvStream, SendStream};
use linor_net::rpc::reply_ok;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use uuid::Uuid;

/// Pieces that wait for the slower side.
const QUEUE: usize = FILE_WINDOW + 1;
const ORDER_WAIT: Duration = Duration::from_secs(5);

pub enum ToUi {
    Msg(UiMsg),
    /// `file.chunk` and its binary frame.
    Chunk(Uuid, Vec<u8>),
}

pub enum FromUi {
    File { rel_path: String, size: u64 },
    Bytes(Vec<u8>),
    Left(LeftFile),
    Re { ok: bool, msg: String, skipped: u32 },
}

/// The connected student UI.
pub struct Pipe {
    out: mpsc::Sender<ToUi>,
    asks: Mutex<HashMap<Uuid, mpsc::Sender<FromUi>>>,
}

impl Pipe {
    /// What the student UI sent for `rid`. Nobody may wait for it any more. Never waits: the
    /// other messages of the UI come after this one.
    pub fn answer(&self, rid: Uuid, item: FromUi) {
        let mut asks = lock(&self.asks);
        if asks
            .get(&rid)
            .is_some_and(|ask| ask.try_send(item).is_err())
        {
            // It did not wait for `file.next`.
            asks.remove(&rid);
        }
    }

    /// A transfer that the student UI has begun; `None`: its number is taken.
    pub(crate) fn begun(self: &Arc<Self>, rid: Uuid) -> Option<Ask> {
        let (tx, rx) = mpsc::channel(QUEUE);
        match lock(&self.asks).entry(rid) {
            Entry::Occupied(_) => return None,
            Entry::Vacant(place) => place.insert(tx),
        };
        Some(Ask {
            pipe: self.clone(),
            rid,
            rx,
        })
    }
}

#[derive(Default)]
pub struct Files(Mutex<Option<Arc<Pipe>>>);

impl Files {
    /// The newest student UI wins.
    pub fn attach(&self) -> (Arc<Pipe>, mpsc::Receiver<ToUi>) {
        let (out, rx) = mpsc::channel(QUEUE);
        let pipe = Arc::new(Pipe {
            out,
            asks: Mutex::default(),
        });
        *lock(&self.0) = Some(pipe.clone());
        (pipe, rx)
    }

    /// Something that the student UI starts at once. A browser may need longer than the teacher
    /// wants to wait, so no answer means that it is on its way.
    pub(crate) async fn order(&self, msg: impl FnOnce(Uuid) -> UiMsg) -> Result<(), CmdError> {
        let mut ask = self.ask()?;
        ask.send(ToUi::Msg(msg(ask.rid))).await?;
        let done = tokio::time::timeout(ORDER_WAIT, ask.done()).await;
        done.unwrap_or(Ok(()))
    }

    fn ask(&self) -> Result<Ask, CmdError> {
        let pipe = lock(&self.0).clone().filter(|p| !p.out.is_closed());
        let missing = || CmdError::new(ErrCode::NotFound, NO_UI);
        let pipe = pipe.ok_or_else(missing)?;
        let (tx, rx) = mpsc::channel(QUEUE);
        let rid = Uuid::new_v4();
        lock(&pipe.asks).insert(rid, tx);
        Ok(Ask { pipe, rid, rx })
    }
}

/// One transfer with the student UI.
pub(crate) struct Ask {
    pipe: Arc<Pipe>,
    pub(crate) rid: Uuid,
    rx: mpsc::Receiver<FromUi>,
}

impl Drop for Ask {
    fn drop(&mut self) {
        lock(&self.pipe.asks).remove(&self.rid);
    }
}

fn gone() -> CmdError {
    CmdError::internal("the student UI does not answer")
}

impl Ask {
    pub(crate) async fn send(&self, item: ToUi) -> Result<(), CmdError> {
        match tokio::time::timeout(FRAME_WAIT, self.pipe.out.send(item)).await {
            Ok(Ok(())) => Ok(()),
            _ => Err(gone()),
        }
    }

    pub(crate) async fn next(&mut self) -> Result<FromUi, CmdError> {
        let next = async {
            tokio::select! {
                biased;
                item = self.rx.recv() => item,
                () = self.pipe.out.closed() => None,
            }
        };
        let item = tokio::time::timeout(FRAME_WAIT, next).await;
        item.ok().flatten().ok_or_else(gone)
    }

    /// Waits for `re`.
    async fn done(&mut self) -> Result<(), CmdError> {
        match self.next().await? {
            FromUi::Re { ok: true, .. } => Ok(()),
            FromUi::Re { msg, .. } => Err(refused(&msg)),
            _ => Err(CmdError::internal("unexpected message")),
        }
    }
}

fn refused(msg: &str) -> CmdError {
    if msg == "unsafe_path" {
        return CmdError::new(ErrCode::Forbidden, msg);
    }
    if msg == NO_PROGRAM {
        return CmdError::new(ErrCode::NotFound, msg);
    }
    CmdError::internal(msg)
}

fn check_name(name: &str) -> Result<(), CmdError> {
    if valid_name(name) {
        return Ok(());
    }
    Err(CmdError::new(ErrCode::BadRequest, "name"))
}

fn log(app: &App, dir: &str, name: &str, size: u64) {
    let detail = json!({"dir": dir, "name": name, "size": size});
    app.db.log_event("file", None, Some(&detail));
}

/// `files.push`.
pub async fn push(app: &Arc<App>, ctx: &ConnCtx, args: Value, recv: &mut RecvStream) -> Reply {
    check_caller(app, ctx, "files.push")?;
    let args: FilesPushArgs = parse(args)?;
    check_name(&args.name)?;
    check_name(&args.folder)?;
    let too_large = |msg: &str| CmdError::new(ErrCode::TooLarge, msg);
    if args.size > FILE_MAX_BYTES {
        return Err(too_large("file"));
    }
    let mut ask = app.files.ask()?;
    let (platform, dir) = (app.platform.clone(), app.cfg.data_dir.clone());
    let free = crate::commands::blocking(move || platform.free_space(&dir)).await?;
    if free < DISK_MIN_FREE {
        return Err(too_large("disk space"));
    }
    let rid = ask.rid;
    ask.send(ToUi::Msg(UiMsg::FileSave {
        rid,
        folder: args.folder,
        name: args.name.clone(),
        size: args.size,
        sha256: args.sha256.clone(),
    }))
    .await?;
    ask.done().await?;
    let received = pass(&ask, recv, args.size, &args.sha256).await;
    let commit = received.is_ok();
    ask.send(ToUi::Msg(UiMsg::FileEnd { rid, commit })).await?;
    let saved = ask.done().await;
    received?;
    saved?;
    log(app, "push", &args.name, args.size);
    data(&json!({}))
}

/// Passes the bytes on and checks them.
async fn pass(ask: &Ask, recv: &mut RecvStream, size: u64, sha256: &str) -> Result<(), CmdError> {
    let bad = |msg: &str| CmdError::new(ErrCode::BadRequest, msg);
    let mut hash = Sha256::new();
    let mut left = size;
    loop {
        let frame = tokio::time::timeout(FRAME_WAIT, read_bin(recv)).await;
        let bytes = match frame.map_err(|_| bad("timeout"))? {
            Ok(bytes) => bytes,
            // The sender has closed its side.
            Err(FrameError::Eof) => break,
            Err(e) => return Err(bad(&e.to_string())),
        };
        left = left
            .checked_sub(bytes.len() as u64)
            .ok_or_else(|| bad("size"))?;
        hash.update(&bytes);
        ask.send(ToUi::Chunk(ask.rid, bytes)).await?;
    }
    if left > 0 {
        return Err(bad("size"));
    }
    if hex::encode(hash.finalize()) != sha256 {
        return Err(bad("sha256"));
    }
    Ok(())
}

/// `files.collect`. An error is returned only while the request has no answer. Later the
/// stream just ends without `done`.
pub async fn collect(
    app: &Arc<App>,
    ctx: &ConnCtx,
    id: Uuid,
    args: Value,
    send: &mut SendStream,
) -> Result<(), CmdError> {
    check_caller(app, ctx, "files.collect")?;
    let folder = parse::<FilesCollectArgs>(args)?.folder;
    check_name(&folder)?;
    let mut ask = app.files.ask()?;
    let rid = ask.rid;
    let more = app.inner().login.earlier();
    ask.send(ToUi::Msg(UiMsg::FileCollect { rid, folder, more }))
        .await?;
    let mut answered = false;
    match pass_files(app, &mut ask, id, send, &mut answered).await {
        Err(e) if answered => {
            tracing::warn!("files.collect: {}", e.msg);
            Ok(())
        }
        result => result,
    }
}

async fn pass_files(
    app: &App,
    ask: &mut Ask,
    id: Uuid,
    send: &mut SendStream,
    answered: &mut bool,
) -> Result<(), CmdError> {
    let (mut count, mut total) = (0, 0u64);
    let mut left_here = Vec::new();
    loop {
        // The student can change everything that comes from the UI.
        let event = match ask.next().await? {
            FromUi::File { rel_path, size } => {
                count += 1;
                total = total.saturating_add(size);
                if !valid_rel_path(&rel_path) || count > COLLECT_MAX_FILES {
                    return Err(CmdError::internal("a file that must not be sent"));
                }
                if total > COLLECT_MAX_BYTES {
                    return Err(CmdError::internal("too many bytes"));
                }
                CollectEvent::File { rel_path, size }
            }
            FromUi::Re {
                ok: true, skipped, ..
            } => CollectEvent::Done {
                skipped,
                left: std::mem::take(&mut left_here),
            },
            FromUi::Left(file) => {
                if left_here.len() < COLLECT_MAX_LEFT {
                    left_here.push(file);
                }
                continue;
            }
            FromUi::Re { msg, .. } => return Err(refused(&msg)),
            FromUi::Bytes(_) => return Err(CmdError::internal("unexpected bytes")),
        };
        if !*answered {
            in_time(reply_ok(send, id, &json!({}))).await?;
            *answered = true;
        }
        in_time(write_json(send, &event)).await?;
        let CollectEvent::File { rel_path, size } = event else {
            return Ok(());
        };
        ask.send(ToUi::Msg(UiMsg::FileNext { rid: ask.rid }))
            .await?;
        let mut left = size;
        while left > 0 {
            let FromUi::Bytes(bytes) = ask.next().await? else {
                return Err(CmdError::internal("the file is shorter"));
            };
            let rest = left.checked_sub(bytes.len() as u64);
            let rest = rest.filter(|_| !bytes.is_empty());
            left = rest.ok_or_else(|| CmdError::internal("the file is longer"))?;
            in_time(write_bin(send, &bytes)).await?;
            ask.send(ToUi::Msg(UiMsg::FileNext { rid: ask.rid }))
                .await?;
        }
        log(app, "collect", &rel_path, size);
    }
}

/// A teacher that stopped reading must not keep the student UI waiting.
async fn in_time(write: impl Future<Output = Result<(), FrameError>>) -> Result<(), CmdError> {
    match tokio::time::timeout(FRAME_WAIT, write).await {
        Ok(result) => result.map_err(CmdError::internal),
        Err(_) => Err(CmdError::internal("the teacher does not read")),
    }
}
