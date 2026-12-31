//! Command dispatch and the handlers of Phase 1 (E.5).

use crate::app::{lock, App, Inner, VERSION};
use crate::conn::ConnCtx;
use crate::lesson::{decide_claim, Claim, EndReason, Lesson};
use crate::ops::{authorize, owner_only, Caller, OpError};
use crate::state::{check_membership, state_file};
use crate::unpair::unpair;
use crate::{
    audio, demo, diag, events, freeze, input, installs, layer, login, policy, poll, relay, roster,
    soft, templates, tools, transfer,
};
use linor_core::consts::{MEMBERSHIP_FILE, ROOM_FILE};
use linor_core::doc::{DocKind, MembershipDoc, Role, SignedDoc, TakeoverDoc};
use linor_core::i18n::t;
use linor_core::logging::short_text;
use linor_core::net::{split_relay_url, valid_relay_url};
use linor_core::permit::SignerCheck;
use linor_core::proto::{
    valid_pc_name, AgentRenameArgs, DocArgs, ErrCode, GuardStatus, HelloData, LessonClaimArgs,
    LessonIdArgs, LessonRenewData, LockSetArgs, MembershipPutArgs, MsgShowArgs, PowerArgs,
    StatusData, UiMsg, NO_UI,
};
use linor_core::state::{atomic_write, read_json_opt};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

/// Features of this version, reported by `hello`.
const CAPS: &[&str] = &[
    "lock", "guard", "screen", "ext", "tools", "soft", "restrict",
];

#[derive(Debug)]
pub struct CmdError {
    pub code: ErrCode,
    pub msg: String,
    pub extra: Map<String, Value>,
}

impl CmdError {
    pub fn new(code: ErrCode, msg: impl Into<String>) -> Self {
        Self {
            code,
            // It may repeat what the other side has sent, and goes to the log.
            msg: short_text(&msg.into()),
            extra: Map::new(),
        }
    }

    pub(crate) fn internal(e: impl std::fmt::Display) -> Self {
        tracing::error!("command failed: {e}");
        Self::new(ErrCode::Internal, "internal error")
    }
}

impl From<OpError> for CmdError {
    fn from((code, msg): OpError) -> Self {
        Self::new(code, msg)
    }
}

pub(crate) type Reply = Result<Value, CmdError>;

pub(crate) fn parse<T: DeserializeOwned>(args: Value) -> Result<T, CmdError> {
    serde_json::from_value(args).map_err(|e| CmdError::new(ErrCode::BadRequest, e.to_string()))
}

pub(crate) fn check(result: Result<(), &'static str>) -> Result<(), CmdError> {
    result.map_err(|msg| CmdError::new(ErrCode::BadRequest, msg))
}

pub(crate) fn data(value: &impl Serialize) -> Reply {
    serde_json::to_value(value).map_err(CmdError::internal)
}

pub(crate) fn empty() -> Reply {
    Ok(json!({}))
}

pub(crate) async fn blocking<T, E, F>(f: F) -> Result<T, CmdError>
where
    T: Send + 'static,
    E: std::fmt::Display + Send + 'static,
    F: FnOnce() -> Result<T, E> + Send + 'static,
{
    match tokio::task::spawn_blocking(f).await {
        Ok(result) => result.map_err(CmdError::internal),
        Err(e) => Err(CmdError::internal(e)),
    }
}

/// The checks of 1.4.4 that do not need the arguments.
pub fn check_caller(app: &App, ctx: &ConnCtx, op: &str) -> Result<(), CmdError> {
    let caller = Caller {
        alpn: ctx.alpn,
        roles: &ctx.roles,
        via: ctx.via,
    };
    let entry = authorize(&caller, op, app.state())?;
    if owner_only(entry, ctx.via) {
        // Handlers that act on the lesson check again under the lock they act with.
        owned_lesson(app, &mut app.inner(), ctx, op)?;
    }
    Ok(())
}

