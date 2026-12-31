//! Programs that a student wants to install (Phase 12): the file comes from the student UI, the
//! administrator allows it, refuses it or gives a code for it.

use crate::app::{lock, App};
use crate::commands::{blocking, empty, log_admin, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::files::{Ask, FromUi, ToUi};
use crate::login::Refused;
use crate::soft::{check_ready, enqueue, jobs, soft_dir, soft_file};
use anyhow::Context;
use linor_core::consts::{DISK_MIN_FREE, FILE_WINDOW, INSTALLS_DIR, INSTALL_TRIES, SOFT_MAX_BYTES};
use linor_core::doc::SignedDoc;
use linor_core::files::valid_name;
use linor_core::installs::{
    check_grant, code_hash, FileInfo, InstallAnswer, InstallGrant, InstallRequest, InstallState,
    InstallStep, InstallsData,
};
use linor_core::pair::parse_code;
use linor_core::proto::{DocArgs, ErrCode, UiMsg};
use linor_core::soft::{detect, InstallerExt, InstallerKind, JobState, SoftJob, Step};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The marks of an installer are in its first part.
const HEAD_BYTES: u64 = 4 << 20;

/// Time limits; tests make them short.
#[derive(Debug, Clone, Copy)]
pub struct InstallTimes {
    pub request: Duration,
    pub code: Duration,
    /// Before the next request after a refusal.
    pub pause: Duration,
}

/// Only the hash of the code is known here.
#[derive(Clone)]
struct Code {
    sha256: String,
    until: Instant,
    tries: u32,
    doc: SignedDoc,
    args: String,
    by: String,
}

#[derive(Clone)]
struct Found {
    sha256: String,
    ext: InstallerExt,
    kind: InstallerKind,
    info: FileInfo,
    student: Option<String>,
    until: Instant,
    code: Option<Code>,
}

#[derive(Clone)]
enum Stage {
    /// The bytes are coming, or the file is looked at.
    Loading,
    Waiting(Box<Found>),
    /// `soft.rs` has it now.
    Installing,
}

#[derive(Clone)]
struct Request {
    id: Uuid,
    file: String,
    size: u64,
    stage: Stage,
}

#[derive(Default)]
struct State {
    /// One at a time.
    present: Option<Request>,
    pause: Option<Instant>,
}

/// Lives in the memory only: a code does not survive a new start of the agent.
#[derive(Default)]
pub struct Installs(Mutex<State>);

impl Installs {
    /// What an earlier start has left is forgotten.
    pub fn load(data_dir: &Path) -> Self {
        let _ = std::fs::remove_dir_all(data_dir.join(INSTALLS_DIR));
        Self::default()
    }

    /// Something waits for the administrator.
    pub fn is_waiting(&self) -> bool {
        let state = lock(&self.0);
        matches!(&state.present, Some(r) if matches!(r.stage, Stage::Waiting(_)))
    }
}

/// Nobody but SYSTEM and the administrators can open it, so it cannot be changed after it was
/// looked at.
fn request_file(app: &App) -> PathBuf {
    app.cfg.data_dir.join(INSTALLS_DIR).join("request.bin")
}

fn seconds(until: Instant) -> u32 {
    let left = until.saturating_duration_since(Instant::now());
    u32::try_from(left.as_millis().div_ceil(1000)).unwrap_or(u32::MAX)
}

impl Request {
    fn told(&self, step: InstallStep) -> InstallState {
        InstallState {
            step,
            file: self.file.clone(),
            size: self.size,
            left_s: 0,
            tries: 0,
            text: String::new(),
            exit: None,
        }
    }

    /// What the student sees; nothing while the file is on its way.
    fn state(&self) -> Option<InstallState> {
        let found = match &self.stage {
            Stage::Loading => return None,
            Stage::Installing => return Some(self.told(InstallStep::Installing)),
            Stage::Waiting(found) => found,
        };
        Some(match &found.code {
            Some(code) => InstallState {
                left_s: seconds(code.until),
                tries: code.tries,
                ..self.told(InstallStep::Code)
            },
            None => InstallState {
                left_s: seconds(found.until),
                ..self.told(InstallStep::Waiting)
            },
        })
    }
}

fn is_exam(app: &App) -> bool {
    app.guard.layer().is_some_and(|l| l.layer.sticky)
}

/// The policy sends the wishes of the students to the administrator.
pub(crate) fn is_on(app: &App) -> bool {
    let policy = app.guard.policy();
    policy.is_some_and(|p| p.base.settings.windows.installs_locked)
}

fn may_ask(app: &App) -> Result<(), Refused> {
    if !is_on(app) {
        return Err("off".into());
    }
    if let Err(e) = check_ready(app) {
        let code = if e.msg == "frozen" {
            "frozen"
        } else {
            "no_recovery"
        };
        return Err(code.into());
    }
    if is_exam(app) {
        return Err("exam".into());
    }
    Ok(())
}

fn tell(app: &App, state: InstallState) {
    app.ui.send(UiMsg::InstallState(state));
}

/// For a student UI that has just come.
pub(crate) fn resend(app: &App) {
    let state = lock(&app.installs.0)
        .present
        .as_ref()
        .and_then(Request::state);
    if let Some(state) = state {
        tell(app, state);
    }
}

/// Ends the request, unless it is another one by now. The file is of no use then.
fn end(app: &App, id: Uuid, pause: bool) -> Option<Request> {
    let mut state = lock(&app.installs.0);
    let request = state.present.take_if(|r| r.id == id)?;
    if pause {
        state.pause = Some(Instant::now() + app.cfg.installs.pause);
    }
    // Under the lock: the file of the next request has the same name.
    let _ = std::fs::remove_file(request_file(app));
    drop(state);
    app.changed();
    Some(request)
}

// ---- the student ----

/// `install.ask`: takes the file and answers with `re`.
pub(crate) async fn ask(app: Arc<App>, mut ask: Ask, name: String, size: u64) {
    let result = take(&app, &mut ask, name, size).await;
    let refused = result.err();
    let answer = UiMsg::Re {
        rid: ask.rid,
        ok: refused.is_none(),
        msg: refused.map_or("", |r| r.code).into(),
        count: refused.map_or(0, |r| r.wait_s),
        skipped: 0,
    };
    let _ = ask.send(ToUi::Msg(answer)).await;
    if refused.is_none() {
        resend(&app);
    }
}

/// Frees the place when the file does not come.
struct Place<'a>(&'a App, Uuid);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let loading = |r: &Request| r.id == self.1 && matches!(r.stage, Stage::Loading);
        if lock(&self.0.installs.0)
            .present
            .as_ref()
            .is_some_and(loading)
        {
            end(self.0, self.1, false);
        }
    }
}

