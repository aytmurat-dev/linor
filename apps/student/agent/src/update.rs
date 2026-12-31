//! Updates of the student programs (3.2): receiving a package, unpacking it and changing to
//! the new version while no lesson is running.

use crate::app::{lock, App, VERSION};
use crate::commands::{blocking, check_caller, parse, CmdError};
use crate::conn::ConnCtx;
use anyhow::{Context, Result};
use linor_core::consts::{
    BIN_DIR, COUNTERS_FILE, COUNTER_BAD_VERSIONS, CURRENT_FILE, EARLY_FAILURE_MS, FRAME_WAIT_MS,
    PREVIOUS_FILE, PROVED_FILE, STATE_DIR, UPDATES_DIR, UPDATE_EXTENSION, UPDATE_MAX_BYTES,
};
use linor_core::proto::{ErrCode, UpdatePutArgs, UpdatePutData};
use linor_core::state::{atomic_write, read_json_opt};
use linor_core::update::{check_manifest, extract, is_newer, verify_package, UpdateError};
use linor_net::frame::{read_bin, FrameError};
use linor_net::iroh::endpoint::RecvStream;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

const META_LAST_VERSION: &str = "last_version";
/// A sender that is silent for longer has gone away.
pub(crate) const FRAME_WAIT: Duration = Duration::from_millis(FRAME_WAIT_MS);

/// An unpacked version that waits for the end of the lesson.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    version: String,
    sha256: String,
}

#[derive(Default)]
pub struct Update {
    /// Held during an upload, the unpacking and the cleaning.
    gate: Arc<tokio::sync::Mutex<()>>,
    pending: Mutex<Option<Pending>>,
    /// Wakes the change to the waiting version.
    pub wake: Notify,
    /// The process has to end with `EXIT_RESTART`.
    pub restart: AtomicBool,
}

/// Deletes the file unless `keep` is called.
pub(crate) struct TempFile(pub(crate) Option<PathBuf>);

impl TempFile {
    pub(crate) fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            remove_file(path);
        }
    }
}

fn remove_file(path: &Path) {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => tracing::error!("{}: {e}", path.display()),
        _ => {}
    }
}

fn rule(e: &UpdateError) -> CmdError {
    tracing::warn!("update refused: {e}");
    CmdError::new(ErrCode::BadRequest, e.rule.to_string())
}

fn bad_versions(data: &Path) -> Vec<String> {
    let file = data.join(STATE_DIR).join(COUNTERS_FILE);
    let counters: Value = read_json_opt(&file).ok().flatten().unwrap_or_default();
    serde_json::from_value(counters[COUNTER_BAD_VERSIONS].clone()).unwrap_or_default()
}

/// `update.put`. The caller wakes the change of the version after its reply.
pub async fn put(
    app: &Arc<App>,
    ctx: &ConnCtx,
    args: Value,
    recv: &mut RecvStream,
) -> Result<UpdatePutData, CmdError> {
    check_caller(app, ctx, "update.put")?;
    let args: UpdatePutArgs = parse(args)?;
    let manifest = check_manifest(&args.manifest, &app.cfg.release_pks).map_err(|e| rule(&e))?;
    let version = manifest.version;
    let gate = app.update.gate.clone().try_lock_owned();
    let _gate = gate.map_err(|_| CmdError::new(ErrCode::Busy, "another update is received"))?;
    let conflict = |msg: &str| CmdError::new(ErrCode::Conflict, msg);
    if bad_versions(&app.cfg.data_dir).contains(&version) {
        return Err(conflict("rolled_back"));
    }
    if !is_newer(&version, VERSION) {
        return Err(conflict(VERSION));
    }
    let next = Pending {
        version: version.clone(),
        sha256: args.sha256.clone(),
    };
    if *lock(&app.update.pending) == Some(next.clone()) {
        // The same package again, for example after a restart of the teacher application.
        return Ok(UpdatePutData { version });
    }
    if args.size > UPDATE_MAX_BYTES {
        return Err(CmdError::new(ErrCode::TooLarge, "package"));
    }
    let (platform, dir) = (app.platform.clone(), app.cfg.data_dir.clone());
    let free = blocking(move || platform.free_space(&dir)).await?;
    if free <= args.size.saturating_mul(3) {
        return Err(CmdError::new(ErrCode::Internal, "disk space"));
    }

    let updates = app.cfg.data_dir.join(UPDATES_DIR);
    let part = updates.join(format!("{version}.{UPDATE_EXTENSION}.part"));
    let package = updates.join(format!("{version}.{UPDATE_EXTENSION}"));
    // Declared before the file is open, so it is deleted after the file is closed.
    let part_guard = TempFile(Some(part.clone()));
    receive(recv, &part, args.size, &args.sha256).await?;
    let app = app.clone();
    let done = move || {
        std::fs::rename(&part, &package).map_err(CmdError::internal)?;
        part_guard.keep();
        let package_guard = TempFile(Some(package.clone()));
        install(&app, &package, &version)?;
        package_guard.keep();
        *lock(&app.update.pending) = Some(next);
        Ok(UpdatePutData { version })
    };
    blocking(move || Ok::<_, String>(done())).await?
}

