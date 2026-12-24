//! The lesson and the actions on computers (1.9.6–1.9.10).

use crate::app::App;
use crate::db::last_class_key;
use crate::engine::{DesiredState, Lesson, LinkLayer, State, MAINTENANCE};
use crate::error::{AppError, Result};
use crate::known;
use crate::layer;
use crate::org::admin_sign;
use crate::screens::lock;
use linor_core::crypto::Pk;
use linor_core::doc::{DocKind, SignedDoc, TakeoverDoc};
use linor_core::policy::base::LoginMode;
use linor_core::proto::{
    AppCloseArgs, AppRunArgs, ErrCode, LessonClaimArgs, LessonIdArgs, LessonState, LockSetArgs,
    MsgShowArgs, PowerAction, PowerArgs, SiteOpenArgs, SoundMuteArgs, StudentAssignArgs,
};
use linor_core::time::now_ms;
use linor_net::rpc::{RpcClient, RpcError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The end of a lesson does not wait long for a computer that just disappeared.
const RELEASE_TIMEOUT: Duration = Duration::from_secs(3);

pub enum Claimed {
    Yes,
    Busy(LessonState),
}

/// `order` takes the computer from another teacher (8.3).
pub async fn claim(
    rpc: &RpcClient,
    lesson_id: Uuid,
    class: Option<&str>,
    order: Option<&SignedDoc>,
) -> std::result::Result<Claimed, RpcError> {
    let args = LessonClaimArgs {
        lesson_id,
        // The computer takes the name from the permit.
        owner_name: String::new(),
        force: order.is_some(),
        order: order.cloned(),
        class: class.map(Into::into),
    };
    match rpc.call::<Value>("lesson.claim", &args).await {
        Ok(_) => Ok(Claimed::Yes),
        Err(RpcError::Remote {
            code: ErrCode::Busy,
            extra,
            ..
        }) => Ok(Claimed::Busy(LessonState {
            // Only the name matters here; the next status poll brings the rest.
            lesson_id: Uuid::nil(),
            owner_pk: Pk::from_bytes(&[0; 32]),
            owner_name: extra
                .get("owner_name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            until_ms: extra.get("until_ms").and_then(Value::as_i64).unwrap_or(0),
        })),
        Err(e) => Err(e),
    }
}

pub async fn release(rpc: &RpcClient, lesson_id: Uuid) {
    let rpc = rpc.clone().with_timeout(RELEASE_TIMEOUT);
    let result: std::result::Result<Value, _> = rpc
        .call("lesson.release", &LessonIdArgs { lesson_id })
        .await;
    if let Err(e) = result {
        tracing::info!("release: {e}");
    }
}

async fn release_all(rpcs: Vec<RpcClient>, lesson_id: Uuid) {
    futures_util::future::join_all(rpcs.iter().map(|rpc| release(rpc, lesson_id))).await;
}

/// Sends the lock state to one computer. The caller holds `lock_gate` of the link.
async fn send_lock(app: &App, pk: &Pk, rpc: &RpcClient, args: &LockSetArgs) -> Result<()> {
    rpc.call::<Value>("lock.set", args).await?;
    if let Some(link) = app.engine.state().links.get_mut(pk) {
        link.locked = args.on;
    }
    Ok(())
}

/// Held while the state of one computer is sent.
pub fn lock_gate(app: &App, pk: &Pk) -> Result<Arc<tokio::sync::Mutex<()>>> {
    let state = app.engine.state();
    let gate = state.links.get(pk).map(|l| l.lock_gate.clone());
    gate.ok_or_else(|| AppError::new("offline"))
}

/// Brings one computer to the desired state of the lesson (`resync`). Sent also when nothing
/// is wanted: the computer may still be locked or have an old layer. The caller holds
/// `lock_gate` of the link, so a later change of the state is sent after this one.
pub async fn apply_desired(app: &App, pk: &Pk, rpc: &RpcClient, lesson_id: Uuid) -> Result<()> {
    apply_lock(app, pk, rpc, lesson_id).await?;
    match apply_mute(app, pk, rpc, lesson_id).await {
        // An older program on the computer does not have the command.
        Err(e) if !e.is_network() => tracing::info!(agent = %pk, "sound.mute: {e}"),
        result => result?,
    }
    match layer::apply(app, pk, rpc, lesson_id).await {
        // A refused layer does not end the connection; the panel shows it.
        Err(e) if !e.is_network() => {
            tracing::info!(agent = %pk, "layer: {e}");
            Ok(())
        }
        result => result,
    }
}

/// The lock part of the desired state.
async fn apply_lock(app: &App, pk: &Pk, rpc: &RpcClient, lesson_id: Uuid) -> Result<()> {
    let want = {
        let state = app.engine.state();
        let lesson = state.lesson.as_ref();
        lesson
            .filter(|l| l.lesson_id == lesson_id)
            .map(|l| l.desired.clone())
    };
    match want {
        Some(want) => send_lock(app, pk, rpc, &want.lock_args(pk)).await,
        None => Ok(()),
    }
}

/// The sound part of the desired state.
async fn apply_mute(app: &App, pk: &Pk, rpc: &RpcClient, lesson_id: Uuid) -> Result<()> {
    let want = {
        let state = app.engine.state();
        let lesson = state.lesson.as_ref();
        lesson
            .filter(|l| l.lesson_id == lesson_id)
            .map(|l| l.desired.muted(pk))
    };
    match want {
        Some(on) => {
            rpc.call::<Value>("sound.mute", &SoundMuteArgs { on })
                .await?
        }
        None => return Ok(()),
    };
    Ok(())
}

/// Claims a computer and opens its screen, which an interrupted lesson may have left locked.
async fn claim_fresh(
    rpc: &RpcClient,
    lesson_id: Uuid,
    class: Option<&str>,
    order: Option<&SignedDoc>,
) -> std::result::Result<Claimed, RpcError> {
    let claimed = claim(rpc, lesson_id, class, order).await?;
    if matches!(claimed, Claimed::Yes) {
        let args = LockSetArgs {
            on: false,
            text: String::new(),
        };
        if let Err(e) = rpc.call::<Value>("lock.set", &args).await {
            release(rpc, lesson_id).await;
            return Err(e);
        }
    }
    Ok(claimed)
}

/// What happens with the computers that are in the lesson of another teacher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Busy {
    /// The lesson does not start.
    Refuse,
    /// The lesson starts without them.
    Skip,
    /// An administrator takes them; those that do not agree are skipped.
    Force,
}

pub async fn start(app: &App, room_id: Uuid, class: Option<String>) -> Result<()> {
    begin(app, room_id, class, Busy::Refuse).await
}

/// Starts a lesson in a room that another teacher keeps busy (8.3.1).
pub async fn force(app: &App, room_id: Uuid, class: Option<String>) -> Result<()> {
    let owner = {
        let state = app.engine.state();
        let mut busy = state.links.values().filter_map(|l| l.busy.as_ref());
        busy.next().map(|l| l.owner_name.clone())
    };
    begin(app, room_id, class, Busy::Force).await?;
    app.db
        .audit("lesson_force", Some(&room_id.to_string()), owner.as_deref())
}

pub async fn begin(app: &App, room_id: Uuid, class: Option<String>, mode: Busy) -> Result<()> {
    let _gate = app.engine.lesson_gate.lock().await;
    let targets: Vec<(Pk, RpcClient)> = {
        let state = app.engine.state();
        if state.lesson.is_some() {
            return Err(AppError::new("lesson_active"));
        }
        if state.selected != Some(room_id) {
            return Err(AppError::new("not_found"));
        }
        let links = state.links.iter();
        links
            .filter_map(|(pk, l)| Some((pk.clone(), l.rpc.clone()?)))
            .collect()
    };
    if targets.is_empty() {
        return Err(AppError::new("no_agents"));
    }
    if let Some(class) = &class {
        // The list on the screen may be older than the last change.
        let mut students = app.db.students()?.into_iter();
        if !students.any(|s| s.active && s.class == *class) {
            return Err(AppError::new("not_found"));
        }
    }
    let lesson_id = Uuid::new_v4();
    let order = if mode == Busy::Force {
        app.admin.touch()?;
        let order = TakeoverDoc {
            lesson_id,
            teacher_pk: app.teacher.public(),
            issued_ms: now_ms(),
        };
        Some(admin_sign(app, DocKind::Takeover, &order)?)
    } else {
        None
    };
    let seats = seats_of(app, room_id, class.as_deref())?;
    let last = class.as_deref().unwrap_or("");
    app.db.set_meta(&last_class_key(room_id), last)?;
    let calls = targets
        .iter()
        .map(|(_, rpc)| claim_fresh(rpc, lesson_id, class.as_deref(), order.as_ref()));
    let claims = futures_util::future::join_all(calls).await;
    let (mut taken, mut busy, mut failed) = (Vec::new(), Vec::new(), None);
    let mut waiting = Vec::new();
    for ((pk, rpc), result) in targets.into_iter().zip(claims) {
        match result {
            Ok(Claimed::Yes) => taken.push((pk, rpc)),
            // Lasts for hours, so the others begin without it. It joins when it is ready.
            Ok(Claimed::Busy(foreign))
                if foreign.owner_name == MAINTENANCE || mode != Busy::Refuse =>
            {
                waiting.push((pk, foreign));
            }
            Ok(Claimed::Busy(foreign)) => busy.push((pk, foreign.owner_name)),
            // The connection task finds the reason and tries again.
            Err(e) => failed = Some(e),
        }
    }
    let rpcs = |taken: Vec<(Pk, RpcClient)>| taken.into_iter().map(|(_, rpc)| rpc).collect();
    if let Some((_, owner)) = busy.first() {
        release_all(rpcs(taken), lesson_id).await;
        return Err(AppError::new("busy").with("owner_name", owner.as_str()));
    }
    if taken.is_empty() {
        if let Some((_, foreign)) = waiting.pop() {
            return Err(AppError::new("busy").with("owner_name", foreign.owner_name));
        }
        return Err(failed.map_or_else(|| AppError::new("no_agents"), AppError::from));
    }
    let started_ms = now_ms();
    if let Err(e) = app
        .db
        .lesson_started(lesson_id, room_id, class.as_deref(), started_ms)
    {
        release_all(rpcs(taken), lesson_id).await;
        return Err(e);
    }
    let mut state = app.engine.state();
    state.lesson = Some(Lesson {
        lesson_id,
        started_ms,
        desired: DesiredState {
            thumbs: true,
            class,
            seats,
            ..DesiredState::default()
        },
        requests: VecDeque::new(),
        present: HashSet::new(),
        joined: taken.iter().map(|(pk, _)| pk.clone()).collect(),
    });
    for (pk, _) in taken {
        if let Some(link) = state.links.get_mut(&pk).filter(|l| l.rpc.is_some()) {
            link.claimed = Some((lesson_id, Instant::now()));
            link.busy = None;
            link.locked = false;
        }
    }
    for (pk, foreign) in waiting {
        if let Some(link) = state.links.get_mut(&pk) {
            link.refused_lesson(foreign);
        }
    }
    // Computers that connected meanwhile join by themselves.
    for link in state.links.values() {
        link.wake.notify_one();
    }
    drop(state);
    app.engine.changed.send_replace(());
    Ok(())
}

pub async fn end(app: &App) -> Result<()> {
    finish(app, None).await
}

/// An administrator took the room: what is left of the lesson ends here (8.3.2).
pub async fn taken_over(app: &App, lesson_id: Uuid, owner: String) {
    match finish(app, Some(lesson_id)).await {
        Ok(()) => *lock(&app.engine.taken_over) = Some(owner),
        // Another computer told it first.
        Err(e) if e.code == "no_lesson" => {}
        Err(e) => tracing::error!("lesson: {e}"),
    }
}

/// `only`: not a later lesson.
async fn finish(app: &App, only: Option<Uuid>) -> Result<()> {
    let _gate = app.engine.lesson_gate.lock().await;
    let (lesson_id, rpcs) = {
        let mut state = app.engine.state();
        let wanted = |l: &mut Lesson| only.is_none_or(|id| l.lesson_id == id);
        let Some(lesson) = state.lesson.take_if(wanted) else {
            return Err(AppError::new("no_lesson"));
        };
        let mut rpcs = Vec::new();
        for link in state.links.values_mut() {
            if link.claimed.take().is_some() {
                link.locked = false;
                link.layer = LinkLayer::default();
                rpcs.extend(link.rpc.clone());
            }
        }
        app.demo.end();
        (lesson.lesson_id, rpcs)
    };
    app.screens.clear();
    app.engine.changed.send_replace(());
    release_all(rpcs, lesson_id).await;
    let mut state = app.engine.state();
    if state.reopen {
        state.drop_links();
    }
    drop(state);
    app.db.lesson_ended(lesson_id, now_ms())
}

// ---- the student at a computer (7.3) ----

/// Who is assigned by itself: the seats of the class, when the room works with seats.
fn seats_of(app: &App, room_id: Uuid, class: Option<&str>) -> Result<BTreeMap<Pk, Uuid>> {
    let mode = known::policy(app, room_id)?.map(|p| p.settings.login.mode);
    match class {
        Some(class) if mode == Some(LoginMode::Seat) => {
            Ok(app.db.seats()?.remove(class).unwrap_or_default())
        }
        _ => Ok(BTreeMap::new()),
    }
}

/// Tells one computer of the lesson its student, once.
pub async fn assign_seat(app: &App, pk: &Pk, rpc: &RpcClient, lesson_id: Uuid) -> Result<()> {
    let seat = |take: bool| {
        let mut state = app.engine.state();
        let lesson = state.lesson.as_mut().filter(|l| l.lesson_id == lesson_id)?;
        let seats = &mut lesson.desired.seats;
        if take {
            seats.remove(pk)
        } else {
            seats.get(pk).copied()
        }
    };
    let Some(student_id) = seat(false) else {
        return Ok(());
    };
    let args = StudentAssignArgs { student_id };
    match rpc.call::<Value>("student.assign", &args).await {
        Ok(_) => {}
        // For example, the roster there does not have the student yet.
        Err(RpcError::Remote { code, .. }) => {
            tracing::info!(agent = %pk, code = code.as_str(), "student.assign");
        }
        Err(e) => return Err(e.into()),
    }
    seat(true);
    Ok(())
}

pub async fn student_assign(app: &App, pk: &Pk, student_id: Uuid) -> Result<Vec<ActionResult>> {
    if let Some(lesson) = &mut app.engine.state().lesson {
        // The choice of the teacher is newer than the seat.
        lesson.desired.seats.remove(pk);
    }
    let targets = Targets::Some(vec![pk.clone()]);
    send(
        app,
        &targets,
        "student.assign",
        &StudentAssignArgs { student_id },
    )
    .await
}

pub async fn student_logout(app: &App, targets: &Targets) -> Result<Vec<ActionResult>> {
    send(app, targets, "student.logout", &json!({})).await
}

/// `"all"` or a list of computers.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Targets {
    All(AllWord),
    Some(Vec<Pk>),
}

