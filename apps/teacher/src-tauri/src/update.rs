//! Updates of the student programs (3.3): the chosen package and its delivery.

use crate::app::App;
use crate::db::{AgentRow, ACTIVE, M_UPDATE_AUTO, M_UPDATE_BAD};
use crate::discovery::last_seen;
use crate::engine::by_name;
use crate::error::{AppError, Result};
use crate::lesson::Targets;
use crate::link::open;
use futures_util::StreamExt;
use linor_core::consts::{
    ALPN_SESSION, EARLY_FAILURE_MS, UPDATES_DIR, UPDATE_EXTENSION, UPDATE_MAX_BYTES,
};
use linor_core::crypto::Pk;
use linor_core::doc::SignedDoc;
use linor_core::proto::{ErrCode, UpdatePutArgs, UpdatePutData};
use linor_core::update::{is_newer, read_manifest, verify_package, UpdateError, UpdateManifest};
use linor_net::rpc::{RpcClient, RpcError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

pub const FRAME: usize = 1 << 20;
const PARALLEL: usize = 4;
/// The computer unpacks the package before it answers.
const ANSWER_WAIT: Duration = Duration::from_secs(60);
const WATCH_EVERY: Duration = Duration::from_secs(5);
const AUTO_EVERY: Duration = Duration::from_secs(30);
/// One computer must run the new version for so long before the others get it (3.3.4): until
/// the launcher there no longer takes the version back. One that does so later stops the
/// delivery (`mark_bad`).
const PROVE: Duration = Duration::from_millis(EARLY_FAILURE_MS + 60_000);
/// Pause of the automatic delivery after a failure of the computer itself. A computer that
/// waits for the end of a lesson is asked again too: it forgets the package when it restarts.
const RETRY: Duration = Duration::from_secs(600);
const PART: &str = "new.part";
const NEED_SETUP: &str = "update_need_setup";
const STOPPED: &str = "update_stopped";

/// The verified package in `updates\`.
#[derive(Debug, Clone)]
struct Package {
    path: PathBuf,
    manifest: UpdateManifest,
    doc: SignedDoc,
    size: u64,
    sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Progress {
    /// Percent of the bytes.
    Sending(u8),
    /// Accepted; changes to the new version after the lesson.
    Waiting {
        since: Instant,
        /// The computer was offline since then.
        away: bool,
    },
    Failed {
        code: String,
        at: Instant,
    },
}

#[derive(Default)]
struct State {
    package: Option<Package>,
    pcs: HashMap<Pk, Progress>,
    /// Computers that are online with the version of the package.
    updated: HashMap<Pk, Instant>,
    /// One of them stayed so long enough.
    tested: bool,
    /// Computers that have run this version: one that shows an older one again took it back.
    had: HashSet<Pk>,
    /// Grows when the administrator stops the delivery: older jobs end.
    stops: u64,
}

pub struct Update {
    state: Mutex<State>,
    /// Versions from the discovery. Nobody has signed them, so they only tell whom to ask.
    heard: Mutex<HashMap<Pk, String>>,
    /// Held while a package is checked and stored.
    loading: Mutex<()>,
    places: Semaphore,
    pub prove: Duration,
    #[cfg(test)]
    pub most: std::sync::atomic::AtomicUsize,
    /// Percents that the page could show during the deliveries.
    #[cfg(test)]
    pub shown: Mutex<Vec<u8>>,
}

impl Default for Update {
    fn default() -> Self {
        Self {
            state: Mutex::default(),
            heard: Mutex::default(),
            loading: Mutex::default(),
            places: Semaphore::new(PARALLEL),
            prove: PROVE,
            #[cfg(test)]
            most: Default::default(),
            #[cfg(test)]
            shown: Mutex::default(),
        }
    }
}

impl Update {
    pub fn heard(&self, pk: &Pk, version: String) {
        lock(&self.heard).insert(pk.clone(), version);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A package that a computer took back, and these computers. Stays after a restart.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Bad {
    version: String,
    pcs: Vec<Pk>,
    /// The administrator goes on without these computers.
    #[serde(default)]
    go_on: bool,
}

fn bad(app: &App, version: &str) -> Result<Option<Bad>> {
    let text = app.db.meta(M_UPDATE_BAD)?;
    let bad = text.and_then(|t| serde_json::from_str::<Bad>(&t).ok());
    Ok(bad.filter(|b| b.version == version))
}

/// This computer took the version back: the automatic delivery ends.
fn mark_bad(app: &App, version: &str, pk: &Pk) -> Result<()> {
    let mut known = bad(app, version)?.unwrap_or_default();
    known.version = version.to_owned();
    known.go_on = false;
    if !known.pcs.contains(pk) {
        known.pcs.push(pk.clone());
    }
    app.db.set_meta(M_UPDATE_AUTO, "false")?;
    app.db
        .set_meta(M_UPDATE_BAD, &serde_json::to_string(&known)?)
}

fn auto(app: &App) -> Result<bool> {
    Ok(app.db.meta(M_UPDATE_AUTO)?.as_deref() == Some("true"))
}

// ---- the package ----

pub fn rule_error(rule: impl std::fmt::Display) -> AppError {
    let rule = rule.to_string();
    if rule == "6" {
        return AppError::new(NEED_SETUP);
    }
    AppError::new(&format!("update_rule_{rule}"))
}

fn check(path: &Path, release_pks: &[String]) -> Result<(UpdateManifest, SignedDoc)> {
    let refuse = |e: UpdateError| {
        tracing::warn!("package refused: {e}");
        rule_error(e.rule)
    };
    let file = || File::open(path).map_err(AppError::file);
    let manifest = verify_package(file()?, release_pks, None, None).map_err(refuse)?;
    Ok((manifest, read_manifest(file()?).map_err(refuse)?))
}

/// Copies to `to` and returns the size and the hash.
pub fn copy_hashed(from: &Path, to: &mut dyn Write) -> std::io::Result<(u64, String)> {
    let mut file = File::open(from)?;
    let (mut hash, mut size) = (Sha256::new(), 0u64);
    let mut buffer = vec![0u8; FRAME];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok((size, hex::encode(hash.finalize())));
        }
        hash.update(&buffer[..read]);
        to.write_all(&buffer[..read])?;
        size += read as u64;
    }
}

/// Deletes everything in `updates\` except one file.
fn clean(dir: &Path, keep: Option<&Path>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if Some(path.as_path()) != keep {
            if let Err(e) = std::fs::remove_file(&path) {
                tracing::warn!("{}: {e}", path.display());
            }
        }
    }
}

/// Takes a package chosen by the administrator. The old one stays when the new one is bad.
pub fn load(app: &App, source: &Path) -> Result<()> {
    app.admin.touch()?;
    let _loading = lock(&app.update.loading);
    let size = std::fs::metadata(source).map_err(AppError::file)?.len();
    if size > UPDATE_MAX_BYTES {
        return Err(AppError::new("too_large"));
    }
    let dir = app.dir.join(UPDATES_DIR);
    std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
    let part = dir.join(PART);
    // The copy is checked, so a later change of the source does not matter.
    let result = store(app, source, &dir, &part);
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn store(app: &App, source: &Path, dir: &Path, part: &Path) -> Result<()> {
    let mut out = File::create(part).map_err(AppError::internal)?;
    let (size, sha256) = copy_hashed(source, &mut out).map_err(AppError::file)?;
    out.sync_all().map_err(AppError::internal)?;
    drop(out);
    let (manifest, doc) = check(part, &app.release_pks)?;
    let path = dir.join(format!("{}.{UPDATE_EXTENSION}", manifest.version));

    let mut state = lock(&app.update.state);
    let sending = |p: &Progress| matches!(p, Progress::Sending(_));
    if state.pcs.values().any(sending) {
        return Err(AppError::new("update_sending"));
    }
    let same = |old: &Package| old.sha256 == sha256;
    if !state.package.as_ref().is_some_and(same) {
        // A new package is tried on one computer first.
        app.db.set_meta(M_UPDATE_AUTO, "false")?;
    }
    std::fs::rename(part, &path).map_err(AppError::internal)?;
    clean(dir, Some(&path));
    tracing::info!(version = manifest.version, "package loaded");
    *state = State {
        package: Some(Package {
            path,
            manifest,
            doc,
            size,
            sha256,
        }),
        stops: state.stops,
        ..State::default()
    };
    Ok(())
}

/// Finds the stored package again at start.
pub fn restore(app: &App) {
    let _loading = lock(&app.update.loading);
    let dir = app.dir.join(UPDATES_DIR);
    let entries = std::fs::read_dir(&dir).into_iter().flatten().flatten();
    let path = entries
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == UPDATE_EXTENSION))
        // Two files are left when the application ended during a change.
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
    let Some(path) = path else { return };
    let read = || -> Result<Package> {
        let (manifest, doc) = check(&path, &app.release_pks)?;
        let hashed = copy_hashed(&path, &mut std::io::sink());
        let (size, sha256) = hashed.map_err(AppError::file)?;
        Ok(Package {
            path: path.clone(),
            manifest,
            doc,
            size,
            sha256,
        })
    };
    match read() {
        Ok(package) => lock(&app.update.state).package = Some(package),
        Err(e) => tracing::error!("stored package: {e}"),
    }
}

