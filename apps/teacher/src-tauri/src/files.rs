//! Files for the students and the works that come back (7.4).

use crate::app::App;
use crate::db::ACTIVE;
use crate::error::{AppError, Result};
use crate::lesson::{each_value, Targets};
use crate::update::{copy_hashed, FRAME};
use linor_core::consts::{
    COLLECT_MAX_BYTES, COLLECT_MAX_FILES, COLLECT_MAX_LEFT, DISK_MIN_FREE, FILE_MAX_BYTES,
};
use linor_core::crypto::Pk;
use linor_core::files::{is_program, numbered, safe_name, valid_name, valid_rel_path};
use linor_core::proto::{CollectEvent, ErrCode, FilesCollectArgs, FilesPushArgs, LeftFile};
use linor_core::time::now_ms;
use linor_net::frame::{read_bin, read_json, FrameError};
use linor_net::iroh::endpoint::RecvStream;
use linor_net::rpc::{RpcClient, RpcError};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::File;
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{watch, Semaphore};
use uuid::Uuid;

const PARALLEL: usize = 4;
/// Characters of a name that a computer tells.
const LEFT_NAME_MAX: usize = 120;
/// The longest silence of a computer.
const WAIT: Duration = Duration::from_secs(60);

/// State of one computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PcFiles {
    pub agent_pk: Pk,
    pub done: bool,
    /// The files counted before it are there all the same.
    pub error: Option<String>,
    #[serde(flatten)]
    pub count: Count,
    /// Files that stayed on the computer and why; not all of them.
    pub left: Vec<LeftFile>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Count {
    pub files: u32,
    /// Files that stayed on the computer.
    pub skipped: u32,
    /// Collected files that Windows will open without a warning.
    pub unmarked: u32,
    /// Collected bytes.
    pub bytes: u64,
}

impl Count {
    fn add(&mut self, step: &Step) {
        match step {
            Step::Bytes(n) => self.bytes += *n as u64,
            Step::Kept { marked } => {
                self.files += 1;
                self.unmarked += u32::from(!marked);
            }
            Step::Skipped(n, _) => self.skipped += n,
        }
    }
}

/// The present transfer or the last one of the lesson. The page may be closed meanwhile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Transfer {
    #[serde(skip)]
    lesson_id: Option<Uuid>,
    pub collect: bool,
    pub running: bool,
    /// Bytes for one computer; 0: not known.
    pub size: u64,
    /// Bytes that all computers together have got or given.
    pub bytes: u64,
    /// The folder of the students, and when it was collected.
    pub folder: String,
    pub at_ms: i64,
    /// The folder of the collected works.
    pub dir: Option<PathBuf>,
    /// Students who are on more than one computer: one of them may be somebody else.
    pub doubled: Vec<String>,
    pub pcs: Vec<PcFiles>,
}

/// One transfer at a time.
#[derive(Default)]
pub struct Transfers {
    now: Mutex<Transfer>,
    stop: watch::Sender<bool>,
}

/// Ends the transfer also after an error.
struct Running<'a>(&'a Transfers);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.lock().running = false;
    }
}

impl Transfers {
    fn lock(&self) -> MutexGuard<'_, Transfer> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn begin(&self, lesson_id: Option<Uuid>, collect: bool) -> Result<Running<'_>> {
        let mut now = self.lock();
        if now.running {
            return Err(AppError::new("files_running"));
        }
        *now = Transfer {
            lesson_id,
            collect,
            running: true,
            ..Transfer::default()
        };
        self.stop.send_replace(false);
        Ok(Running(self))
    }

    fn pc(&self, pk: &Pk, change: impl FnOnce(&mut PcFiles)) {
        let mut now = self.lock();
        let at = now.pcs.iter().position(|p| p.agent_pk == *pk);
        let at = at.unwrap_or_else(|| {
            now.pcs.push(PcFiles {
                agent_pk: pk.clone(),
                done: false,
                error: None,
                count: Count::default(),
                left: Vec::new(),
            });
            now.pcs.len() - 1
        });
        change(&mut now.pcs[at]);
    }

    fn passed(&self, bytes: usize) {
        self.lock().bytes += bytes as u64;
    }

    /// The computers keep what they have got already.
    pub fn cancel(&self) {
        self.stop.send_replace(true);
    }
}

