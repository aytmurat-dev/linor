//! Programs of this computer: the list, and the orders of the administrator to install and remove
//! them (Phase 10). The orders wait in a file while a lesson is running.

use crate::app::{lock, App};
use crate::commands::{blocking, check_caller, data, empty, log_admin, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::state::state_file;
use crate::update::{receive, TempFile};
use anyhow::{Context, Result};
use linor_core::consts::{
    DISK_MIN_FREE, LOGS_DIR, PERMIT_SKEW_MS, SOFT_DIR, SOFT_JOBS_FILE, SOFT_JOBS_MAX, SOFT_KEEP_MS,
    SOFT_LIST_MAX, SOFT_LOG_FILE, SOFT_MAX_BYTES, SOFT_TICK_MS,
};
use linor_core::doc::SignedDoc;
use linor_core::proto::{
    DocArgs, ErrCode, FreezeState, SoftCancelArgs, SoftJobInfo, SoftJobsData, SoftListData,
    SoftPutArgs,
};
use linor_core::soft::{
    check_job, install_outcome, is_present, remove_outcome, signed_by_org, valid_sha256,
    InstalledProgram, InstallerExt, JobState, Outcome, Removed, SoftJob, Step, FAIL_EXIT,
    FAIL_FILE, FAIL_INTERRUPTED, FAIL_KEY, FAIL_MANUAL, FAIL_MISSING, FAIL_PROTECTED, FAIL_START,
    FAIL_TIMEOUT,
};
use linor_core::state::{atomic_write, read_json_opt};
use linor_net::iroh::endpoint::RecvStream;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::Notify;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

/// The end of the log of Windows Installer that is kept after a failure.
const LOG_BYTES: usize = 64 << 10;

/// One order in `soft_jobs.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Job {
    /// Checked again before every step: the organization may have another key by then.
    doc: SignedDoc,
    job: SoftJob,
    by: String,
    /// Steps that are over.
    done: usize,
    /// One of them asks for a restart of Windows.
    #[serde(default)]
    reboot: bool,
    /// The administrator has allowed it just now, so it does not wait for the end of the lesson.
    #[serde(default)]
    now: bool,
    #[serde(flatten)]
    state: JobState,
}

impl Job {
    fn info(&self) -> SoftJobInfo {
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        // The program that the administrator chose; what it needs comes before it.
        let last = self.job.steps.last();
        SoftJobInfo {
            job_id: self.job.job_id,
            issued_ms: self.job.issued_ms,
            action: last.map_or("", Step::action).to_owned(),
            name: last.map_or("", Step::name).to_owned(),
            version: last.map_or("", Step::version).to_owned(),
            done: count(self.done),
            steps: count(self.job.steps.len()),
            state: self.state.clone(),
        }
    }

    /// Takes the result of the present step.
    fn step_over(&mut self, state: JobState) {
        match state {
            JobState::Done | JobState::Reboot => {
                self.reboot |= state == JobState::Reboot;
                self.done += 1;
                self.state = if self.done < self.job.steps.len() {
                    JobState::Queued
                } else if self.reboot {
                    JobState::Reboot
                } else {
                    JobState::Done
                };
            }
            other => self.state = other,
        }
    }
}

const GATE_WAIT: Duration = Duration::from_secs(3);

pub struct Soft {
    /// Held during an upload.
    gate: tokio::sync::Mutex<()>,
    jobs: Mutex<Vec<Job>>,
    /// Files that came for an order that is still on its way.
    fresh: Mutex<HashSet<String>>,
    /// A step is running: the version of Linor does not change and no maintenance begins.
    busy: AtomicBool,
    pub wake: Notify,
}

