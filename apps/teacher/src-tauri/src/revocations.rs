//! The list of revoked permits and its way to the computers (8.2, D.8).

use crate::app::App;
use crate::db::{
    ACTIVE, M_FORMER_PERMIT, M_MY_NAME, M_REVOCATIONS_DOC, M_REVOCATIONS_EXTRA,
    M_REVOCATIONS_SERIAL, PENDING,
};
use crate::engine::LAN_ONLY;
use crate::error::{AppError, Result};
use crate::link::open;
use crate::org::{self, Access};
use crate::policy;
use crate::refusals::Refusals;
use crate::screens::lock;
use futures_util::StreamExt;
use linor_core::consts::{ALPN_SESSION, REVOKED_DOC_MAX, SERIAL_MAX};
use linor_core::crypto::Pk;
use linor_core::doc::{sign_doc, DocKind, PermitDoc, RevocationsDoc, SignedDoc};
use linor_core::proto::{DocArgs, RevocationsGetArgs, RevocationsGetData};
use linor_core::time::now_ms;
use linor_net::rpc::RpcClient;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

const SYNC_EVERY: Duration = Duration::from_secs(30);
const PARALLEL: usize = 8;
/// A permit that ended earlier leaves the list (8.2.3). Years, not days: the clock of a computer
/// with an empty battery shows the past.
const EXPIRED_MS: i64 = 5 * 365 * 86_400_000;

#[derive(Default)]
pub struct Revocations {
    /// Two new lists never take the same serial.
    gate: Mutex<()>,
    /// Computers that are left alone until our serial, kept here, changes.
    refused: Refusals,
    /// A permit revoked here is missing in the newest list of the organization.
    stale: AtomicBool,
}

impl Revocations {
    pub fn is_stale(&self) -> bool {
        self.stale.load(Ordering::Relaxed)
    }

    /// Asks every computer again, for example with a new permit.
    pub fn ask_again(&self) {
        self.refused.clear();
    }
}

// ---- the list ----

/// Serial of the newest list known here; 0 before the first one.
pub fn serial(app: &App) -> Result<u64> {
    let stored = app.db.meta(M_REVOCATIONS_SERIAL)?;
    let stored = stored.map(|s| s.parse()).transpose();
    Ok(stored.map_err(AppError::internal)?.unwrap_or(0))
}

pub fn stored_doc(app: &App) -> Result<Option<SignedDoc>> {
    let text = app.db.meta(M_REVOCATIONS_DOC)?;
    Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
}

fn listed(app: &App) -> Result<Vec<Uuid>> {
    let list = stored_doc(app)?.map(|doc| doc.payload::<RevocationsDoc>());
    Ok(list.transpose()?.map(|l| l.revoked).unwrap_or_default())
}

/// Revoked permits that are not in the table of permits.
pub fn extra(app: &App) -> Result<Vec<Uuid>> {
    let text = app.db.meta(M_REVOCATIONS_EXTRA)?;
    Ok(text
        .map(|t| serde_json::from_str(&t))
        .transpose()?
        .unwrap_or_default())
}

/// Every permit that is known here as revoked.
pub fn all(app: &App) -> Result<HashSet<Uuid>> {
    let rows = app.db.permits()?.into_iter().filter(|r| r.revoked);
    let mut all: HashSet<Uuid> = rows.map(|r| r.permit.serial).collect();
    all.extend(listed(app)?);
    all.extend(extra(app)?);
    Ok(all)
}

pub fn is_revoked(app: &App, permit: Uuid) -> Result<bool> {
    Ok(all(app)?.contains(&permit))
}

fn needed(permit: &PermitDoc) -> bool {
    now_ms() <= permit.not_after_ms + EXPIRED_MS
}

/// Signs the next list, with `more` permits in it.
pub fn issue(app: &App, more: &[Uuid]) -> Result<()> {
    let org = app.admin.key()?;
    let _gate = lock(&app.revocations.gate);
    let extra = extra(app)?;
    let mut revoked = extra.clone();
    for row in app.db.permits()? {
        let id = row.permit.serial;
        let wanted = more.contains(&id) || (row.revoked && needed(&row.permit));
        if wanted && !revoked.contains(&id) {
            revoked.push(id);
        }
    }
    // The computers keep what they got from the earlier lists.
    revoked.drain(..revoked.len().saturating_sub(REVOKED_DOC_MAX));
    // By the clock: an application restored from an old backup must not give a number that was
    // used already, or the computers would not take the list.
    let serial = u64::try_from(now_ms() / 1000)
        .unwrap_or(0)
        .max(serial(app)? + 1);
    if serial > SERIAL_MAX {
        return Err(AppError::internal("no serials are left"));
    }
    let list = RevocationsDoc {
        serial,
        issued_ms: now_ms(),
        revoked,
    };
    let doc = sign_doc(DocKind::Revocations, &list, &org, None)?;
    app.db.set_revocations(serial, &doc, more, &extra)?;
    app.revocations.stale.store(false, Ordering::Relaxed);
    app.db.mark_changed()
}