/// Stores the bytes and checks rule 1 of F.8.
pub(crate) async fn receive(
    recv: &mut RecvStream,
    part: &Path,
    size: u64,
    sha256: &str,
) -> Result<(), CmdError> {
    let rule_1 = || CmdError::new(ErrCode::BadRequest, "1");
    let wanted = size;
    let mut state = (
        File::create(part).map_err(CmdError::internal)?,
        Sha256::new(),
    );
    let mut size = 0u64;
    loop {
        let frame = tokio::time::timeout(FRAME_WAIT, read_bin(recv)).await;
        let bytes = match frame.map_err(|_| CmdError::new(ErrCode::BadRequest, "timeout"))? {
            Ok(bytes) => bytes,
            // The sender has closed its side.
            Err(FrameError::Eof) => break,
            Err(e) => return Err(CmdError::new(ErrCode::BadRequest, e.to_string())),
        };
        size += bytes.len() as u64;
        if size > wanted {
            return Err(rule_1());
        }
        state = blocking(move || {
            state.0.write_all(&bytes)?;
            state.1.update(&bytes);
            Ok::<_, std::io::Error>(state)
        })
        .await?;
    }
    let (file, hash) = state;
    blocking(move || file.sync_all()).await?;
    if size != wanted || hex::encode(hash.finalize()) != sha256 {
        return Err(rule_1());
    }
    Ok(())
}

/// Unpacks a received package to `bin\<version>`.
fn install(app: &App, package: &Path, version: &str) -> Result<(), CmdError> {
    let launcher = app.platform.launcher_version();
    let open = || File::open(package).map_err(CmdError::internal);
    // The manifest inside the package counts, not the one of the request.
    let manifest = verify_package(
        open()?,
        &app.cfg.release_pks,
        Some(VERSION),
        Some(&launcher),
    )
    .map_err(|e| rule(&e))?;
    if manifest.version != version {
        return Err(CmdError::new(ErrCode::BadRequest, "3"));
    }
    let bin = app.cfg.data_dir.join(BIN_DIR);
    let (tmp, target) = (bin.join(format!("{version}.tmp")), bin.join(version));
    // Another package may wait there already.
    *lock(&app.update.pending) = None;
    for dir in [&tmp, &target] {
        remove_dir(dir).map_err(CmdError::internal)?;
    }
    std::fs::create_dir(&tmp).map_err(CmdError::internal)?;
    let done = extract(open()?, &manifest, &tmp).map_err(|e| rule(&e));
    let done = done.and_then(|()| std::fs::rename(&tmp, &target).map_err(CmdError::internal));
    if done.is_err() {
        if let Err(e) = remove_dir(&tmp) {
            tracing::error!("{}: {e}", tmp.display());
        }
    }
    done
}