impl Soft {
    pub fn load(data_dir: &Path) -> Self {
        let file = state_file(data_dir, SOFT_JOBS_FILE);
        let jobs = read_json_opt(&file).unwrap_or_else(|e| {
            tracing::error!("{}: {e}", file.display());
            None
        });
        Self {
            gate: tokio::sync::Mutex::default(),
            jobs: Mutex::new(jobs.unwrap_or_default()),
            fresh: Mutex::default(),
            busy: AtomicBool::new(false),
            wake: Notify::new(),
        }
    }

    /// Takes the orders of another start (tests).
    pub fn replace(&self, other: Self) {
        *lock(&self.jobs) = other.jobs.into_inner().unwrap_or_default();
    }

    /// This file comes for an order that is still on its way.
    pub(crate) fn expect(&self, sha256: &str) {
        lock(&self.fresh).insert(sha256.to_owned());
    }

    /// Its order is here.
    pub(crate) fn arrived(&self, sha256: &str) {
        lock(&self.fresh).remove(sha256);
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
}

pub(crate) fn soft_dir(app: &App) -> PathBuf {
    app.cfg.data_dir.join(SOFT_DIR)
}

/// The name is the hash of the content, so a file never changes under its name.
pub(crate) fn soft_file(app: &App, sha256: &str, ext: InstallerExt) -> PathBuf {
    soft_dir(app).join(format!("{sha256}.{}", ext.as_str()))
}

fn save(app: &App, jobs: &[Job]) -> Result<()> {
    let bytes = serde_json::to_vec(jobs)?;
    atomic_write(&state_file(&app.cfg.data_dir, SOFT_JOBS_FILE), &bytes).context(SOFT_JOBS_FILE)
}

/// Changes the orders and stores them; without storing, nothing has changed.
fn change<T>(app: &App, act: impl FnOnce(&mut Vec<Job>) -> T) -> Result<T> {
    let mut jobs = lock(&app.soft.jobs);
    let mut new = jobs.clone();
    let result = act(&mut new);
    save(app, &new)?;
    *jobs = new;
    Ok(result)
}

fn is_frozen(app: &App) -> bool {
    app.freeze_status().current == FreezeState::Frozen
}

/// Nobody can take the right to install away from a thief of the organization key without the
/// recovery key, so this computer has to know it first. What is installed on a frozen computer
/// is gone after its next start.
pub(crate) fn check_ready(app: &App) -> Result<(), CmdError> {
    let conflict = |msg: &str| Err(CmdError::new(ErrCode::Conflict, msg));
    if app.room().is_none_or(|room| room.recovery_pk.is_none()) {
        return conflict("no_recovery");
    }
    if is_frozen(app) {
        return conflict("frozen");
    }
    Ok(())
}

// ---- commands ----

pub async fn list(app: &Arc<App>) -> Reply {
    let platform = app.platform.clone();
    let mut programs = blocking(move || platform.installed_programs()).await?;
    let truncated = programs.len() > SOFT_LIST_MAX;
    programs.truncate(SOFT_LIST_MAX);
    data(&SoftListData {
        programs,
        truncated,
    })
}

/// `soft.put`: the bytes follow the request.
pub async fn put(app: &Arc<App>, ctx: &ConnCtx, args: Value, recv: &mut RecvStream) -> Reply {
    check_caller(app, ctx, "soft.put")?;
    let args: SoftPutArgs = parse(args)?;
    // The hash becomes the name of a file.
    if !valid_sha256(&args.sha256) {
        return Err(CmdError::new(ErrCode::BadRequest, "sha256"));
    }
    if args.size > SOFT_MAX_BYTES {
        return Err(CmdError::new(ErrCode::TooLarge, "installer"));
    }
    check_ready(app)?;
    let busy = |_| CmdError::new(ErrCode::Busy, "another installer is received");
    // The end of an order deletes old files under the same lock, which takes a moment.
    let _gate = tokio::time::timeout(GATE_WAIT, app.soft.gate.lock())
        .await
        .map_err(busy)?;
    let target = soft_file(app, &args.sha256, args.ext);
    let (dir, there) = (soft_dir(app), target.clone());
    // An older order with the same file may be over: its end must not delete it now.
    app.soft.expect(&args.sha256);
    let platform = app.platform.clone();
    let free = blocking(move || -> Result<Option<u64>> {
        std::fs::create_dir_all(&dir)?;
        if let Ok(file) = File::options().write(true).open(&there) {
            // Kept for another day.
            file.set_modified(SystemTime::now())?;
            return Ok(None);
        }
        platform.free_space(&dir).map(Some)
    })
    .await?;
    let Some(free) = free else {
        return empty();
    };
    if free <= args.size.saturating_mul(3).max(args.size + DISK_MIN_FREE) {
        return Err(CmdError::new(ErrCode::Internal, "disk space"));
    }
    let part = target.with_extension("part");
    let guard = TempFile(Some(part.clone()));
    receive(recv, &part, args.size, &args.sha256).await?;
    blocking(move || std::fs::rename(part, target)).await?;
    guard.keep();
    empty()
}

/// `soft.run`: puts a signed order into the queue.
pub fn run(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let doc = parse::<DocArgs>(args)?.doc;
    let room = crate::policy::room(app)?;
    let job = check_job(&doc, &room.org_pk, &app.agent_pk(), app.clock.now_ms())
        .map_err(|e| CmdError::new(ErrCode::Forbidden, e.code()))?;
    // The answer to the first one may have been lost.
    if let Some(known) = lock(&app.soft.jobs)
        .iter()
        .find(|j| j.job.job_id == job.job_id)
    {
        return data(&known.info());
    }
    check_ready(app)?;
    for step in &job.steps {
        if let Step::Install { sha256, ext, .. } = step {
            // Its content is compared with the hash before it runs.
            if !soft_file(app, sha256, *ext).exists() {
                return Err(CmdError::new(ErrCode::NotFound, "file"));
            }
        }
    }
    let (name, by) = (
        job.steps.last().map(|s| s.name().to_owned()),
        &ctx.holder_name,
    );
    let files: Vec<String> = job.steps.iter().filter_map(file_of).collect();
    let info = enqueue(app, doc, job, by, false)?;
    files.iter().for_each(|sha| app.soft.arrived(sha));
    log_admin(app, ctx, "soft_order", name.as_deref());
    data(&info)
}

/// `now`: also during a lesson.
pub(crate) fn enqueue(
    app: &App,
    doc: SignedDoc,
    job: SoftJob,
    by: &str,
    now: bool,
) -> Result<SoftJobInfo, CmdError> {
    let now_ms = app.clock.now_ms();
    let added = change(app, |jobs| {
        if jobs.iter().filter(|j| !j.state.is_over()).count() >= SOFT_JOBS_MAX {
            return None;
        }
        // An old order must not be repeated, so its number is kept while its time is accepted.
        let mut over = jobs.iter().filter(|j| j.state.is_over()).count();
        jobs.retain(|j| {
            let old = j.state.is_over() && now_ms - j.job.issued_ms > 2 * PERMIT_SKEW_MS;
            let gone = old && over >= SOFT_JOBS_MAX;
            over -= usize::from(gone);
            !gone
        });
        let job = Job {
            doc,
            job,
            by: by.to_owned(),
            done: 0,
            reboot: false,
            now,
            state: JobState::Queued,
        };
        let info = job.info();
        jobs.push(job);
        Some(info)
    });
    let added = added.map_err(CmdError::internal)?;
    app.soft.wake.notify_one();
    added.ok_or_else(|| CmdError::new(ErrCode::Busy, "too many orders"))
}

pub fn jobs(app: &App) -> SoftJobsData {
    let jobs = lock(&app.soft.jobs);
    let newest = jobs.iter().rev().take(SOFT_JOBS_MAX);
    SoftJobsData {
        jobs: newest.map(Job::info).collect(),
    }
}

pub fn cancel(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: SoftCancelArgs = parse(args)?;
    let result = change(app, |jobs| {
        let job = jobs.iter_mut().find(|j| j.job.job_id == args.job_id)?;
        let queued = job.state == JobState::Queued;
        if queued {
            job.state = JobState::Cancelled;
        }
        Some((queued, job.info().name))
    });
    let (cancelled, name) = result
        .map_err(CmdError::internal)?
        .ok_or_else(|| CmdError::new(ErrCode::NotFound, "no such order"))?;
    if !cancelled {
        return Err(CmdError::new(ErrCode::Conflict, "not waiting"));
    }
    log_admin(app, ctx, "soft_cancel", Some(&name));
    // Its files are not needed any more.
    app.soft.wake.notify_one();
    empty()
}

// ---- work ----

struct Work {
    job_id: Uuid,
    doc: SignedDoc,
    step: Step,
    by: String,
}

/// Takes the next step when nothing speaks against it. Under the lock of the lessons, so none
/// begins between the check and the mark.
fn begin(app: &App) -> Result<Option<Work>> {
    let mut inner = app.inner();
    let lesson = app.current_lesson(&mut inner).is_some();
    let exam = app.guard.layer().is_some_and(|l| l.layer.sticky);
    if app.in_maintenance() || app.update.is_due(lesson) || is_frozen(app) {
        return Ok(None);
    }
    let may = |job: &Job| job.state == JobState::Queued && (!lesson || (job.now && !exam));
    // Nothing is written when there is nothing to do.
    if !lock(&app.soft.jobs).iter().any(may) {
        return Ok(None);
    }
    let work = change(app, |jobs| {
        let job = jobs.iter_mut().find(|job| may(job))?;
        let step = job.job.steps.get(job.done)?.clone();
        job.state = JobState::Running;
        Some(Work {
            job_id: job.job.job_id,
            doc: job.doc.clone(),
            step,
            by: job.by.clone(),
        })
    })?;
    app.soft.busy.store(work.is_some(), Ordering::SeqCst);
    Ok(work)
}

fn finish(app: &App, work: &Work, state: JobState) {
    let (result, exit) = match &state {
        JobState::Failed { code, exit } => (code.as_str(), *exit),
        JobState::Reboot => ("reboot", None),
        _ => ("done", None),
    };
    let step = &work.step;
    let detail = json!({
        "action": step.action(), "name": step.name(), "version": step.version(),
        "result": result, "exit": exit, "by": work.by,
    });
    tracing::info!("program: {detail}");
    app.db.log_event("soft", None, Some(&detail));
    let stored = change(app, |jobs| {
        let job = jobs.iter_mut().find(|j| j.job.job_id == work.job_id);
        if let Some(job) = job {
            job.step_over(state);
        }
    });
    if let Err(e) = stored {
        // The next start of the agent looks at the list of programs instead.
        tracing::error!("{e:#}");
    }
    app.soft.busy.store(false, Ordering::SeqCst);
    // A new version of Linor may have waited.
    app.update.wake.notify_one();
    app.changed();
}

/// Steps that ran when the agent stopped. They are not repeated: the list of programs tells
/// whether they have done their work.
pub fn settle(app: &App) -> Result<()> {
    let running = |j: &Job| j.state == JobState::Running;
    if !lock(&app.soft.jobs).iter().any(running) {
        return Ok(());
    }
    let list = app.platform.installed_programs()?;
    change(app, |jobs| {
        for job in jobs.iter_mut().filter(|j| running(j)) {
            let good = match job.job.steps.get(job.done) {
                Some(Step::Install { name, version, .. }) => is_present(&list, name, version),
                Some(Step::Remove { key, name, .. }) => !is_listed(&list, key, name),
                None => false,
            };
            job.step_over(if good {
                JobState::Done
            } else {
                JobState::failed(FAIL_INTERRUPTED, None)
            });
        }
    })
}

fn is_listed(list: &[InstalledProgram], key: &str, name: &str) -> bool {
    list.iter().any(|p| p.key == key && p.name == name)
}

fn hash_file(path: &Path) -> Result<String> {
    let (mut file, mut hash) = (File::open(path)?, Sha256::new());
    let mut buf = vec![0; 1 << 20];
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hex::encode(hash.finalize())),
            n => hash.update(&buf[..n]),
        }
    }
}