/// Signs the list again after another one took its place (8.2.2).
pub fn reissue(app: &App) -> Result<()> {
    issue(app, &[])
}

/// Revokes every permit of the teacher whose row has this permit.
pub fn revoke(app: &App, serial: Uuid) -> Result<()> {
    app.admin.key()?;
    let rows = app.db.permits()?;
    let row = rows.iter().find(|r| r.permit.serial == serial);
    let row = row.ok_or_else(|| AppError::new("not_found"))?;
    let holder = &row.permit.holder_pk;
    if *holder == app.teacher.public() {
        return Err(AppError::new("bad_request"));
    }
    let theirs = rows.iter().filter(|r| r.permit.holder_pk == *holder);
    let serials: Vec<Uuid> = theirs
        .filter(|r| !r.revoked)
        .map(|r| r.permit.serial)
        .collect();
    issue(app, &serials)?;
    if org::former(app)?.is_some_and(|id| id == serial || serials.contains(&id)) {
        app.db.set_meta(M_FORMER_PERMIT, "")?;
    }
    policy::sign_again(app);
    app.db.audit(
        "permit_revoke",
        Some(&serial.to_string()),
        Some(&row.permit.holder_name),
    )
}

/// A new permit for this application; the earlier ones are revoked (8.2.5).
pub fn renew_mine(app: &App) -> Result<()> {
    app.admin.key()?;
    let me = app.teacher.public();
    let rows = app.db.permits()?.into_iter();
    let old: Vec<Uuid> = rows
        // Also the one of a key that this application has lost.
        .filter(|r| (r.mine || r.permit.holder_pk == me) && !r.revoked)
        .map(|r| r.permit.serial)
        .collect();
    let name = app.db.meta(M_MY_NAME)?.unwrap_or_default();
    org::rename_me(app, &name)?;
    issue(app, &old)?;
    app.db.audit("permit_renew", None, Some(&name))
}

/// Takes a list that came from a computer. Returns false when ours is as new; the owner still
/// learns from an older one what it does not know after a restore from a backup.
fn accept(app: &App, doc: &SignedDoc) -> Result<bool> {
    let bad = || AppError::new("bad_request");
    let signed = Some(&doc.signer) == app.org_pk()?.as_ref() && doc.verify_sig();
    if doc.kind != DocKind::Revocations || !signed {
        return Err(bad());
    }
    let list: RevocationsDoc = doc.payload().map_err(|_| bad())?;
    if list.serial > SERIAL_MAX || list.revoked.len() > REVOKED_DOC_MAX {
        return Err(bad());
    }
    let _gate = lock(&app.revocations.gate);
    let ours = serial(app)?;
    let newer = list.serial > ours;
    let mut extra = extra(app)?;
    let mut known = Vec::new();
    if org::access(app)? == Access::Owner {
        // After a restore from a backup the table does not know them.
        let rows = app.db.permits()?;
        for id in list.revoked {
            if rows.iter().any(|r| r.permit.serial == id) {
                known.push(id);
            } else if !extra.contains(&id) {
                extra.push(id);
            }
        }
    }
    if newer {
        app.db.set_revocations(list.serial, doc, &known, &extra)?;
        tracing::info!(serial = list.serial, "newer list of revoked permits");
    } else if let Some(doc) = stored_doc(app)? {
        app.db.set_revocations(ours, &doc, &known, &extra)?;
    }
    Ok(newer)
}

/// Looks for permits that are revoked here and missing in the list, and signs a new list when
/// the key is at hand. Otherwise the main window warns.
fn settle(app: &App) -> Result<()> {
    let mut stale = false;
    if org::access(app)? == Access::Owner {
        let listed = listed(app)?;
        let rows = app.db.permits()?;
        stale = rows
            .iter()
            .any(|r| r.revoked && needed(&r.permit) && !listed.contains(&r.permit.serial));
        // The oldest of them leave a full list.
        let room = listed.len() < REVOKED_DOC_MAX;
        stale |= room && extra(app)?.iter().any(|id| !listed.contains(id));
        if stale && app.admin.is_unlocked() {
            return reissue(app);
        }
    }
    app.revocations.stale.store(stale, Ordering::Relaxed);
    Ok(())
}

// ---- delivery (8.2.2) ----