fn is_present(app: &App, id: Uuid) -> bool {
    lock(&app.installs.0)
        .present
        .as_ref()
        .is_some_and(|r| r.id == id)
}

async fn take(app: &Arc<App>, ask: &mut Ask, name: String, size: u64) -> Result<(), Refused> {
    may_ask(app)?;
    if !valid_name(&name) {
        return Err("name".into());
    }
    if size == 0 {
        return Err("type".into());
    }
    if size > SOFT_MAX_BYTES {
        return Err("too_large".into());
    }
    let id = Uuid::new_v4();
    {
        let mut state = lock(&app.installs.0);
        if let Some(until) = state.pause.filter(|until| *until > Instant::now()) {
            return Err(Refused {
                code: "pause",
                wait_s: seconds(until),
            });
        }
        if state.present.is_some() {
            return Err("busy".into());
        }
        state.present = Some(Request {
            id,
            file: name.clone(),
            size,
            stage: Stage::Loading,
        });
    }
    let _place = Place(app, id);
    let sha256 = receive(app, ask, id, size).await?;
    let here = app.clone();
    let look = tokio::task::spawn_blocking(move || look(&here));
    let (kind, info) = look.await.ok().flatten().ok_or("type")?;
    let student = app.inner().login.student().map(|s| s.name);
    let detail = json!({
        "name": name, "sha256": sha256, "signer": info.signer, "student": student,
    });
    {
        let mut state = lock(&app.installs.0);
        let request = state.present.as_mut().filter(|r| r.id == id);
        request.ok_or("cancelled")?.stage = Stage::Waiting(Box::new(Found {
            sha256,
            ext: if kind == InstallerKind::Msi {
                InstallerExt::Msi
            } else {
                InstallerExt::Exe
            },
            kind,
            info,
            student,
            until: Instant::now() + app.cfg.installs.request,
            code: None,
        }));
    }
    app.db.log_event("install_ask", None, Some(&detail));
    app.changed();
    Ok(())
}

