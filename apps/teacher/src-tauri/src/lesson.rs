//! The lesson and the actions on computers (1.9.6–1.9.10).

use crate::app::App;
use crate::engine::{DesiredState, Lesson};
use crate::error::{AppError, Result};
use linor_core::crypto::Pk;
use linor_core::proto::{
    ErrCode, LessonClaimArgs, LessonIdArgs, LessonState, LockSetArgs, MsgShowArgs, PowerAction,
    PowerArgs,
};
use linor_core::time::now_ms;
use linor_net::rpc::{RpcClient, RpcError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The end of a lesson does not wait long for a computer that just disappeared.
const RELEASE_TIMEOUT: Duration = Duration::from_secs(3);

pub enum Claimed {
    Yes,
    Busy(LessonState),
}

pub async fn claim(rpc: &RpcClient, lesson_id: Uuid) -> std::result::Result<Claimed, RpcError> {
    let args = LessonClaimArgs {
        lesson_id,
        // The computer takes the name from the permit.
        owner_name: String::new(),
        force: false,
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

/// Brings one computer to the desired state of the lesson (`resync`).
pub async fn apply_desired(app: &App, pk: &Pk, rpc: &RpcClient, lesson_id: Uuid) -> Result<()> {
    let desired = || {
        let state = app.engine.state();
        let lesson = state.lesson.as_ref();
        lesson
            .filter(|l| l.lesson_id == lesson_id)
            .map(|l| l.desired.clone())
    };
    let mut sent = DesiredState::default();
    // Repeats when the teacher changed the state while the request was on its way.
    while let Some(want) = desired().filter(|d| *d != sent) {
        let args = LockSetArgs {
            on: want.locked,
            text: want.lock_text.clone(),
        };
        rpc.call::<Value>("lock.set", &args).await?;
        if let Some(link) = app.engine.state().links.get_mut(pk) {
            link.locked = want.locked;
        }
        sent = want;
    }
    Ok(())
}

pub async fn start(app: &App, room_id: Uuid) -> Result<()> {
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
    let lesson_id = Uuid::new_v4();
    let calls = targets.iter().map(|(_, rpc)| claim(rpc, lesson_id));
    let claims = futures_util::future::join_all(calls).await;
    let (mut taken, mut busy, mut failed) = (Vec::new(), None, None);
    for ((pk, rpc), result) in targets.into_iter().zip(claims) {
        match result {
            Ok(Claimed::Yes) => taken.push((pk, rpc)),
            Ok(Claimed::Busy(foreign)) => busy = Some(foreign.owner_name),
            // The connection task finds the reason and tries again.
            Err(e) => failed = Some(e),
        }
    }
    let rpcs = |taken: Vec<(Pk, RpcClient)>| taken.into_iter().map(|(_, rpc)| rpc).collect();
    if let Some(owner) = busy {
        release_all(rpcs(taken), lesson_id).await;
        return Err(AppError::new("busy").with("owner_name", owner));
    }
    if taken.is_empty() {
        return Err(failed.map_or_else(|| AppError::new("no_agents"), AppError::from));
    }
    let started_ms = now_ms();
    if let Err(e) = app.db.lesson_started(lesson_id, room_id, started_ms) {
        release_all(rpcs(taken), lesson_id).await;
        return Err(e);
    }
    let mut state = app.engine.state();
    state.lesson = Some(Lesson {
        lesson_id,
        started_ms,
        desired: DesiredState::default(),
    });
    for (pk, _) in taken {
        if let Some(link) = state.links.get_mut(&pk).filter(|l| l.rpc.is_some()) {
            link.claimed = Some((lesson_id, Instant::now()));
            link.busy = None;
        }
    }
    // Computers that connected meanwhile join by themselves.
    for link in state.links.values() {
        link.wake.notify_one();
    }
    Ok(())
}

pub async fn end(app: &App) -> Result<()> {
    let _gate = app.engine.lesson_gate.lock().await;
    let (lesson_id, rpcs) = {
        let mut state = app.engine.state();
        let Some(lesson) = state.lesson.take() else {
            return Err(AppError::new("no_lesson"));
        };
        let mut rpcs = Vec::new();
        for link in state.links.values_mut() {
            if link.claimed.take().is_some() {
                link.locked = false;
                rpcs.extend(link.rpc.clone());
            }
        }
        (lesson.lesson_id, rpcs)
    };
    release_all(rpcs, lesson_id).await;
    app.db.lesson_ended(lesson_id, now_ms())
}

/// `"all"` or a list of computers.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Targets {
    All(AllWord),
    Some(Vec<Pk>),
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

/// Sends one command to every target in parallel.
async fn send(
    app: &App,
    targets: &Targets,
    op: &str,
    args: &impl Serialize,
) -> Result<Vec<ActionResult>> {
    let list: Vec<(Pk, std::result::Result<RpcClient, &str>)> = {
        let state = app.engine.state();
        if state.lesson.is_none() {
            return Err(AppError::new("no_lesson"));
        }
        let find = |pk: &Pk| {
            let link = state.links.get(pk).ok_or("offline")?;
            let rpc = link.rpc.clone().ok_or("offline")?;
            match (&link.claimed, &link.busy) {
                (Some(_), _) => Ok(rpc),
                (None, Some(_)) => Err("busy"),
                (None, None) => Err("not_owner"),
            }
        };
        match targets {
            Targets::Some(pks) => pks.iter().map(|pk| (pk.clone(), find(pk))).collect(),
            // Only the computers of the lesson; the others are not a failure.
            Targets::All(_) => {
                let owned = state.links.iter().filter(|(_, l)| l.claimed.is_some());
                owned.map(|(pk, _)| (pk.clone(), find(pk))).collect()
            }
        }
    };
    let calls = list.into_iter().map(|(agent_pk, rpc)| async move {
        let error = match rpc {
            Ok(rpc) => match rpc.call::<Value>(op, args).await {
                Ok(_) => None,
                Err(e) => Some(AppError::from(e).code),
            },
            Err(code) => Some(code.to_owned()),
        };
        ActionResult { agent_pk, error }
    });
    Ok(futures_util::future::join_all(calls).await)
}

fn checked(result: std::result::Result<(), &'static str>) -> Result<()> {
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
    if let (Targets::All(_), Some(lesson)) = (targets, &mut app.engine.state().lesson) {
        lesson.desired = DesiredState {
            locked: on,
            lock_text: if on { args.text.clone() } else { String::new() },
        };
    }
    let results = send(app, targets, "lock.set", &args).await?;
    let mut state = app.engine.state();
    for r in results.iter().filter(|r| r.error.is_none()) {
        if let Some(link) = state.links.get_mut(&r.agent_pk) {
            link.locked = on;
        }
    }
    Ok(results)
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