/// The next attempt when Windows Installer is busy, or the result.
fn one_try(app: &App, step: &Step) -> Result<Outcome> {
    let over = |code: &str| Outcome::Over(JobState::failed(code, None));
    let platform = &app.platform;
    let times = &app.cfg.soft;
    let tmp = soft_dir(app).join("tmp");
    std::fs::create_dir_all(&tmp)?;
    match step {
        Step::Install {
            sha256, ext, args, ..
        } => {
            let file = soft_file(app, sha256, *ext);
            if hash_file(&file).ok().as_deref() != Some(sha256) {
                return Ok(over(FAIL_FILE));
            }
            let before = platform.installed_programs()?;
            let log = tmp.join(SOFT_LOG_FILE);
            let exit = platform.install_program(&file, *ext, args, &log, times)?;
            let after = platform.installed_programs()?;
            let outcome = match exit {
                Some(exit) => install_outcome(step, exit, &before, &after),
                None => over(FAIL_TIMEOUT),
            };
            if matches!(outcome, Outcome::Over(JobState::Failed { .. })) {
                keep_log(app, &log);
            }
            Ok(outcome)
        }
        Step::Remove { key, name, args } => {
            let (removal, exit) =
                match platform.remove_program(key, name, args.as_deref(), &tmp, times)? {
                    Removed::Missing => return Ok(over(FAIL_MISSING)),
                    Removed::Protected => return Ok(over(FAIL_PROTECTED)),
                    Removed::Manual => return Ok(over(FAIL_MANUAL)),
                    Removed::Ended { removal, exit } => (removal, exit),
                };
            let Some(exit) = exit else {
                return Ok(over(FAIL_TIMEOUT));
            };
            let start = Instant::now();
            loop {
                let there = is_listed(&platform.installed_programs()?, key, name);
                let outcome = remove_outcome(removal, exit, there);
                // The uninstaller may have left its work to a service.
                let wait = there && exit == 0 && start.elapsed() < times.remove_wait;
                if !wait {
                    return Ok(outcome);
                }
                std::thread::sleep(times.retry.min(Duration::from_secs(1)));
            }
        }
    }
}