/// Brings the older side up to date. Returns the serial that the computer has now.
async fn exchange(rpc: &RpcClient, app: &App, theirs: u64) -> Result<u64> {
    let ours = serial(app)?;
    if theirs > ours {
        let args = RevocationsGetArgs { have: ours };
        let data: RevocationsGetData = rpc.call("revocations.get", &args).await?;
        if let Some(doc) = &data.doc {
            accept(app, doc)?;
        }
        return Ok(data.serial);
    }
    let Some(doc) = stored_doc(app)?.filter(|_| theirs < ours) else {
        return Ok(theirs);
    };
    if org::access(app)? == Access::Owner {
        // Our list takes the place of theirs, which may be of another application of the owner.
        let args = RevocationsGetArgs { have: 0 };
        let data: RevocationsGetData = rpc.call("revocations.get", &args).await?;
        if let Some(doc) = &data.doc {
            accept(app, doc)?;
        }
    }
    match rpc
        .call::<Value>("revocations.put", &DocArgs { doc })
        .await
        .map_err(AppError::from)
    {
        Ok(_) => Ok(ours),
        Err(e) => {
            let stored = e.params.get("stored_serial").and_then(Value::as_u64);
            stored.filter(|_| e.code == "conflict").ok_or(e)
        }
    }
}

async fn sync_one(app: &App, pk: &Pk, theirs: u64) -> Result<u64> {
    let linked = {
        let state = app.engine.state();
        // Also over the internet: the list may be what cuts off a stolen computer (H01-05).
        state.links.get(pk).and_then(|l| l.rpc.clone())
    };
    if let Some(rpc) = linked {
        return exchange(&rpc, app, theirs).await;
    }
    let addr = app.engine.address(pk)?;
    let (rpc, _) = open(app, pk, addr, ALPN_SESSION).await?;
    let result = exchange(&rpc, app, theirs).await;
    rpc.close();
    result
}

/// The list has to be on a computer before its approval: until then it trusts everybody whom the
/// organization has ever trusted.
pub async fn bring(app: &App, pk: &Pk) {
    let done = match sync_one(app, pk, 0).await {
        Ok(now) => app.db.revocations_seen(pk, now),
        Err(e) => Err(e),
    };
    // Versions up to 0.9.1 take it only after the approval, and get it then.
    if let Err(e) = done {
        tracing::warn!(agent = %pk, "list of revoked permits: {e}");
    }
    app.revocations.refused.forget(pk);
}

/// One cycle: every computer of all rooms on the local network whose list differs, also those
/// that wait for approval.
pub async fn sync(app: &App) -> Result<()> {
    let ours = serial(app)?;
    let kept = app.db.revocations_sync()?;
    let waiting: Vec<(Pk, u64)> = app
        .db
        .agents()?
        .into_iter()
        .filter(|a| a.state == ACTIVE || a.state == PENDING)
        .map(|a| {
            let theirs = kept.get(a.agent_pk.as_str()).copied().unwrap_or(0);
            (a.agent_pk, theirs)
        })
        .filter(|(pk, theirs)| {
            *theirs != ours
                && !app.revocations.refused.holds(pk, ours)
                && (app.engine.address(pk).is_ok() || app.engine.over_internet(pk))
        })
        .collect();
    futures_util::stream::iter(waiting)
        .for_each_concurrent(PARALLEL, |(pk, theirs)| async move {
            let e = match sync_one(app, &pk, theirs).await {
                Ok(now) => app.db.revocations_seen(&pk, now).err(),
                Err(e) if e.is_network() || e.code == LAN_ONLY => None,
                Err(e) => {
                    app.revocations.refused.add(&pk, ours, &e);
                    Some(e)
                }
            };
            if let Some(e) = e {
                tracing::warn!(agent = %pk, "list of revoked permits: {e}");
            }
        })
        .await;
    settle(app)
}

/// Works in every application, also while the administration section is closed.
pub async fn sync_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(SYNC_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if let Err(e) = sync(&app).await {
            tracing::error!("revocations: {e}");
        }
    }
}

/// Names of the computers that the newest list has not reached yet.
pub fn waiting(app: &App) -> Result<Vec<String>> {
    app.admin.check()?;
    let ours = serial(app)?;
    let kept = app.db.revocations_sync()?;
    let agents = app.db.agents()?.into_iter();
    let mut names: Vec<String> = agents
        .filter(|a| a.state == ACTIVE)
        .filter(|a| kept.get(a.agent_pk.as_str()).copied().unwrap_or(0) < ours)
        .map(|a| a.pc_name)
        .collect();
    names.sort();
    Ok(names)
}
