//! Files of the students (7.4). The student UI does all work with files; the agent only passes
//! the bytes on and believes nothing that the UI says.

use crate::app::{lock, App};
use crate::commands::{blocking, check, check_caller, empty, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use linor_core::proto::{ErrCode, UiMsg};
use linor_core::tools::{
    rel_parts, CollectDone, CollectEvent, CollectFile, FilesCollectArgs, FilesPushArgs,
    COLLECT_MAX_BYTES, COLLECT_MAX_FILES, FILE_CHUNK, PUSH_FREE_BYTES, PUSH_MAX_BYTES,
};
use linor_net::frame::{read_bin, write_bin, write_json, FrameError};
use linor_net::iroh::endpoint::{RecvStream, SendStream};
use linor_net::rpc::reply_ok;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncRead;
use tokio::sync::mpsc;
use uuid::Uuid;

/// The UI answers, or takes the next bytes, within this time.
const PATIENCE: Duration = Duration::from_secs(30);
/// Messages that wait for a slow side; it bounds the memory.
const QUEUE: usize = 2;

/// To the UI.
pub enum FileOut {
    Msg(UiMsg),
    Chunk(Uuid, Vec<u8>),
}

/// From the UI.
pub enum FileIn {
    /// `None`: done; otherwise the reason.
    Re(Option<String>, CollectDone),
    File(CollectFile),
    Bytes(Vec<u8>),
}

#[derive(Default)]
struct State {
    /// Number of the newest connection.
    connection: u64,
    out: Option<mpsc::Sender<FileOut>>,
    waiting: HashMap<Uuid, mpsc::Sender<FileIn>>,
}

#[derive(Default)]
pub struct Files {
    state: Mutex<State>,
    /// Held while works are collected.
    gate: tokio::sync::Mutex<()>,
}

/// One connected UI. Its end ends the work in progress.
pub struct Attached<'a> {
    files: &'a Files,
    connection: u64,
}

impl Drop for Attached<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.files.state);
        if state.connection == self.connection {
            state.out = None;
            state.waiting.clear();
        }
    }
}

/// One piece of work given to the UI.
struct Call<'a> {
    files: &'a Files,
    rid: Uuid,
    out: mpsc::Sender<FileOut>,
    answers: mpsc::Receiver<FileIn>,
}

impl Drop for Call<'_> {
    fn drop(&mut self) {
        lock(&self.files.state).waiting.remove(&self.rid);
    }
}

fn gone() -> CmdError {
    CmdError::internal("the student UI does not answer")
}

impl Files {
    pub fn attach(&self) -> (Attached<'_>, mpsc::Receiver<FileOut>) {
        let (out, queue) = mpsc::channel(QUEUE);
        let mut state = lock(&self.state);
        state.connection += 1;
        state.out = Some(out);
        state.waiting.clear();
        let attached = Attached {
            files: self,
            connection: state.connection,
        };
        (attached, queue)
    }

    fn call(&self) -> Result<Call<'_>, CmdError> {
        let mut state = lock(&self.state);
        let out = state.out.clone();
        let out =
            out.ok_or_else(|| CmdError::new(ErrCode::NotFound, "student UI is not running"))?;
        let (tx, answers) = mpsc::channel(QUEUE);
        let rid = Uuid::new_v4();
        state.waiting.insert(rid, tx);
        Ok(Call {
            files: self,
            rid,
            out,
            answers,
        })
    }

    async fn deliver(&self, rid: Uuid, answer: FileIn) {
        let to = lock(&self.state).waiting.get(&rid).cloned();
        let Some(to) = to else { return };
        if !matches!(
            tokio::time::timeout(PATIENCE, to.send(answer)).await,
            Ok(Ok(()))
        ) {
            lock(&self.state).waiting.remove(&rid);
        }
    }

    pub async fn answered(&self, rid: Uuid, reason: Option<String>, done: CollectDone) {
        self.deliver(rid, FileIn::Re(reason, done)).await;
    }

    /// The bytes of a file follow its header. They are read also when nobody waits for them.
    pub async fn receive(
        &self,
        reader: &mut (impl AsyncRead + Unpin),
        rid: Uuid,
        file: CollectFile,
    ) -> Result<(), FrameError> {
        let mut left = file.size;
        self.deliver(rid, FileIn::File(file)).await;
        while left > 0 {
            let bytes = read_bin(reader).await?;
            // Frames that do not fit the size: the rest of the pipe cannot be understood.
            match left.checked_sub(bytes.len() as u64) {
                Some(rest) if !bytes.is_empty() && bytes.len() <= FILE_CHUNK => left = rest,
                _ => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "the bytes of the file do not match its size",
                    )
                    .into())
                }
            }
            self.deliver(rid, FileIn::Bytes(bytes)).await;
        }
        Ok(())
    }
}

impl Call<'_> {
    async fn send(&self, out: FileOut) -> Result<(), CmdError> {
        match tokio::time::timeout(PATIENCE, self.out.send(out)).await {
            Ok(Ok(())) => Ok(()),
            _ => Err(gone()),
        }
    }

    async fn answer(&mut self) -> Result<FileIn, CmdError> {
        match tokio::time::timeout(PATIENCE, self.answers.recv()).await {
            Ok(Some(answer)) => Ok(answer),
            _ => Err(gone()),
        }
    }

    async fn done(&mut self) -> Result<(), CmdError> {
        match self.answer().await? {
            FileIn::Re(None, _) => Ok(()),
            FileIn::Re(Some(reason), _) => Err(refused(&reason)),
            _ => Err(gone()),
        }
    }
}