impl Targets {
    /// The chosen computers have gone: this must not become the whole room.
    pub fn check(&self) -> Result<()> {
        match self {
            Self::Some(pks) if pks.is_empty() => Err(AppError::new("no_targets")),
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AllWord {
    All,
}

/// Result for one computer; `error` is empty on success.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActionResult {
    pub agent_pk: Pk,
    pub error: Option<String>,
}

/// Connection to a computer that takes commands of this lesson.
fn commanded(state: &State, pk: &Pk) -> std::result::Result<RpcClient, &'static str> {
    let link = state.links.get(pk).ok_or("offline")?;
    let rpc = link.rpc.clone().ok_or("offline")?;
    match (&link.claimed, &link.busy) {
        (Some(_), _) => Ok(rpc),
        (None, Some(_)) => Err("busy"),
        (None, None) => Err("not_owner"),
    }
}

pub fn rpc_of(app: &App, pk: &Pk) -> Result<RpcClient> {
    let state = app.engine.state();
    if state.lesson.is_none() {
        return Err(AppError::new("no_lesson"));
    }
    commanded(&state, pk).map_err(AppError::new)
}

/// Runs one action for every target in parallel.
pub async fn each<F: Future<Output = Result<()>>>(
    app: &App,
    targets: &Targets,
    action: impl Fn(Pk, RpcClient) -> F,
) -> Result<Vec<ActionResult>> {
    let results = each_value(app, targets, action).await?;
    let results = results.into_iter().map(|(agent_pk, result)| ActionResult {
        agent_pk,
        error: result.err().map(|e| e.code),
    });
    Ok(results.collect())
}

/// The same for actions that bring something back.
pub async fn each_value<T, F: Future<Output = Result<T>>>(
    app: &App,
    targets: &Targets,
    action: impl Fn(Pk, RpcClient) -> F,
) -> Result<Vec<(Pk, Result<T>)>> {
    let list: Vec<(Pk, std::result::Result<RpcClient, &str>)> = {
        let state = app.engine.state();
        if state.lesson.is_none() {
            return Err(AppError::new("no_lesson"));
        }
        targets.check()?;
        let find = |pk: &Pk| commanded(&state, pk);
        match targets {
            Targets::Some(pks) => pks.iter().map(|pk| (pk.clone(), find(pk))).collect(),
            // Only the computers of the lesson; the others are not a failure.
            Targets::All(_) => {
                let owned = state.links.iter().filter(|(_, l)| l.claimed.is_some());
                owned.map(|(pk, _)| (pk.clone(), find(pk))).collect()
            }
        }
    };
    let action = &action;
    let calls = list.into_iter().map(|(agent_pk, rpc)| async move {
        let result = match rpc {
            Ok(rpc) => action(agent_pk.clone(), rpc).await,
            Err(code) => Err(AppError::new(code)),
        };
        (agent_pk, result)
    });
    Ok(futures_util::future::join_all(calls).await)
}

/// Sends one command to every target.
async fn send(
    app: &App,
    targets: &Targets,
    op: &str,
    args: &impl Serialize,
) -> Result<Vec<ActionResult>> {
    each(app, targets, |_, rpc| async move {
        rpc.call::<Value>(op, args).await?;
        Ok(())
    })
    .await
}

pub fn checked(result: std::result::Result<(), &'static str>) -> Result<()> {
    result.map_err(|e| {
        tracing::info!("arguments: {e}");
        AppError::new("bad_request")
    })
}

pub async fn lock_set(
    app: &App,
    targets: &Targets,
    on: bool,
    text: String,
) -> Result<Vec<ActionResult>> {
    let args = LockSetArgs { on, text };
    checked(args.check())?;
    let lesson_id = {
        let mut state = app.engine.state();
        let Some(lesson) = &mut state.lesson else {
            return Err(AppError::new("no_lesson"));
        };
        let desired = &mut lesson.desired;
        if let Targets::Some(pks) = targets {
            let own = pks.iter().map(|pk| (pk.clone(), args.clone()));
            desired.own_lock.extend(own);
        } else {
            desired.own_lock.clear();
            desired.locked = on;
            desired.lock_text = if on { args.text } else { String::new() };
        }
        lesson.lesson_id
    };
    each(app, targets, |pk, rpc| async move {
        let gate = lock_gate(app, &pk)?;
        let _sending = gate.lock().await;
        // The newest state, also when another command overtook this one.
        apply_lock(app, &pk, &rpc, lesson_id).await
    })
    .await
}

/// Like the lock: it also holds for computers that join later or come back.
pub async fn sound_mute(app: &App, targets: &Targets, on: bool) -> Result<Vec<ActionResult>> {
    let lesson_id = {
        let mut state = app.engine.state();
        let Some(lesson) = &mut state.lesson else {
            return Err(AppError::new("no_lesson"));
        };
        let desired = &mut lesson.desired;
        if let Targets::Some(pks) = targets {
            desired
                .own_mute
                .extend(pks.iter().map(|pk| (pk.clone(), on)));
        } else {
            desired.own_mute.clear();
            desired.muted = on;
        }
        lesson.lesson_id
    };
    each(app, targets, |pk, rpc| async move {
        let gate = lock_gate(app, &pk)?;
        let _sending = gate.lock().await;
        apply_mute(app, &pk, &rpc, lesson_id).await
    })
    .await
}

pub async fn site_open(app: &App, targets: &Targets, url: String) -> Result<Vec<ActionResult>> {
    let args = SiteOpenArgs { url };
    checked(args.check())?;
    send(app, targets, "site.open", &args).await
}

/// A program of the policy, without its path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LauncherInfo {
    pub id: Uuid,
    pub name: String,
}

