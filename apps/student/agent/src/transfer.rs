//! Another key of the organization, after the old one was stolen (H01-04).

use crate::app::{lock, App};
use crate::commands::{blocking, empty, log_admin, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::policy::room;
use crate::state::{check_membership, state_file};
use crate::unpair::{gone, restart_after_answer};
use anyhow::{Context, Result};
use linor_core::consts::{
    MEMBERSHIP_FILE, POLICY_BASE_FILE, POLICY_LESSON_FILE, POLICY_PREV_FILE, ROOM_FILE,
    ROSTER_FILE, TEMPLATES_DIR,
};
use linor_core::doc::{DocKind, MembershipDoc, SignedDoc};
use linor_core::proto::{ErrCode, OrgTransferArgs};
use linor_core::state::atomic_write;
use serde_json::Value;
use std::sync::Arc;

/// Replaces the documents of the old key and starts the agent again: the thief may have sent
/// rules, students and serials, so nothing of them stays.
pub async fn accept(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let args: OrgTransferArgs = parse(args)?;
    let new = args
        .room
        .moved_room(&*room(app)?)
        .map_err(|e| CmdError::new(ErrCode::Forbidden, e.to_string()))?;
    let bad = |what: &str| CmdError::new(ErrCode::BadRequest, what);
    let signed =
        |doc: &SignedDoc, kind| doc.kind == kind && doc.signer == new.org_pk && doc.verify_sig();
    if let Some(doc) = &args.membership {
        let member: MembershipDoc = doc.payload().map_err(|e| bad(&e.to_string()))?;
        let fits = check_membership(&member, &new, &app.agent_pk()).is_ok();
        if !signed(doc, DocKind::Membership) || !fits {
            return Err(bad("membership"));
        }
    }
    // Its content is checked at the start, like that of every stored policy.
    if args
        .policy
        .as_ref()
        .is_some_and(|doc| !signed(doc, DocKind::PolicyBase))
    {
        return Err(bad("policy"));
    }
    let here = app.clone();
    blocking(move || store(&here, &args)).await?;
    log_admin(app, ctx, "org_transfer", None);
    tracing::warn!(org = %new.org_pk, "the organization has another key");
    restart_after_answer(app);
    empty()
}

fn store(app: &App, args: &OrgTransferArgs) -> Result<()> {
    let file = |name| state_file(&app.cfg.data_dir, name);
    let put = |name: &'static str, doc: Option<&SignedDoc>| match doc {
        Some(doc) => Ok(atomic_write(&file(name), &serde_json::to_vec(doc)?)?),
        None => gone(std::fs::remove_file(file(name))).context(name),
    };
    let _policy = lock(&app.guard.write);
    let _templates = lock(&app.templates);
    let _room = lock(&app.room_file);
    for name in [POLICY_PREV_FILE, POLICY_LESSON_FILE, ROSTER_FILE] {
        put(name, None)?;
    }
    gone(std::fs::remove_dir_all(file(TEMPLATES_DIR))).context(TEMPLATES_DIR)?;
    put(POLICY_BASE_FILE, args.policy.as_ref())?;
    // The room before the approval: an interruption leaves a computer that waits for approval
    // by the new key.
    put(ROOM_FILE, Some(&args.room))?;
    put(MEMBERSHIP_FILE, args.membership.as_ref())
}