fn refused(reason: &str) -> CmdError {
    match reason {
        "unsafe_path" => CmdError::new(ErrCode::Forbidden, reason),
        reason => CmdError::internal(format_args!("student UI: {reason}")),
    }
}

fn log(app: &App, dir: &str, name: &str, size: u64) {
    let detail = json!({"dir": dir, "name": name, "size": size});
    app.db.log_event("file", None, Some(&detail));
}

pub async fn push(app: &Arc<App>, ctx: &ConnCtx, args: Value, recv: &mut RecvStream) -> Reply {
    check_caller(app, ctx, "files.push")?;
    let args: FilesPushArgs = parse(args)?;
    check(args.check())?;
    let too_large = |what: &str| CmdError::new(ErrCode::TooLarge, what);
    if args.size > PUSH_MAX_BYTES {
        return Err(too_large("size"));
    }
    let (platform, dir) = (app.platform.clone(), app.cfg.data_dir.clone());
    if blocking(move || platform.free_space(&dir)).await? < PUSH_FREE_BYTES {
        return Err(too_large("disk"));
    }
    let mut call = app.files.call()?;
    let rid = call.rid;
    call.send(FileOut::Msg(UiMsg::FileSave {
        rid,
        folder: args.folder.clone(),
        name: args.name.clone(),
        size: args.size,
        sha256: args.sha256.clone(),
    }))
    .await?;
    call.done().await?;

    let received = pass_on(&call, &args, recv).await;
    let commit = received.is_ok();
    call.send(FileOut::Msg(UiMsg::FileEnd { rid, commit }))
        .await?;
    received?;
    call.done().await?;
    log(app, "push", &args.name, args.size);
    empty()
}

/// Gives the bytes to the UI and compares them with the announcement.
async fn pass_on(
    call: &Call<'_>,
    args: &FilesPushArgs,
    recv: &mut RecvStream,
) -> Result<(), CmdError> {
    let bad = |what: &str| CmdError::new(ErrCode::BadRequest, what);
    let mut left = args.size;
    let mut hash = Sha256::new();
    while left > 0 {
        let bytes = read_bin(recv).await.map_err(|_| bad("size"))?;
        left = left
            .checked_sub(bytes.len() as u64)
            .filter(|_| !bytes.is_empty())
            .ok_or_else(|| bad("size"))?;
        hash.update(&bytes);
        call.send(FileOut::Chunk(call.rid, bytes)).await?;
    }
    if hex::encode(hash.finalize()) != args.sha256 {
        return Err(bad("sha256"));
    }
    Ok(())
}

/// `Ok`: everything has been sent. An error after the first answer is sent as another answer.
pub async fn collect(
    app: &Arc<App>,
    ctx: &ConnCtx,
    id: Uuid,
    args: Value,
    send: &mut SendStream,
) -> Result<(), CmdError> {
    check_caller(app, ctx, "files.collect")?;
    let args: FilesCollectArgs = parse(args)?;
    check(args.check())?;
    let gate = app.files.gate.try_lock();
    let _gate = gate.map_err(|_| CmdError::new(ErrCode::Busy, "works are being collected"))?;
    let mut call = app.files.call()?;
    let (rid, folder) = (call.rid, args.folder);
    call.send(FileOut::Msg(UiMsg::FileCollect { rid, folder }))
        .await?;

    let mut answer = call.answer().await?;
    if let FileIn::Re(Some(reason), _) = &answer {
        return Err(refused(reason));
    }
    let lost = |e: &dyn std::fmt::Display| {
        tracing::debug!("collecting: {e}");
        CmdError::new(ErrCode::Internal, "stream")
    };
    reply_ok(send, id, &json!({})).await.map_err(|e| lost(&e))?;
    let (mut count, mut total) = (0, 0u64);
    loop {
        match answer {
            FileIn::File(file) => {
                count += 1;
                total = total.saturating_add(file.size);
                if count > COLLECT_MAX_FILES
                    || total > COLLECT_MAX_BYTES
                    || rel_parts(&file.rel_path).is_none()
                {
                    return Err(CmdError::internal(
                        "the student UI broke a rule of the files",
                    ));
                }
                log(app, "collect", &file.rel_path, file.size);
                let event = CollectEvent::File(file);
                write_json(send, &event).await.map_err(|e| lost(&e))?;
            }
            FileIn::Bytes(bytes) => write_bin(send, &bytes).await.map_err(|e| lost(&e))?,
            FileIn::Re(None, done) => {
                let done = CollectDone {
                    count: u32::try_from(count).unwrap_or(u32::MAX),
                    ..done
                };
                let event = CollectEvent::Done(done);
                return write_json(send, &event).await.map_err(|e| lost(&e));
            }
            FileIn::Re(Some(reason), _) => return Err(refused(&reason)),
        }
        answer = call.answer().await?;
    }
}