pub fn launchers(app: &App, room_id: Uuid) -> Result<Vec<LauncherInfo>> {
    let policy = known::policy(app, room_id)?;
    let launchers = policy
        .map(|p| p.settings.apps.launchers)
        .unwrap_or_default();
    let info = launchers.into_iter().map(|l| LauncherInfo {
        id: l.id,
        name: l.name,
    });
    Ok(info.collect())
}

pub async fn app_run(app: &App, targets: &Targets, launcher_id: Uuid) -> Result<Vec<ActionResult>> {
    send(app, targets, "app.run", &AppRunArgs { launcher_id }).await
}

pub async fn app_close(app: &App, targets: &Targets, exe: String) -> Result<Vec<ActionResult>> {
    let args = AppCloseArgs { exe };
    checked(args.check())?;
    send(app, targets, "app.close", &args).await
}

pub async fn msg_send(
    app: &App,
    targets: &Targets,
    text: String,
    duration_s: u32,
) -> Result<Vec<ActionResult>> {
    let args = MsgShowArgs { text, duration_s };
    checked(args.check())?;
    send(app, targets, "msg.show", &args).await
}

pub async fn power_send(
    app: &App,
    targets: &Targets,
    action: PowerAction,
    delay_s: u32,
) -> Result<Vec<ActionResult>> {
    let args = PowerArgs { action, delay_s };
    checked(args.check())?;
    send(app, targets, "power", &args).await
}