/// Stores the bytes and returns their hash.
async fn receive(app: &Arc<App>, ask: &mut Ask, id: Uuid, size: u64) -> Result<String, Refused> {
    let (platform, dir) = (app.platform.clone(), app.cfg.data_dir.clone());
    let free = blocking(move || platform.free_space(&dir)).await;
    if free.map_err(|_| "disk")? <= size.saturating_mul(3).max(size + DISK_MIN_FREE) {
        return Err("disk".into());
    }
    let path = request_file(app);
    let create = blocking(move || {
        std::fs::create_dir_all(path.parent().context("folder")?)?;
        anyhow::Ok(File::create(path)?)
    });
    let mut state = (create.await.map_err(|_| "disk")?, Sha256::new());
    let next = || ToUi::Msg(UiMsg::FileNext { rid: ask.rid });
    for _ in 0..FILE_WINDOW {
        ask.send(next()).await.map_err(|_| "lost")?;
    }
    let mut left = size;
    while left > 0 {
        let Ok(FromUi::Bytes(bytes)) = ask.next().await else {
            return Err("lost".into());
        };
        if !is_present(app, id) {
            return Err("cancelled".into());
        }
        let rest = left.checked_sub(bytes.len() as u64);
        left = rest.filter(|_| !bytes.is_empty()).ok_or("lost")?;
        let write = blocking(move || {
            state.0.write_all(&bytes)?;
            state.1.update(&bytes);
            Ok::<_, std::io::Error>(state)
        });
        state = write.await.map_err(|_| "disk")?;
        let next = ToUi::Msg(UiMsg::FileNext { rid: ask.rid });
        ask.send(next).await.map_err(|_| "lost")?;
    }
    let (file, hash) = state;
    blocking(move || file.sync_all())
        .await
        .map_err(|_| "disk")?;
    Ok(hex::encode(hash.finalize()))
}

/// What the stored copy is; `None`: no installer.
fn look(app: &App) -> Option<(InstallerKind, FileInfo)> {
    let path = request_file(app);
    let mut head = Vec::new();
    let file = File::open(&path).ok()?;
    file.take(HEAD_BYTES).read_to_end(&mut head).ok()?;
    let kind = detect(&head);
    if kind != InstallerKind::Msi && !head.starts_with(b"MZ") {
        return None;
    }
    // Without a description the file counts as unsigned.
    let info = app.platform.describe_installer(&path, kind);
    let info = info.unwrap_or_else(|e| {
        tracing::warn!("description of an installer: {e:#}");
        FileInfo::default()
    });
    Some((kind, info))
}

/// `install.code`. In `wait_s` of a wrong one are the attempts that are left.
pub(crate) fn code(app: &App, text: &str) -> Result<(), Refused> {
    let code = parse_code(text).ok_or("bad_code")?;
    may_ask(app)?;
    let (id, tries, file) = {
        let mut state = lock(&app.installs.0);
        let request = state.present.as_mut().ok_or("no_code")?;
        let Stage::Waiting(found) = &mut request.stage else {
            return Err("no_code".into());
        };
        // Two attempts may come at the same time: the last wrong one ends the request a little later.
        let given = found.code.as_mut();
        let given = given.filter(|c| c.until > Instant::now() && c.tries > 0);
        let given = given.ok_or("no_code")?;
        if given.sha256 == code_hash(request.id, &code) {
            let (given, old) = (given.clone(), request.clone());
            // Under the lock, so a second attempt at the same time finds nothing.
            request.stage = Stage::Installing;
            drop(state);
            return start(app, old, given.doc, given.args, &given.by).map_err(|e| {
                tracing::error!("installation with a code: {}", e.msg);
                "start".into()
            });
        }
        given.tries -= 1;
        (request.id, given.tries, request.file.clone())
    };
    let detail = json!({ "name": file });
    app.db.log_event("install_code_wrong", None, Some(&detail));
    if tries == 0 {
        if let Some(request) = end(app, id, true) {
            tell(
                app,
                InstallState {
                    left_s: seconds(Instant::now() + app.cfg.installs.pause),
                    ..request.told(InstallStep::Tries)
                },
            );
        }
    }
    Err(Refused {
        code: "wrong_code",
        wait_s: tries,
    })
}