/// The log of a failed installation, for `diag.get`. Windows writes it in UTF-16.
fn keep_log(app: &App, log: &Path) {
    let Ok(bytes) = std::fs::read(log) else {
        return;
    };
    let text = if bytes.starts_with(&[0xFF, 0xFE]) {
        let units = bytes[2..].as_chunks::<2>().0;
        let units: Vec<u16> = units.iter().map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let mut start = text.len().saturating_sub(LOG_BYTES);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let kept = app.cfg.data_dir.join(LOGS_DIR).join(SOFT_LOG_FILE);
    if let Err(e) = std::fs::write(&kept, &text[start..]) {
        tracing::error!("{}: {e}", kept.display());
    }
}

async fn run_step(app: &Arc<App>, work: &Work) -> JobState {
    let start = Instant::now();
    loop {
        let by_org = app
            .room()
            .is_some_and(|room| signed_by_org(&work.doc, work.doc.kind, &room.org_pk).is_ok());
        if !by_org {
            return JobState::failed(FAIL_KEY, None);
        }
        let (here, step) = (app.clone(), work.step.clone());
        let result = tokio::task::spawn_blocking(move || one_try(&here, &step)).await;
        match result.map_err(anyhow::Error::from).and_then(|r| r) {
            Ok(Outcome::Over(state)) => return state,
            // Another installation, for example an update of Windows.
            Ok(Outcome::Retry) if start.elapsed() < app.cfg.soft.step => {
                tokio::time::sleep(app.cfg.soft.retry).await;
            }
            Ok(Outcome::Retry) => return JobState::failed(FAIL_EXIT, Some(1618)),
            Err(e) => {
                tracing::error!("{} of {}: {e:#}", work.step.action(), work.step.name());
                return JobState::failed(FAIL_START, None);
            }
        }
    }
}

fn file_of(step: &Step) -> Option<String> {
    match step {
        Step::Install { sha256, .. } => Some(sha256.clone()),
        Step::Remove { .. } => None,
    }
}

/// Deletes the installers that no order needs any more. A file without any order waits a day: its
/// order is still on the way.
fn clean(app: &App) {
    // Not under the hand of an upload.
    let Ok(_gate) = app.soft.gate.try_lock() else {
        return;
    };
    let (mut needed, mut used) = (Vec::new(), Vec::new());
    for job in lock(&app.soft.jobs).iter() {
        let files = job.job.steps.iter().filter_map(file_of);
        if job.state.is_over() {
            used.extend(files);
        } else {
            needed.extend(files);
        }
    }
    let fresh = lock(&app.soft.fresh).clone();
    used.retain(|sha| !fresh.contains(sha));
    let keep = Duration::from_millis(SOFT_KEEP_MS.unsigned_abs());
    let files = std::fs::read_dir(soft_dir(app));
    for entry in files.into_iter().flatten().flatten() {
        let path = entry.path();
        let named = |list: &[String]| {
            let stem = path.file_stem().and_then(|s| s.to_str());
            stem.is_some_and(|stem| list.iter().any(|sha| sha == stem))
        };
        let young = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < keep));
        // The folder of the temporary files is empty between two steps.
        if path.is_file() && (named(&needed) || (young && !named(&used))) {
            continue;
        }
        let gone = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        match gone {
            Ok(()) => tracing::info!("{} deleted", path.display()),
            Err(e) => tracing::warn!("{}: {e}", path.display()),
        }
    }
}