/// Runs every check of 1.4.4 and then the handler.
pub async fn dispatch(app: &Arc<App>, ctx: &ConnCtx, op: &str, args: Value) -> Reply {
    check_caller(app, ctx, op)?;
    match op {
        "hello" => data(&hello_data(app)),
        "status.get" => data(&status_data(app).await?),
        "lesson.claim" => lesson_claim(app, ctx, args),
        "lesson.renew" => lesson_renew(app, ctx, args),
        "lesson.release" => lesson_release(app, ctx, args),
        "lock.set" => lock_set(app, ctx, args),
        "msg.show" => msg_show(app, args),
        "power" => power(app, ctx, args).await,
        "guard.lesson.apply" => layer::apply(app, ctx, args).await,
        "guard.lesson.clear" => layer::clear(app, ctx),
        "guard.now" => data(&app.guard_now()),
        "template.put" => templates::put(app, ctx, args).await,
        "template.list" => templates::list(app, ctx).await,
        "template.delete" => templates::delete(app, ctx, args).await,
        "log.pull" => events::log_pull(app, ctx, args).await,
        "relay.start" => relay::start(app, ctx, args).await,
        "relay.stop" => relay::stop(app, ctx, args),
        "demo.start" => demo::start(app, ctx, args),
        "demo.stop" => demo::stop(app, ctx, args),
        "audio.start" => audio::start(app, ctx, args),
        "audio.stop" => audio::stop(app, ctx, args),
        "student.assign" => login::assign(app, ctx, args),
        "student.logout" => login::logout(app, ctx),
        "site.open" => tools::site_open(app, args).await,
        "app.run" => tools::app_run(app, args).await,
        "app.close" => tools::app_close(app, args),
        "sound.mute" => tools::sound_mute(app, ctx, args),
        "poll.start" => poll::start(app, ctx, args),
        "poll.stop" => poll::stop(app, ctx, args),
        "input.start" => input::start(app, ctx, args),
        "input.stop" => input::stop(app, ctx),
        "membership.put" => membership_put(app, ctx, args).await,
        "room.put" => room_put(app, ctx, args).await,
        "org.transfer" => transfer::accept(app, ctx, args).await,
        "agent.rename" => agent_rename(app, ctx, args).await,
        "agent.unpair" => unpair(app, ctx).await,
        "policy.put" => policy::policy_put(app, ctx, args).await,
        "diag.get" => diag::get(app).await,
        "freeze.get" => freeze::get(app).await,
        "freeze.set" => freeze::set(app, ctx, args).await,
        "soft.list" => soft::list(app).await,
        "soft.run" => soft::run(app, ctx, args),
        "soft.jobs" => data(&soft::jobs(app)),
        "soft.cancel" => soft::cancel(app, ctx, args),
        "installs.get" => data(&installs::get(app)),
        "installs.answer" => installs::answer(app, ctx, args),
        "policy.get" => data(&policy::policy_get(app)),
        "roster.get" => data(&roster::get(app)),
        "roster.put" => roster::put(app, ctx, args).await,
        "revocations.put" => policy::revocations_put(app, args).await,
        "revocations.get" => data(&policy::revocations_get(app, parse(args)?)),
        _ => Err(CmdError::new(ErrCode::Unsupported, "unknown command")),
    }
}

pub fn hello_data(app: &App) -> HelloData {
    let freeze: &[&str] = if app.can_freeze() { &["freeze"] } else { &[] };
    let net_up = app.net_up.load(Ordering::Relaxed);
    let net: &[&str] = if net_up { &["net"] } else { &[] };
    let caps = CAPS.iter().chain(freeze).chain(net);
    let room = app.room();
    let mut inner = app.inner();
    HelloData {
        agent_pk: app.agent_pk(),
        pc_name: inner.pc_name.clone(),
        agent_ver: VERSION.into(),
        state: app.state_of(&inner),
        room_id: room.as_ref().map(|r| r.room_id),
        time_ms: app.clock.now_ms(),
        lesson: app.lesson_state(&mut inner),
        caps: caps.map(|c| (*c).to_owned()).collect(),
        membership: inner.membership.clone(),
    }
}