/// `install.cancel`: the student does not want it any more.
pub(crate) fn cancel(app: &App) {
    let open = |r: &Request| !matches!(r.stage, Stage::Installing);
    let id = lock(&app.installs.0)
        .present
        .as_ref()
        .filter(|r| open(r))
        .map(|r| r.id);
    if let Some(request) = id.and_then(|id| end(app, id, false)) {
        tell(app, request.told(InstallStep::Cancelled));
    }
}

// ---- the administrator ----

/// `installs.get`.
pub fn get(app: &App) -> InstallsData {
    InstallsData {
        request: waiting(app),
    }
}

fn waiting(app: &App) -> Option<InstallRequest> {
    let state = lock(&app.installs.0);
    let request = state.present.as_ref()?;
    let Stage::Waiting(found) = &request.stage else {
        return None;
    };
    Some(InstallRequest {
        request_id: request.id,
        file: request.file.clone(),
        size: request.size,
        sha256: found.sha256.clone(),
        ext: found.ext,
        kind: found.kind,
        info: found.info.clone(),
        student: found.student.clone(),
        left_s: seconds(found.until),
        code: found.code.is_some(),
    })
}

/// `installs.answer`: only the organization key itself can say yes.
pub fn answer(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let doc = parse::<DocArgs>(args)?.doc;
    let room = crate::policy::room(app)?;
    let grant = check_grant(&doc, &room.org_pk, &app.agent_pk(), app.clock.now_ms())
        .map_err(|e| CmdError::new(ErrCode::Forbidden, e.code()))?;
    let refuse = matches!(grant.answer, InstallAnswer::Refuse { .. });
    if !refuse {
        check_ready(app)?;
        if is_exam(app) {
            return Err(CmdError::new(ErrCode::Conflict, "exam"));
        }
    }
    let request = settle(app, ctx, doc, grant)?;
    let kind = if refuse {
        "install_refuse"
    } else {
        "install_allow"
    };
    log_admin(app, ctx, kind, Some(&request.file));
    empty()
}

fn settle(
    app: &App,
    ctx: &ConnCtx,
    doc: SignedDoc,
    grant: InstallGrant,
) -> Result<Request, CmdError> {
    let gone = || CmdError::new(ErrCode::NotFound, "no such request");
    let mut state = lock(&app.installs.0);
    let request = state.present.as_mut().filter(|r| r.id == grant.request_id);
    let request = request.ok_or_else(gone)?;
    let old = request.clone();
    let Stage::Waiting(found) = &mut request.stage else {
        return Err(gone());
    };
    if found.sha256 != grant.sha256 {
        return Err(gone());
    }
    let refuse = matches!(grant.answer, InstallAnswer::Refuse { .. });
    if !refuse && found.kind == InstallerKind::Unknown && grant.args.trim().is_empty() {
        // It would wait for somebody behind a window that nobody sees.
        return Err(CmdError::new(ErrCode::BadRequest, "args"));
    }
    match grant.answer {
        InstallAnswer::Allow => {
            request.stage = Stage::Installing;
            drop(state);
            start(app, old.clone(), doc, grant.args, &ctx.holder_name)?;
        }
        InstallAnswer::Refuse { reason } => {
            drop(state);
            end(app, grant.request_id, true).ok_or_else(gone)?;
            tell(
                app,
                InstallState {
                    text: reason,
                    left_s: seconds(Instant::now() + app.cfg.installs.pause),
                    ..old.told(InstallStep::Refused)
                },
            );
        }
        InstallAnswer::Code { sha256 } => {
            found.code = Some(Code {
                sha256,
                until: Instant::now() + app.cfg.installs.code,
                tries: INSTALL_TRIES,
                doc,
                args: grant.args,
                by: ctx.holder_name.clone(),
            });
            drop(state);
            resend(app);
            app.changed();
        }
    }
    Ok(old)
}