fn lesson_id(app: &App) -> Option<Uuid> {
    app.engine.state().lesson.as_ref().map(|l| l.lesson_id)
}

/// Empty when the last transfer belongs to an earlier lesson.
pub fn status(app: &App) -> Transfer {
    let now = app.transfers.lock().clone();
    if now.running || now.lesson_id == lesson_id(app) {
        now
    } else {
        Transfer::default()
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> Result<T> {
    let done = tokio::task::spawn_blocking(work).await;
    done.map_err(AppError::internal)?.map_err(AppError::file)
}

/// Works with at most four computers at a time.
async fn transfer<F: Future<Output = Result<()>>>(
    app: &App,
    targets: &Targets,
    one: impl Fn(Pk, RpcClient) -> F,
) -> Result<()> {
    let places = Semaphore::new(PARALLEL);
    let (places, one) = (&places, &one);
    let results = each_value(app, targets, |pk, rpc| async move {
        app.transfers.pc(&pk, |_| {});
        let mut stop = app.transfers.stop.subscribe();
        let work = async {
            // Never closed.
            let _place = places.acquire().await;
            one(pk.clone(), rpc).await
        };
        let result = tokio::select! {
            _ = stop.wait_for(|stop| *stop) => Err(AppError::new("files_stopped")),
            result = work => result,
        };
        app.transfers.pc(&pk, |p| p.done = true);
        result
    })
    .await?;
    for (pk, result) in results {
        app.transfers.pc(&pk, |p| {
            p.done = true;
            p.error = result.err().map(|e| e.code);
        });
    }
    Ok(())
}

/// Meaning of the answers to both commands.
fn answer_error(e: RpcError) -> AppError {
    let RpcError::Remote { code, msg, .. } = &e else {
        return e.into();
    };
    match (code, msg.as_str()) {
        (ErrCode::NotFound, _) => AppError::new("no_student_ui"),
        (ErrCode::Forbidden, "unsafe_path") => AppError::new("unsafe_folder"),
        (ErrCode::TooLarge, "disk space") => AppError::new("update_no_space"),
        _ => e.into(),
    }
}

fn check_folder(folder: &str) -> Result<()> {
    if valid_name(folder) {
        Ok(())
    } else {
        Err(AppError::new("file_name"))
    }
}

// ---- to the students ----

struct Prepared {
    path: PathBuf,
    args: FilesPushArgs,
}

fn prepare(path: &Path, folder: &str) -> Result<Prepared> {
    let name = path.file_name().and_then(|n| n.to_str());
    let name = name.filter(|n| valid_name(n));
    let name = name.ok_or_else(|| AppError::new("file_name"))?.to_owned();
    if std::fs::metadata(path).map_err(AppError::file)?.len() > FILE_MAX_BYTES {
        return Err(AppError::new("too_large"));
    }
    let hashed = copy_hashed(path, &mut std::io::sink());
    let (size, sha256) = hashed.map_err(AppError::file)?;
    Ok(Prepared {
        path: path.to_owned(),
        args: FilesPushArgs {
            name,
            size,
            sha256,
            folder: folder.to_owned(),
        },
    })
}

pub async fn push(
    app: &App,
    targets: &Targets,
    paths: Vec<PathBuf>,
    folder: String,
) -> Result<Transfer> {
    check_folder(&folder)?;
    let running = app.transfers.begin(lesson_id(app), false)?;
    let files = tokio::task::spawn_blocking(move || {
        let files = paths.iter().map(|path| prepare(path, &folder));
        files.collect::<Result<Vec<_>>>()
    });
    let files = files.await.map_err(AppError::internal)??;
    app.transfers.lock().size = files.iter().map(|f| f.args.size).sum();
    let files = &files;
    transfer(app, targets, |pk, rpc| async move {
        for file in files {
            send(app, &rpc, file).await?;
            app.transfers.pc(&pk, |p| p.count.files += 1);
        }
        Ok(())
    })
    .await?;
    drop(running);
    Ok(status(app))
}

async fn send(app: &App, rpc: &RpcClient, prepared: &Prepared) -> Result<()> {
    let path = prepared.path.clone();
    let mut file = blocking(move || File::open(path)).await?;
    let upload = rpc.upload("files.push", &prepared.args).await;
    let mut upload = upload.map_err(answer_error)?;
    loop {
        let read = move || {
            let mut frame = Vec::with_capacity(FRAME);
            let part = (&file).take(FRAME as u64).read_to_end(&mut frame);
            part.map(|_| (file, frame))
        };
        let (rest, frame) = blocking(read).await?;
        file = rest;
        if frame.is_empty() || !upload.send(&frame).await.map_err(answer_error)? {
            break;
        }
        app.transfers.passed(frame.len());
    }
    let answer = upload.finish::<Value>(WAIT).await;
    answer.map(|_| ()).map_err(answer_error)
}

// ---- to the teacher ----

/// The folder of every computer: the student and the computer, because a name alone does not
/// prove whose work it is. Also the students who are on more than one computer.
fn folders(app: &App, room_id: Uuid) -> Result<(BTreeMap<Pk, String>, Vec<String>)> {
    let mut rows = app.db.agents()?;
    rows.retain(|r| r.room_id == room_id && r.state == ACTIVE);
    let state = app.engine.state();
    let (mut seen, mut doubled) = (BTreeSet::new(), BTreeSet::new());
    let folders = rows.into_iter().map(|row| {
        let student = state.links.get(&row.agent_pk);
        let Some(student) = student.and_then(|l| l.student.as_ref()) else {
            return (row.agent_pk, safe_name(&row.pc_name));
        };
        if !seen.insert(student.id) {
            doubled.insert(student.name.clone());
        }
        (row.agent_pk, folder_name(&student.name, &row.pc_name))
    });
    let folders = folders.collect();
    Ok((folders, doubled.into_iter().collect()))
}

/// A long name is cut, not the computer.
fn folder_name(student: &str, pc: &str) -> String {
    let end = format!(" ({pc})");
    let left = 120usize.saturating_sub(end.chars().count());
    let name: String = student.chars().take(left).collect();
    safe_name(&format!("{name}{end}"))
}

/// The database of the application needs room on the same disk.
fn check_space(dir: &Path, size: u64) -> Result<()> {
    #[cfg(windows)]
    {
        let free = linor_win::fs::free_space(dir).map_err(AppError::internal)?;
        if free.saturating_sub(size) < DISK_MIN_FREE {
            return Err(AppError::new("no_space_here"));
        }
    }
    let _ = (dir, size);
    Ok(())
}

/// `root`: "Linor" in the documents of the teacher; `date` and `time`: today and the begin of the
/// lesson, as the teacher sees them. The works of a lesson without a class lie under its time.
pub async fn collect(
    app: &App,
    targets: &Targets,
    folder: String,
    root: &Path,
    date: &str,
    time: &str,
) -> Result<Transfer> {
    check_folder(&folder)?;
    check_folder(date)?;
    check_folder(time)?;
    let running = app.transfers.begin(lesson_id(app), true)?;
    let (room_id, class) = {
        let state = app.engine.state();
        let class = state.lesson.as_ref().and_then(|l| l.desired.class.clone());
        (state.selected, class.unwrap_or_else(|| time.to_owned()))
    };
    let room = app.db.rooms()?;
    let room = room.into_iter().find(|r| Some(r.room_id) == room_id);
    let room = room.ok_or_else(|| AppError::new("not_found"))?;
    let dir = root.join(safe_name(&room.name)).join(date);
    let dir = dir.join(safe_name(&class));
    std::fs::create_dir_all(&dir).map_err(AppError::file)?;
    check_space(&dir, 0)?;
    let (folders, doubled) = folders(app, room.room_id)?;
    {
        let mut now = app.transfers.lock();
        now.dir = Some(dir.clone());
        now.doubled = doubled;
        now.folder.clone_from(&folder);
        now.at_ms = now_ms();
    }
    let (args, folders, day) = (&FilesCollectArgs { folder }, &folders, &dir);
    transfer(app, targets, |pk, rpc| async move {
        let name = folders.get(&pk).map_or(pk.as_str(), String::as_str);
        let stream = rpc.open_stream::<Value>("files.collect", args).await;
        let (_, _send, mut recv) = stream.map_err(answer_error)?;
        let told = |step| {
            if let Step::Bytes(n) = step {
                app.transfers.passed(n);
            }
            app.transfers.pc(&pk, |p| {
                p.count.add(&step);
                if let Step::Skipped(_, left) = step {
                    p.left = left;
                }
            });
        };
        receive(&mut recv, day, name, &told).await
    })
    .await?;
    drop(running);
    Ok(status(app))
}

async fn in_time<T>(read: impl Future<Output = std::result::Result<T, FrameError>>) -> Result<T> {
    let read = tokio::time::timeout(WAIT, read).await;
    // The stream of a failed collection ends early.
    read.map_err(|_| AppError::new("timeout"))?
        .map_err(AppError::internal)
}

/// What has happened with one file, told at once: the rest may fail.
enum Step {
    Bytes(usize),
    /// `marked`: Windows will warn before it opens the file.
    Kept {
        marked: bool,
    },
    Skipped(u32, Vec<LeftFile>),
}

async fn receive(
    recv: &mut RecvStream,
    day: &Path,
    name: &str,
    told: &(dyn Fn(Step) + Sync),
) -> Result<()> {
    let dir = day.join(name);
    let mut paths = HashSet::new();
    let (mut seen, mut total) = (0, 0u64);
    loop {
        let (rel_path, size) = match in_time(read_json(recv)).await? {
            CollectEvent::File { rel_path, size } => (rel_path, size),
            CollectEvent::Done { skipped, mut left } => {
                // The computer belongs to the students.
                left.truncate(COLLECT_MAX_LEFT);
                for file in &mut left {
                    file.name = file.name.chars().take(LEFT_NAME_MAX).collect();
                }
                told(Step::Skipped(skipped, left));
                return Ok(());
            }
        };
        // The computer checks the same, but it belongs to the students.
        seen += 1;
        total = total.saturating_add(size);
        if seen > COLLECT_MAX_FILES || total > COLLECT_MAX_BYTES {
            return Err(AppError::new("too_large"));
        }
        // The same path twice would only make this computer compare files.
        let mut part = if valid_rel_path(&rel_path) && paths.insert(rel_path.to_lowercase()) {
            check_space(day, size)?;
            let path = dir.join(rel_path.split('/').collect::<PathBuf>());
            stored(blocking(move || Part::create(&path)).await)
        } else {
            tracing::warn!("a file with a dangerous or repeated path is left out");
            None
        };
        let mut left = size;
        while left > 0 {
            let bytes = in_time(read_bin(recv)).await?;
            let rest = left.checked_sub(bytes.len() as u64);
            let rest = rest.filter(|_| !bytes.is_empty());
            left = rest.ok_or_else(|| AppError::internal("size of a file"))?;
            told(Step::Bytes(bytes.len()));
            if let Some(mut open) = part.take() {
                part = stored(blocking(move || open.write(&bytes).map(|()| open)).await);
            }
        }
        let kept = match part {
            Some(part) => stored(blocking(move || part.keep()).await),
            None => None,
        };
        told(kept.map_or_else(
            || Step::Skipped(1, Vec::new()),
            |marked| Step::Kept { marked },
        ));
    }
}

/// One file that cannot be written here must not stop the others.
fn stored<T>(result: Result<T>) -> Option<T> {
    result
        .inspect_err(|e| tracing::warn!("a collected file: {e}"))
        .ok()
}

/// A file that is being received; deleted unless it is kept.
struct Part {
    file: Option<File>,
    path: PathBuf,
    dir: PathBuf,
    name: String,
    hash: Sha256,
}

impl Drop for Part {
    fn drop(&mut self) {
        self.file = None;
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Part {
    fn create(target: &Path) -> std::io::Result<Self> {
        let dir = target.parent().unwrap_or(target).to_owned();
        std::fs::create_dir_all(&dir)?;
        let name = target.file_name().unwrap_or_default();
        let mut name = name.to_string_lossy().into_owned();
        if is_program(&name) {
            // The teacher opens it to look at the work, not to run it.
            name.push_str(".txt");
        }
        let path = dir.join(format!("{name}.part-{}", uuid::Uuid::new_v4()));
        Ok(Self {
            file: Some(File::create_new(&path)?),
            path,
            dir,
            name,
            hash: Sha256::new(),
        })
    }

    fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.hash.update(bytes);
        self.file.as_mut().map_or(Ok(()), |f| f.write_all(bytes))
    }

    /// Never replaces a file: it may be the work of another class. The same content is not
    /// stored twice. `false`: the file has no mark of a foreign computer.
    fn keep(mut self) -> std::io::Result<bool> {
        // Windows does not rename an open file.
        self.file = None;
        let marked = mark(&self.path);
        let hash = hex::encode(self.hash.clone().finalize());
        for path in numbered(&self.dir, &self.name) {
            if std::fs::symlink_metadata(&path).is_err() {
                return std::fs::rename(&self.path, path).map(|()| marked);
            }
            let old = copy_hashed(&path, &mut std::io::sink());
            if old.is_ok_and(|(_, old)| old == hash) {
                return Ok(true);
            }
        }
        Ok(true)
    }
}

/// SmartScreen and the Protected View of Office look at this mark. A disk without NTFS cannot
/// hold it: the works are collected all the same.
fn mark(path: &Path) -> bool {
    if cfg!(not(windows)) {
        return true;
    }
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    let written = std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n");
    if let Err(e) = &written {
        tracing::warn!("mark of a collected file: {e}");
    }
    written.is_ok()
}

/// Opens a folder that `collect` has made.
pub fn open(root: &Path, dir: &Path) -> Result<()> {
    let inside = dir.strip_prefix(root).is_ok_and(|rest| {
        let mut parts = rest.components();
        parts.all(|part| matches!(part, std::path::Component::Normal(_)))
    });
    if !inside || !dir.is_dir() {
        return Err(AppError::new("not_found"));
    }
    #[cfg(windows)]
    linor_win::shell::open(dir).map_err(AppError::file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use linor_net::endpoint::{bind_endpoint, lan_addr};
    use linor_net::frame::{write_bin, write_json};
    use linor_net::rpc::{next_request, reply_ok};

    /// The computer itself is changed: the agent sends paths that it should refuse.
    #[tokio::test]
    async fn a_dangerous_path_is_left_out() {
        let any = std::net::SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 0);
        let bind = || async {
            let key = linor_core::crypto::KeyPair::generate().unwrap();
            (bind_endpoint(&key.seed(), any).await.unwrap(), key.public())
        };
        let ((server, pk), (client, _)) = (bind().await, bind().await);
        server.set_alpns(vec![b"x".to_vec()]);
        let port = server.bound_sockets()[0].port();
        let addr = lan_addr(&pk, (std::net::Ipv4Addr::LOCALHOST, port).into()).unwrap();
        let agent = tokio::spawn(async move {
            let conn = server.accept().await.unwrap().await.unwrap();
            let (req, mut send, _recv) = next_request(&conn).await.unwrap();
            reply_ok(&mut send, req.id, &serde_json::json!({}))
                .await
                .unwrap();
            for path in [
                "../a",
                r"C:\a",
                "x/../../a",
                "/a",
                "good",
                "GOOD",
                "ish.docx.lnk",
            ] {
                let file = CollectEvent::File {
                    rel_path: path.into(),
                    size: 2,
                };
                write_json(&mut send, &file).await.unwrap();
                write_bin(&mut send, b"12").await.unwrap();
            }
            write_json(
                &mut send,
                &CollectEvent::Done {
                    skipped: 1,
                    left: Vec::new(),
                },
            )
            .await
            .unwrap();
            conn.closed().await;
        });
        let rpc = RpcClient::connect(&client, addr, b"x").await.unwrap();
        let (_, _send, mut recv) = rpc
            .open_stream::<Value>("files.collect", &serde_json::json!({}))
            .await
            .unwrap();
        let base = std::env::temp_dir().join(format!("linor-works-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).unwrap();
        let count = Mutex::new(Count::default());
        let told = |step| count.lock().unwrap().add(&step);
        receive(&mut recv, &base, "pc", &told).await.unwrap();
        let count = *count.lock().unwrap();
        assert_eq!((count.files, count.skipped, count.unmarked), (2, 6, 0));
        let names = |dir: &Path| std::fs::read_dir(dir).unwrap().count();
        assert_eq!((names(&base), names(&base.join("pc"))), (1, 2));
        assert!(base.join("pc").join("ish.docx.lnk.txt").exists());
        #[cfg(windows)]
        assert!(
            std::fs::read_to_string(base.join("pc").join("good:Zone.Identifier"))
                .unwrap()
                .contains("ZoneId=3")
        );
        std::fs::remove_dir_all(&base).unwrap();
        rpc.close();
        assert_eq!(folder_name("Ali", "PC-1"), "Ali (PC-1)");
        let long = folder_name(&"a".repeat(130), "PC-1");
        assert!(long.ends_with(" (PC-1)") && valid_name(&long));
        agent.await.unwrap();
    }
}