pub(crate) async fn status_data(app: &Arc<App>) -> Result<StatusData, CmdError> {
    let platform = app.platform.clone();
    let user = blocking(move || Ok::<_, String>(platform.active_user())).await?;
    let (site, sites) = app.open_sites();
    let mut inner = app.inner();
    let uptime = app.started.elapsed().as_millis();
    Ok(StatusData {
        pc_name: inner.pc_name.clone(),
        agent_ver: VERSION.into(),
        uptime_ms: i64::try_from(uptime).unwrap_or(i64::MAX),
        user,
        lesson: app.lesson_state(&mut inner),
        locked: inner.locked,
        guard: GuardStatus {
            base_serial: app.guard.serial().unwrap_or(0),
            lesson_active: app.guard.layer().is_some(),
        },
        freeze: app.freeze_status(),
        student: inner.login.student(),
        active: app.active_app(),
        revocations_serial: app.revoked().serial,
        roster_serial: app.roster.get().map_or(0, |r| r.serial),
        problems: app.problems(),
        demo: app.demo.id().filter(|_| app.ui.is_connected()),
        sealed_demo: true,
        muted: Some(inner.muted),
        site,
        sites,
        behind: app.behind(),
        soft_busy: app.soft.is_busy(),
        wallpaper: app.desktop.wallpaper(),
        install_waiting: app.installs.is_waiting(),
    })
}

// ---- lesson ----

/// The running lesson if the caller owns it.
pub(crate) fn owned_lesson<'a>(
    app: &App,
    inner: &'a mut Inner,
    ctx: &ConnCtx,
    op: &str,
) -> Result<&'a mut Lesson, CmdError> {
    match app.current_lesson(inner) {
        Some(lesson) if lesson.owner_pk == ctx.peer_pk => Ok(lesson),
        Some(_) => Err(CmdError::new(ErrCode::NotOwner, "another teacher owns it")),
        // The teacher application claims again when a renewal reports a lost lesson (1.9.7).
        None if op == "lesson.renew" => Err(CmdError::new(ErrCode::NotFound, "no lesson")),
        None => Err(CmdError::new(ErrCode::NotOwner, "no lesson")),
    }
}

/// An administrator signed that this teacher may take the lesson of another one.
fn may_take_over(app: &App, ctx: &ConnCtx, lesson_id: Uuid, doc: &SignedDoc) -> bool {
    let (Some(room), Ok(order)) = (app.room(), doc.payload::<TakeoverDoc>()) else {
        return false;
    };
    let signer = SignerCheck {
        org_pk: &room.org_pk,
        room_id: Some(room.room_id),
        revoked: &app.revoked().revoked,
    };
    doc.kind == DocKind::Takeover
        && order.lesson_id == lesson_id
        && order.teacher_pk == ctx.peer_pk
        && signer
            .new_admin(doc, order.issued_ms, app.clock.now_ms())
            .is_ok()
}

fn lesson_claim(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: LessonClaimArgs = parse(args)?;
    let ordered = |doc: &SignedDoc| may_take_over(app, ctx, args.lesson_id, doc);
    let admin = ctx.roles.contains(&Role::Admin) || args.order.as_ref().is_some_and(ordered);
    let mut inner = app.inner();
    if app.in_maintenance() {
        let mut err = CmdError::new(ErrCode::Busy, "Windows installs its updates");
        err.extra.insert("owner_name".into(), "maintenance".into());
        return Err(err);
    }
    let current = app.current_lesson(&mut inner).cloned();
    match decide_claim(current.as_ref(), &ctx.peer_pk, args.force, admin) {
        Claim::New => app.start_lesson(&mut inner, &args, ctx),
        // The end of the last lesson has not come here: its student and demonstration go too.
        Claim::Replace if current.is_some_and(|l| l.lesson_id != args.lesson_id) => {
            app.end_lesson(&mut inner, EndReason::Release);
            app.start_lesson(&mut inner, &args, ctx);
        }
        Claim::Replace => {
            let until = app.new_deadline();
            if let Some(lesson) = inner.lesson.as_mut() {
                lesson.until = until;
                lesson.class = args.class;
            }
            app.update_login(&mut inner);
        }
        Claim::Takeover => {
            app.end_lesson(&mut inner, EndReason::Takeover);
            app.start_lesson(&mut inner, &args, ctx);
        }
        Claim::Busy => {
            let mut err = CmdError::new(ErrCode::Busy, "another teacher owns the lesson");
            if let Some(l) = app.lesson_state(&mut inner) {
                err.extra.insert("owner_name".into(), l.owner_name.into());
                err.extra.insert("until_ms".into(), l.until_ms.into());
            }
            return Err(err);
        }
    }
    data(&app.lesson_state(&mut inner))
}