async fn next(app: &Arc<App>) -> Option<Work> {
    let here = app.clone();
    match tokio::task::spawn_blocking(move || begin(&here)).await {
        Ok(Ok(work)) => return work,
        Ok(Err(e)) => tracing::error!("next order: {e:#}"),
        Err(e) => tracing::error!("next order: {e}"),
    }
    None
}

/// Carries the orders out, one step at a time.
pub async fn soft_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_millis(SOFT_TICK_MS));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut settled = false;
    loop {
        tokio::select! {
            _ = every.tick() => {}
            () = app.soft.wake.notified() => {}
        }
        if !settled {
            let here = app.clone();
            match tokio::task::spawn_blocking(move || settle(&here)).await {
                Ok(Ok(())) => settled = true,
                Ok(Err(e)) => tracing::error!("orders of the last start: {e:#}"),
                Err(e) => tracing::error!("orders of the last start: {e}"),
            }
        }
        while let Some(work) = if settled { next(&app).await } else { None } {
            app.changed();
            let state = run_step(&app, &work).await;
            let here = app.clone();
            let done = tokio::task::spawn_blocking(move || finish(&here, &work, state)).await;
            if let Err(e) = done {
                tracing::error!("end of an order: {e}");
            }
        }
        let here = app.clone();
        let _ = tokio::task::spawn_blocking(move || clean(&here)).await;
    }
}

/// Time limits; tests make them short.
#[derive(Debug, Clone, Copy)]
pub struct Times {
    /// One installer or uninstaller.
    pub step: Duration,
    /// What an uninstaller leaves to other processes.
    pub remove_wait: Duration,
    /// Between two attempts while Windows Installer is busy.
    pub retry: Duration,
}