fn remove_dir(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Changes to a waiting version as soon as no lesson is running.
pub async fn switch_loop(app: Arc<App>) {
    loop {
        app.update.wake.notified().await;
        let here = app.clone();
        match tokio::task::spawn_blocking(move || switch(&here)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::error!("change of the version: {e:#}"),
            Err(e) => tracing::error!("change of the version: {e}"),
        }
    }
}

impl Update {
    /// The version changes now, or as soon as the lesson is over.
    pub fn is_due(&self, lesson: bool) -> bool {
        self.restart.load(Ordering::SeqCst) || (!lesson && lock(&self.pending).is_some())
    }
}

fn switch(app: &App) -> Result<()> {
    let mut inner = app.inner();
    // Half an installation is worse than a later version; its end asks again.
    if app.current_lesson(&mut inner).is_some() || app.soft.is_busy() {
        return Ok(());
    }
    let Some(next) = lock(&app.update.pending).take() else {
        return Ok(());
    };
    let write = |name: &str, version: &str| {
        atomic_write(&app.cfg.data_dir.join(name), version.as_bytes()).context(name.to_owned())
    };
    write(PREVIOUS_FILE, VERSION)?;
    write(CURRENT_FILE, &next.version)?;
    log(app, VERSION, &next.version, "switching");
    tracing::info!(version = next.version, "changing the version");
    app.update.restart.store(true, Ordering::SeqCst);
    app.shutdown.send_replace(true);
    Ok(())
}

fn log(app: &App, from: &str, to: &str, result: &str) {
    let detail = json!({"from": from, "to": to, "result": result});
    app.db.log_event("update", None, Some(&detail));
}

/// Writes the outcome when another version ran before (3.2.5).
pub fn report_version(app: &App) -> Result<()> {
    let last = app.db.meta_get(META_LAST_VERSION)?;
    if last.as_deref() == Some(VERSION) {
        return Ok(());
    }
    if let Some(last) = last {
        let bad = bad_versions(&app.cfg.data_dir).contains(&last);
        log(app, &last, VERSION, if bad { "rolled_back" } else { "ok" });
    }
    app.db.meta_set(META_LAST_VERSION, VERSION)?;
    Ok(())
}

/// This version has replaced another one and has not worked for long yet: the launcher can go back.
pub(crate) fn on_trial(data: &Path) -> bool {
    let read = |name| std::fs::read_to_string(data.join(name)).ok();
    read(PREVIOUS_FILE).is_some_and(|v| v.trim() != VERSION)
        && read(PROVED_FILE).is_none_or(|v| v.trim() != VERSION)
}

/// Deletes old versions and packages once this version has proved itself (3.2.8).
pub async fn clean_later(app: Arc<App>) {
    tokio::time::sleep(Duration::from_millis(EARLY_FAILURE_MS)).await;
    // Waits for an upload; its files are needed.
    let _gate = app.update.gate.lock().await;
    let here = app.clone();
    if let Err(e) = tokio::task::spawn_blocking(move || clean(&here)).await {
        tracing::error!("cleaning: {e}");
    }
}

pub fn clean(app: &App) {
    let data = &app.cfg.data_dir;
    let mut keep = vec![VERSION.to_owned()];
    for name in [CURRENT_FILE, PREVIOUS_FILE] {
        match std::fs::read_to_string(data.join(name)) {
            Ok(text) => keep.push(text.trim().to_owned()),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return tracing::error!("{name}: {e}"),
        }
    }
    keep.extend(
        lock(&app.update.pending)
            .as_ref()
            .map(|p| p.version.clone()),
    );
    let entries = |dir: &str| {
        std::fs::read_dir(data.join(dir))
            .into_iter()
            .flatten()
            .flatten()
    };
    for entry in entries(BIN_DIR) {
        if keep.iter().any(|k| entry.file_name() == k.as_str()) {
            continue;
        }
        match remove_dir(&entry.path()) {
            Ok(()) => tracing::info!("{} deleted", entry.path().display()),
            Err(e) => tracing::error!("{}: {e}", entry.path().display()),
        }
    }
    for entry in entries(UPDATES_DIR) {
        remove_file(&entry.path());
    }
}