fn lesson_renew(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let mut inner = app.inner();
    let until = app.new_deadline();
    let lesson = owned_lesson(app, &mut inner, ctx, "lesson.renew")?;
    let args: LessonIdArgs = parse(args)?;
    if lesson.lesson_id != args.lesson_id {
        return Err(CmdError::new(ErrCode::NotFound, "no such lesson"));
    }
    lesson.until = until;
    let until_ms = lesson.to_state(Instant::now(), app.clock.now_ms()).until_ms;
    data(&LessonRenewData { until_ms })
}

fn lesson_release(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let mut inner = app.inner();
    let lesson = owned_lesson(app, &mut inner, ctx, "lesson.release")?;
    let args: LessonIdArgs = parse(args)?;
    if lesson.lesson_id != args.lesson_id {
        return Err(CmdError::new(ErrCode::NotFound, "no such lesson"));
    }
    app.end_lesson(&mut inner, EndReason::Release);
    empty()
}

// ---- actions ----

fn lock_set(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: LockSetArgs = parse(args)?;
    check(args.check())?;
    let mut inner = app.inner();
    // Checked together with the action: an ended lesson must not leave a locked screen.
    owned_lesson(app, &mut inner, ctx, "lock.set")?;
    app.set_lock(&mut inner, args.on, &args.text, &ctx.holder_name);
    empty()
}

fn msg_show(app: &App, args: Value) -> Reply {
    let args: MsgShowArgs = parse(args)?;
    check(args.check())?;
    let msg = UiMsg::Msg {
        text: args.text,
        duration_s: args.duration_s,
    };
    let mut inner = app.inner();
    if inner.locked && app.ui.is_connected() {
        // The lock covers it, and its time would run out unseen.
        inner.late_msg = Some(msg);
        return empty();
    }
    if !app.ui.send(msg) {
        return Err(CmdError::new(ErrCode::NotFound, NO_UI));
    }
    empty()
}

async fn power(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let args: PowerArgs = parse(args)?;
    check(args.check())?;
    let detail = json!({"action": args.action.as_str(), "by": ctx.holder_name});
    app.db.log_event("power", None, Some(&detail));
    if args.delay_s > 0 {
        let seconds = args.delay_s.to_string();
        let key = format!("power.{}", args.action.as_str());
        let action = t(app.lang(), &key, &[]);
        let params = [("action", &*action), ("seconds", &*seconds)];
        let text = t(app.lang(), "power.notice", &params);
        let mut inner = app.inner();
        if inner.locked {
            // A window would open under the lock.
            let text = format!("{}\n\n{text}", inner.lock_text);
            app.set_lock(&mut inner, true, text.trim(), &ctx.holder_name);
        }
        drop(inner);
        app.leave_notice(&key.replace('.', "_"), args.delay_s);
    }
    let platform = app.platform.clone();
    blocking(move || platform.power(args.action, args.delay_s)).await?;
    empty()
}

// ---- administration ----

/// Who did it, also when the permit is revoked later (H01-10).
pub(crate) fn log_admin(app: &App, ctx: &ConnCtx, kind: &str, what: Option<&str>) {
    let detail = json!({"by": ctx.holder_name, "permit": ctx.serial, "name": what});
    app.db.log_event(kind, None, Some(&detail));
}