/// Gives the file to the orders. `old`: the request as it was, for a failure.
fn start(app: &App, old: Request, doc: SignedDoc, args: String, by: &str) -> Result<(), CmdError> {
    let done = hand_over(app, &old, doc, args, by);
    if done.is_err() {
        let mut state = lock(&app.installs.0);
        if let Some(request) = state.present.as_mut().filter(|r| r.id == old.id) {
            *request = old;
        }
    }
    resend(app);
    app.changed();
    done
}

fn hand_over(
    app: &App,
    request: &Request,
    doc: SignedDoc,
    args: String,
    by: &str,
) -> Result<(), CmdError> {
    let Stage::Waiting(found) = &request.stage else {
        return Err(CmdError::internal("no file"));
    };
    let target = soft_file(app, &found.sha256, found.ext);
    // The orders must not delete it before they know it.
    app.soft.expect(&found.sha256);
    std::fs::create_dir_all(soft_dir(app)).map_err(CmdError::internal)?;
    let from = request_file(app);
    std::fs::rename(&from, &target).map_err(CmdError::internal)?;
    let job = SoftJob {
        // Used once, like the request.
        job_id: request.id,
        issued_ms: app.clock.now_ms(),
        targets: vec![app.agent_pk()],
        steps: vec![Step::Install {
            sha256: found.sha256.clone(),
            ext: found.ext,
            kind: found.kind,
            args,
            name: found
                .info
                .name
                .clone()
                .unwrap_or_else(|| request.file.clone()),
            version: found.info.version.clone().unwrap_or_default(),
            ok_codes: Vec::new(),
        }],
    };
    if let Err(e) = enqueue(app, doc, job, by, true) {
        let _ = std::fs::rename(&target, &from);
        return Err(e);
    }
    app.soft.arrived(&found.sha256);
    Ok(())
}

// ---- time ----

/// Called once a second.
pub(crate) fn tick(app: &App) {
    let Some(request) = lock(&app.installs.0).present.clone() else {
        return;
    };
    match &request.stage {
        Stage::Loading => {}
        Stage::Waiting(found) => {
            let now = Instant::now();
            let code = found.code.as_ref().map(|c| c.until);
            let on = is_on(app);
            if !on || code.unwrap_or(found.until).max(found.until) <= now {
                let step = if on {
                    InstallStep::Expired
                } else {
                    InstallStep::Cancelled
                };
                if end(app, request.id, false).is_some() {
                    tell(app, request.told(step));
                }
            } else if code.is_some_and(|until| until <= now) {
                if let Some(Request {
                    stage: Stage::Waiting(found),
                    ..
                }) = &mut lock(&app.installs.0).present
                {
                    // Another one may have come meanwhile.
                    found.code.take_if(|c| c.until <= now);
                }
                resend(app);
            }
        }
        Stage::Installing => {
            let job = jobs(app).jobs.into_iter().find(|j| j.job_id == request.id);
            let mut state = request.told(InstallStep::Done);
            match job.map(|j| (j.state, j.name)) {
                Some((JobState::Queued | JobState::Running, _)) => return,
                Some((JobState::Done, name)) => state.text = name,
                Some((JobState::Reboot, name)) => {
                    state.step = InstallStep::Reboot;
                    state.text = name;
                }
                Some((JobState::Failed { code, exit }, _)) => {
                    state.step = InstallStep::Failed;
                    (state.text, state.exit) = (code, exit);
                }
                Some((JobState::Cancelled, _)) | None => state.step = InstallStep::Cancelled,
            }
            if end(app, request.id, false).is_some() {
                tell(app, state);
            }
        }
    }
}