// ---- state of the computers ----

fn rows(app: &App) -> Result<Vec<AgentRow>> {
    let mut rows = app.db.agents()?;
    rows.retain(|r| r.state == ACTIVE);
    rows.sort_by(by_name);
    Ok(rows)
}

fn is_old(row: &AgentRow, version: &str) -> bool {
    let ver = row.agent_ver.as_deref();
    ver.is_none_or(|ver| is_newer(version, ver))
}

/// Follows the versions and the presence of the computers.
fn watch(app: &App, rows: &[AgentRow]) {
    let online: Vec<bool> = rows.iter().map(|r| last_seen(app, &r.agent_pk)).collect();
    let mut state = lock(&app.update.state);
    let state = &mut *state;
    let Some(version) = state.package.as_ref().map(|p| &p.manifest.version) else {
        return;
    };
    for (row, online) in rows.iter().zip(online) {
        let pk = &row.agent_pk;
        if row.agent_ver.as_ref() == Some(version) {
            state.had.insert(pk.clone());
        } else if is_old(row, version) && state.had.remove(pk) {
            // Nobody has to send the package once more to learn it (V12C-01).
            tracing::warn!(agent = %pk, version, "the version was taken back");
            state.tested = false;
            if let Err(e) = mark_bad(app, version, pk) {
                tracing::error!("update: {e}");
            }
        }
        if online && row.agent_ver.as_ref() == Some(version) {
            let since = state.updated.entry(pk.clone()).or_insert_with(Instant::now);
            state.tested |= since.elapsed() >= app.update.prove;
        } else {
            state.updated.remove(pk);
        }
        let done = match state.pcs.get_mut(pk) {
            Some(Progress::Sending(_)) | None => false,
            Some(_) if !is_old(row, version) => true,
            Some(Progress::Waiting { away, .. }) => {
                *away |= !online;
                // It came back with the old version: the package is forgotten there.
                *away && online
            }
            Some(Progress::Failed { .. }) => false,
        };
        if done {
            state.pcs.remove(pk);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PcState {
    /// There is no package to compare with.
    Unknown,
    Current,
    Outdated,
    Sending,
    Waiting,
    Offline,
    RolledBack,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PcUpdate {
    pub agent_pk: Pk,
    pub room_id: Uuid,
    pub pc_name: String,
    pub version: Option<String>,
    pub online: bool,
    pub last_seen_ms: Option<i64>,
    pub state: PcState,
    pub percent: u8,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateStatus {
    pub package: Option<UpdateManifest>,
    pub auto: bool,
    /// A computer took the package back: it is broken.
    pub rolled_back: bool,
    /// The package may go to all computers.
    pub tested: bool,
    pub proving: Option<Proving>,
    pub size: u64,
    pub pcs: Vec<PcUpdate>,
}

/// The first computer with the new version is still being watched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Proving {
    pub pc_name: String,
    pub for_s: u64,
    pub left_s: u64,
}

pub fn status(app: &App) -> Result<UpdateStatus> {
    app.admin.check()?;
    let rows = rows(app)?;
    watch(app, &rows);
    let (package, size, progress, tested, first) = {
        let state = lock(&app.update.state);
        let package = state.package.as_ref().map(|p| p.manifest.clone());
        let size = state.package.as_ref().map_or(0, |p| p.size);
        let first = state.updated.iter().min_by_key(|(_, since)| **since);
        let first = first.map(|(pk, since)| (pk.clone(), since.elapsed()));
        (package, size, state.pcs.clone(), state.tested, first)
    };
    let proving = first.filter(|_| !tested).and_then(|(pk, time)| {
        Some(Proving {
            pc_name: rows.iter().find(|r| r.agent_pk == pk)?.pc_name.clone(),
            for_s: time.as_secs(),
            left_s: app.update.prove.saturating_sub(time).as_secs(),
        })
    });
    let bad = match &package {
        Some(p) => bad(app, &p.version)?,
        None => None,
    };
    let broken = bad.as_ref().is_some_and(|b| !b.go_on);
    let pcs = rows.into_iter().map(|row| {
        let online = last_seen(app, &row.agent_pk);
        let refused = bad.as_ref().is_some_and(|b| b.pcs.contains(&row.agent_pk));
        let (mut percent, mut error) = (0, None);
        let state = match (&package, progress.get(&row.agent_pk)) {
            (None, _) => PcState::Unknown,
            (Some(p), _) if !is_old(&row, &p.version) => PcState::Current,
            (_, Some(Progress::Sending(n))) => {
                percent = *n;
                PcState::Sending
            }
            _ if refused => PcState::RolledBack,
            _ if !online => PcState::Offline,
            (_, Some(Progress::Waiting { .. })) => PcState::Waiting,
            (_, Some(Progress::Failed { code, .. })) => {
                error = Some(code.clone());
                PcState::Error
            }
            (_, None) => PcState::Outdated,
        };
        PcUpdate {
            agent_pk: row.agent_pk,
            room_id: row.room_id,
            pc_name: row.pc_name,
            version: row.agent_ver,
            last_seen_ms: row.last_seen_ms,
            online,
            state,
            percent,
            error,
        }
    });
    Ok(UpdateStatus {
        pcs: pcs.collect(),
        auto: auto(app)?,
        rolled_back: broken,
        tested: tested && !broken,
        proving,
        size,
        package,
    })
}

// ---- delivery ----

/// The package may go to more than one computer.
fn check_tested(app: &App) -> Result<()> {
    let (version, tested) = {
        let state = lock(&app.update.state);
        let package = state.package.as_ref();
        let package = package.ok_or_else(|| AppError::new("update_no_package"))?;
        (package.manifest.version.clone(), state.tested)
    };
    if bad(app, &version)?.is_some_and(|b| !b.go_on) {
        return Err(AppError::new("update_rolled_back"));
    }
    if !tested {
        return Err(AppError::new("update_not_tested"));
    }
    Ok(())
}

/// One computer, perhaps a broken one or one in wrong hands, must not stop the update of all
/// others: the administrator leaves it out (V12S-04). The next one stops it again.
pub fn go_on(app: &App) -> Result<()> {
    app.admin.touch()?;
    let state = lock(&app.update.state);
    let package = state.package.as_ref();
    let package = package.ok_or_else(|| AppError::new("update_no_package"))?;
    let version = &package.manifest.version;
    if let Some(mut known) = bad(app, version)? {
        known.go_on = true;
        app.db
            .set_meta(M_UPDATE_BAD, &serde_json::to_string(&known)?)?;
        app.db.audit("update_go_on", None, Some(version))?;
    }
    Ok(())
}

pub fn set_auto(app: &App, on: bool) -> Result<()> {
    app.admin.touch()?;
    if on {
        check_tested(app)?;
    }
    app.db
        .set_meta(M_UPDATE_AUTO, if on { "true" } else { "false" })
}

/// One delivery that `claim` allowed.
pub struct Job {
    pk: Pk,
    package: Package,
    /// The computer had accepted the package before.
    repeated: bool,
    /// Chosen by hand, one computer: also after a failure of another one.
    single: bool,
    stops: u64,
}

fn stopped(app: &App, job: &Job) -> bool {
    lock(&app.update.state).stops != job.stops
}

/// Ends the delivery, also the automatic one. A computer that has the whole package keeps it.
pub fn stop(app: &App) -> Result<()> {
    app.admin.touch()?;
    lock(&app.update.state).stops += 1;
    app.db.set_meta(M_UPDATE_AUTO, "false")?;
    app.db.audit("update_stop", None, None)
}

/// Marks the chosen computers that are online, have an old version and did not take this
/// package back.
fn claim(app: &App, wanted: impl Fn(&Pk, Option<&Progress>) -> bool) -> Result<Vec<Job>> {
    let rows = rows(app)?;
    watch(app, &rows);
    let bad_pcs = {
        let state = lock(&app.update.state);
        let version = state.package.as_ref().map(|p| p.manifest.version.clone());
        drop(state);
        match version {
            Some(v) => bad(app, &v)?.unwrap_or_default().pcs,
            None => return Err(AppError::new("update_no_package")),
        }
    };
    let online: Vec<bool> = rows.iter().map(|r| last_seen(app, &r.agent_pk)).collect();
    let mut state = lock(&app.update.state);
    let Some(package) = state.package.clone() else {
        return Ok(Vec::new());
    };
    let mut jobs = Vec::new();
    for (row, online) in rows.into_iter().zip(online) {
        let pk = row.agent_pk.clone();
        let now = state.pcs.get(&pk);
        if !online
            || !is_old(&row, &package.manifest.version)
            || bad_pcs.contains(&pk)
            || matches!(now, Some(Progress::Sending(_)))
            || !wanted(&pk, now)
        {
            continue;
        }
        jobs.push(Job {
            repeated: matches!(now, Some(Progress::Waiting { .. })),
            package: package.clone(),
            pk: pk.clone(),
            single: false,
            stops: state.stops,
        });
        state.pcs.insert(pk, Progress::Sending(0));
    }
    Ok(jobs)
}

/// Starts a delivery by hand; `deliver` runs it.
pub fn push(app: &App, targets: &Targets) -> Result<Vec<Job>> {
    app.admin.touch()?;
    match targets {
        Targets::Some(pks) if pks.len() <= 1 => {
            let mut jobs = claim(app, |pk, _| pks.contains(pk))?;
            jobs.iter_mut().for_each(|job| job.single = true);
            Ok(jobs)
        }
        Targets::Some(pks) => {
            check_tested(app)?;
            claim(app, |pk, _| pks.contains(pk))
        }
        Targets::All(_) => {
            check_tested(app)?;
            claim(app, |_, _| true)
        }
    }
}

pub async fn deliver(app: &App, jobs: Vec<Job>) {
    let calls = jobs.into_iter().map(|job| async move {
        // Never closed.
        let _place = app.update.places.acquire().await;
        #[cfg(test)]
        {
            let used = PARALLEL - app.update.places.available_permits();
            let order = std::sync::atomic::Ordering::SeqCst;
            app.update.most.fetch_max(used, order);
        }
        // The package may be bad by now, or the delivery stopped (V12C-13).
        let version = &job.package.manifest.version;
        let broken = bad(app, version).is_ok_and(|b| b.is_some_and(|b| !b.go_on));
        let result = if stopped(app, &job) || (broken && !job.single) {
            Err(AppError::new(STOPPED))
        } else {
            send(app, &job).await
        };
        if let Err(e) = finish(app, &job, result) {
            tracing::error!(agent = %job.pk, "update: {e}");
        }
    });
    futures_util::future::join_all(calls).await;
}

/// Records the answer of the computer.
fn finish(app: &App, job: &Job, result: Result<()>) -> Result<()> {
    let version = &job.package.manifest.version;
    let next = match &result {
        Ok(()) => Some(Progress::Waiting {
            since: Instant::now(),
            away: false,
        }),
        Err(e) if ["update_rolled_back", "conflict", STOPPED].contains(&e.code.as_str()) => None,
        Err(e) => Some(Progress::Failed {
            code: e.code.clone(),
            at: Instant::now(),
        }),
    };
    {
        let mut state = lock(&app.update.state);
        // The next lines may fail, and `Sending` would block the computer for ever.
        match next {
            Some(next) => state.pcs.insert(job.pk.clone(), next),
            None => state.pcs.remove(&job.pk),
        };
        if matches!(&result, Err(e) if e.code == "update_rolled_back") {
            mark_bad(app, version, &job.pk)?;
        }
    }
    match result {
        Ok(()) if job.repeated => Ok(()),
        Ok(()) => app
            .db
            .audit("update_push", Some(job.pk.as_str()), Some(version)),
        Err(e) => {
            tracing::info!(agent = %job.pk, "update not delivered: {e}");
            Ok(())
        }
    }
}

/// Meaning of the answers of `update.put`.
fn answer_error(e: RpcError) -> AppError {
    let RpcError::Remote { code, msg, .. } = &e else {
        return e.into();
    };
    match (code, msg.as_str()) {
        (ErrCode::Conflict, "rolled_back") => AppError::new("update_rolled_back"),
        (ErrCode::BadRequest, "timeout") => AppError::new("timeout"),
        (ErrCode::BadRequest, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9") => {
            rule_error(msg)
        }
        (ErrCode::Busy, _) => AppError::new("update_busy"),
        (ErrCode::Internal, "disk space") => AppError::new("update_no_space"),
        _ => e.into(),
    }
}

async fn send(app: &App, job: &Job) -> Result<()> {
    let addr = app.engine.address(&job.pk)?;
    let (rpc, hello) = open(app, &job.pk, addr, ALPN_SESSION).await?;
    // It has got the version from somebody else.
    let result = match is_newer(&job.package.manifest.version, &hello.agent_ver) {
        true => upload(app, job, &rpc).await,
        false => Err(AppError::new(ErrCode::Conflict.as_str())),
    };
    rpc.close();
    result
}

async fn upload(app: &App, job: &Job, rpc: &RpcClient) -> Result<()> {
    let package = &job.package;
    let args = UpdatePutArgs {
        manifest: package.doc.clone(),
        size: package.size,
        sha256: package.sha256.clone(),
    };
    let progress = |sent: u64| {
        if stopped(app, job) {
            return Err(AppError::new(STOPPED));
        }
        let percent = sent.min(package.size) * 100 / package.size.max(1);
        let mut state = lock(&app.update.state);
        let percent = u8::try_from(percent).unwrap_or(100);
        state.pcs.insert(job.pk.clone(), Progress::Sending(percent));
        drop(state);
        #[cfg(test)]
        if let Ok(status) = status(app) {
            lock(&app.update.shown).extend(status.pcs.iter().map(|p| p.percent));
        }
        Ok(())
    };
    let request = ("update.put", &args);
    let answer: Result<UpdatePutData> = send_file(
        rpc,
        request,
        &package.path,
        ANSWER_WAIT,
        answer_error,
        progress,
    )
    .await;
    answer.map(|_| ())
}

/// Sends a file after its request. `progress` gets the bytes that are gone, and its error ends
/// the upload.
pub async fn send_file<T: DeserializeOwned>(
    rpc: &RpcClient,
    (op, args): (&str, &impl Serialize),
    path: &Path,
    wait: Duration,
    answer_error: fn(RpcError) -> AppError,
    progress: impl Fn(u64) -> Result<()>,
) -> Result<T> {
    let mut file = File::open(path).map_err(AppError::internal)?;
    let mut upload = rpc.upload(op, args).await.map_err(answer_error)?;
    let mut sent = 0u64;
    loop {
        let read = move || {
            let mut frame = Vec::with_capacity(FRAME);
            let part = (&file).take(FRAME as u64).read_to_end(&mut frame);
            part.map(|_| (file, frame))
        };
        let next = tokio::task::spawn_blocking(read);
        let next = next.await.map_err(AppError::internal)?;
        let (rest, frame) = next.map_err(AppError::internal)?;
        file = rest;
        // The computer may answer before the end.
        if frame.is_empty() || !upload.send(&frame).await.map_err(answer_error)? {
            break;
        }
        sent += frame.len() as u64;
        progress(sent)?;
    }
    upload.finish(wait).await.map_err(answer_error)
}

// ---- background ----

/// The automatic delivery may try this computer now.
fn due(progress: Option<&Progress>) -> bool {
    match progress {
        None => true,
        Some(Progress::Sending(_)) => false,
        Some(Progress::Waiting { since, .. }) => since.elapsed() >= RETRY,
        Some(Progress::Failed { code, at }) => match code.as_str() {
            "offline" | "timeout" | "update_busy" => true,
            // The answer would be the same.
            NEED_SETUP => false,
            code if code.starts_with("update_rule_") => false,
            _ => at.elapsed() >= RETRY,
        },
    }
}

/// Computers for one cycle of the automatic delivery. Works also while the administration
/// section is closed.
pub fn auto_jobs(app: &App) -> Result<Vec<Job>> {
    if !auto(app)? || lock(&app.update.state).package.is_none() {
        return Ok(Vec::new());
    }
    claim(app, |_, progress| due(progress))
}

/// Asks the computers that announce another version than the known one. `open` keeps the answer.
async fn ask_versions(app: &App) -> Result<()> {
    let rows = rows(app)?.into_iter();
    let heard = lock(&app.update.heard).clone();
    let changed = rows.filter(|r| {
        let ver = heard.get(&r.agent_pk);
        ver.is_some_and(|v| r.agent_ver.as_ref() != Some(v)) && last_seen(app, &r.agent_pk)
    });
    futures_util::stream::iter(changed)
        .for_each_concurrent(PARALLEL, |row| async move {
            let Ok(addr) = app.engine.address(&row.agent_pk) else {
                return;
            };
            match open(app, &row.agent_pk, addr, ALPN_SESSION).await {
                Ok((rpc, _)) => rpc.close(),
                Err(e) => tracing::debug!(agent = %row.agent_pk, "version: {e}"),
            }
        })
        .await;
    Ok(())
}

/// Beside `watch_loop`: a silent computer must not hold up the rest.
pub async fn version_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(AUTO_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if let Err(e) = ask_versions(&app).await {
            tracing::error!("versions: {e}");
        }
    }
}

pub async fn watch_loop(app: Arc<App>) {
    let here = app.clone();
    if let Err(e) = tokio::task::spawn_blocking(move || restore(&here)).await {
        tracing::error!("stored package: {e}");
    }
    let mut every = tokio::time::interval(WATCH_EVERY);
    let mut send = tokio::time::interval(AUTO_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    send.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = every.tick() => match rows(&app) {
                Ok(rows) => watch(&app, &rows),
                Err(e) => tracing::error!("update: {e}"),
            },
            _ = send.tick() => match auto_jobs(&app) {
                Ok(jobs) => {
                    let app = app.clone();
                    tokio::spawn(async move { deliver(&app, jobs).await });
                }
                Err(e) => tracing::error!("update: {e}"),
            },
        }
    }
}