/// Replaces the document of this room (6.2.4). An application with an older one gets ours back.
async fn room_put(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let doc = parse::<DocArgs>(args)?.doc;
    let room = policy::room(app)?;
    let bad = |msg: &str| CmdError::new(ErrCode::BadRequest, msg);
    if doc.kind != DocKind::Room {
        return Err(bad("not a room document"));
    }
    if doc.signer != room.org_pk {
        return Err(CmdError::new(ErrCode::Forbidden, "not_org"));
    }
    let new = doc.verified_room().map_err(|e| bad(&e.to_string()))?;
    if new.room_id != room.room_id {
        return Err(bad("room_id"));
    }
    if new
        .relay_url
        .as_deref()
        .is_some_and(|u| !valid_relay_url(u))
    {
        return Err(bad("relay_url"));
    }
    let state = app.clone();
    let app = app.clone();
    let newer = blocking(
        move || -> anyhow::Result<Result<Option<SignedDoc>, CmdError>> {
            let path = state_file(&app.cfg.data_dir, ROOM_FILE);
            let _write = lock(&app.room_file);
            if let Some(now) = app.room() {
                // An older one comes from a teacher who does not know the recovery key yet.
                if now.issued_ms > new.issued_ms {
                    return Ok(Ok(read_json_opt::<SignedDoc>(&path)?));
                }
                if !new.keeps_recovery(&now) {
                    return Ok(Err(CmdError::new(ErrCode::Forbidden, "recovery")));
                }
            }
            atomic_write(&path, &serde_json::to_vec(&doc)?)?;
            let relay = new.relay_url.as_deref().map(|u| split_relay_url(u).0);
            tracing::info!(relay, "new room document");
            app.set_room(new);
            Ok(Ok(None))
        },
    )
    .await??;
    let Some(newer) = newer else {
        log_admin(&state, ctx, "room", None);
        return empty();
    };
    let mut err = CmdError::new(ErrCode::Conflict, "a newer document is stored");
    let newer = serde_json::to_value(newer).map_err(CmdError::internal)?;
    err.extra.insert("doc".into(), newer);
    Err(err)
}

async fn membership_put(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let args: MembershipPutArgs = parse(args)?;
    let room = policy::room(app)?;
    let doc = args.doc;
    if doc.kind != DocKind::Membership {
        return Err(CmdError::new(ErrCode::BadRequest, "not a membership"));
    }
    let bad = |e: String| CmdError::new(ErrCode::BadRequest, e);
    let payload: MembershipDoc = doc.payload().map_err(|e| bad(e.to_string()))?;
    let signer = SignerCheck {
        org_pk: &room.org_pk,
        room_id: Some(room.room_id),
        revoked: &app.revoked().revoked,
    };
    signer
        .new_admin(&doc, payload.approved_ms, app.clock.now_ms())
        .map_err(|e| CmdError::new(ErrCode::Forbidden, e.code()))?;
    check_membership(&payload, &room, &app.agent_pk()).map_err(|e| bad(e.to_string()))?;
    if !valid_pc_name(&payload.pc_name) {
        return Err(bad("invalid computer name".into()));
    }
    log_admin(app, ctx, "membership", Some(&payload.pc_name));
    let app = app.clone();
    blocking(move || -> anyhow::Result<()> {
        let path = state_file(&app.cfg.data_dir, MEMBERSHIP_FILE);
        let _write = lock(&app.room_file);
        atomic_write(&path, &serde_json::to_vec(&doc)?)?;
        let name = payload.pc_name.clone();
        app.inner().membership = Some(doc);
        app.set_pc_name(&name)?;
        tracing::info!("membership accepted, computer name {name}");
        Ok(())
    })
    .await?;
    empty()
}

async fn agent_rename(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let args: AgentRenameArgs = parse(args)?;
    if !valid_pc_name(&args.pc_name) {
        return Err(CmdError::new(ErrCode::BadRequest, "invalid computer name"));
    }
    log_admin(app, ctx, "rename", Some(&args.pc_name));
    let app = app.clone();
    blocking(move || app.set_pc_name(&args.pc_name)).await?;
    empty()
}
