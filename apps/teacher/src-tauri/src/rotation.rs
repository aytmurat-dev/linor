//! Another key of the organization after the old one was stolen (H01-04). A recovery key is made in
//! advance and kept apart from this computer; the computers obey a new organization key only
//! when the recovery key has signed it.

use crate::agents::ask;
use crate::app::App;
use crate::db::{
    AgentRow, BackupInfo, NewPermit, Switch, ACTIVE, M_FORMER_ORG, M_MY_NAME, M_RECOVERY_MS,
    M_RECOVERY_PK, M_ROSTER_DOC, PENDING,
};
use crate::error::{AppError, Result};
use crate::keys::{decrypt, save_password_key, OrgKeyFile};
use crate::org::{self, my_permit, owner_pass, read_key_file, strong, write_key_file};
use crate::{roster, templates};
use futures_util::StreamExt;
use linor_core::consts::{ALPN_SESSION, RPC_TIMEOUT_MS};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::doc::{
    sign_doc, sign_transfer, DocKind, MembershipDoc, PermitDoc, Role, RoomDoc, SignedDoc,
};
use linor_core::policy::BasePolicy;
use linor_core::proto::OrgTransferArgs;
use linor_core::state::{atomic_write, read_json_opt};
use linor_core::time::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

const SYNC_EVERY: Duration = Duration::from_secs(30);
const PARALLEL: usize = 8;

/// The key before the current one, until every computer has left it.
#[derive(Debug, Serialize, Deserialize)]
pub struct Former {
    pub org_pk: Pk,
    /// Opens a session on the computers that do not know the new key yet.
    permit: SignedDoc,
    left: BTreeSet<Pk>,
}

pub fn former(app: &App) -> Result<Option<Former>> {
    let text = app.db.meta(M_FORMER_ORG)?.filter(|text| !text.is_empty());
    Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
}

pub fn is_left(app: &App, pk: &Pk) -> Result<bool> {
    Ok(former(app)?.is_some_and(|f| f.left.contains(pk)))
}

/// The permit that this computer understands.
pub fn permit_for(app: &App, pk: &Pk) -> Result<Option<SignedDoc>> {
    match former(app)?.filter(|f| f.left.contains(pk)) {
        Some(former) => Ok(Some(former.permit)),
        None => app.db.my_permit(),
    }
}

/// `None`: no recovery key was made yet.
pub fn recovery_pk(app: &App) -> Result<Option<Pk>> {
    // An application restored from an old backup learns it from the documents of the rooms.
    for room in app.db.rooms()? {
        if let Some(pk) = room.doc.verified_room()?.recovery_pk {
            return Ok(Some(pk));
        }
    }
    Ok(app.db.meta(M_RECOVERY_PK)?.map(Pk::new).transpose()?)
}

/// Whoever knows the password of the administration must not open the other key with it.
fn another_password(app: &App, password: &str) -> Result<()> {
    strong(password)?;
    match decrypt(&read_key_file(app)?, password) {
        Ok(_) => Err(AppError::new("same_password")),
        Err(e) if e.code == "wrong_password" => Ok(()),
        Err(e) => Err(e),
    }
}

/// Makes the recovery key. The computers learn its public half with their room documents and
/// keep the first one.
pub fn create(app: &App, path: &Path, password: &str) -> Result<()> {
    let org = app.admin.key()?;
    if recovery_pk(app)?.is_some() {
        return Err(AppError::new("recovery_exists"));
    }
    another_password(app, password)?;
    let key = KeyPair::generate()?;
    let file = serde_json::to_vec_pretty(&OrgKeyFile::encrypt(&key, password)?)?;
    let mut rooms = Vec::new();
    for row in app.db.rooms()? {
        let mut room = row.doc.verified_room()?;
        room.recovery_pk = Some(key.public());
        room.renew();
        let doc = sign_doc(DocKind::Room, &room, &org, row.doc.chain.into_iter().next())?;
        rooms.push((room, doc));
    }
    atomic_write(path, &file).map_err(AppError::file)?;
    app.db.set_recovery(&key.public(), &rooms)?;
    app.db.set_meta(M_RECOVERY_MS, &now_ms().to_string())?;
    app.db.mark_changed()?;
    app.db.audit("recovery_create", None, None)
}

/// Gives the organization another key and signs with it everything that the owner has signed.
/// The file of the recovery key stays valid for the next time.
pub fn rotate(app: &App, path: &Path, recovery_password: &str, password: &str) -> Result<()> {
    let old = app.admin.key()?;
    if app.engine.state().lesson.is_some() {
        return Err(AppError::new("lesson_active"));
    }
    let bad = || AppError::new("bad_recovery");
    let file: Option<OrgKeyFile> = read_json_opt(path).map_err(|_| bad())?;
    let recovery = app.admin.open(&file.ok_or_else(bad)?, recovery_password)?;
    if recovery_pk(app)? != Some(recovery.public()) {
        return Err(bad());
    }
    another_password(app, password)?;

    let new = KeyPair::generate()?;
    let org_pk = new.public();
    let transfer = sign_transfer(&old, &org_pk, &recovery)?;
    let mut rooms: Vec<(RoomDoc, SignedDoc)> = Vec::new();
    let mut policies: Vec<(Uuid, u64, SignedDoc)> = Vec::new();
    for row in app.db.rooms()? {
        let mut room = row.doc.verified_room()?;
        room.org_pk = org_pk.clone();
        room.recovery_pk = Some(recovery.public());
        room.renew();
        // Only our own policy: a newer one on the computers may be of the thief.
        if let Some(published) = app.db.policy(room.room_id)?.published {
            let policy = BasePolicy {
                serial: 1,
                issued_ms: now_ms(),
                ..published.doc.payload()?
            };
            let doc = sign_doc(DocKind::PolicyBase, &policy, &new, None)?;
            policies.push((room.room_id, policy.serial, doc));
        }
        let doc = sign_doc(DocKind::Room, &room, &new, Some(transfer.clone()))?;
        rooms.push((room, doc));
    }
    let mut agents: Vec<AgentRow> = app.db.agents()?;
    agents.retain(|a| a.state == ACTIVE || a.state == PENDING);
    let mut memberships: Vec<(Pk, SignedDoc)> = Vec::new();
    for a in agents.iter().filter(|a| a.state == ACTIVE) {
        let member = MembershipDoc {
            room_id: a.room_id,
            agent_pk: a.agent_pk.clone(),
            pc_name: a.pc_name.clone(),
            approved_ms: now_ms(),
        };
        let doc = sign_doc(DocKind::Membership, &member, &new, None)?;
        memberships.push((a.agent_pk.clone(), doc));
    }
    let mut permits: Vec<(PermitDoc, SignedDoc)> = Vec::new();
    for row in app.db.permits()? {
        if !row.mine && !row.revoked && row.permit.not_after_ms >= now_ms() {
            let permit = PermitDoc {
                serial: Uuid::new_v4(),
                roles: vec![Role::Teacher],
                ..row.permit
            };
            let doc = sign_doc(DocKind::Permit, &permit, &new, None)?;
            permits.push((permit, doc));
        }
    }
    let name = app.db.meta(M_MY_NAME)?.unwrap_or_default();
    // A new one: the thief may have revoked the permit that the computers know.
    let (_, former_permit) = my_permit(app.teacher.public(), &name, &old)?;
    let former = Former {
        org_pk: old.public(),
        permit: former_permit,
        left: agents.iter().map(|a| a.agent_pk.clone()).collect(),
    };
    let (permit, doc) = my_permit(app.teacher.public(), &name, &new)?;
    let templates = templates::signed_with(app, &doc)?;
    let had_roster = app.db.meta(M_ROSTER_DOC)?.is_some();

    // The key is on the disk before the database needs it; `read_key_file` ends what stopped here.
    let key_file = OrgKeyFile::encrypt(&new, password)?;
    save_password_key(&app.dir.join(org::NEXT_KEY_FILE), &key_file)?;
    app.db.replace_my_permit(&NewPermit {
        permit: (&permit, &doc),
        templates: &templates,
        rooms: &rooms,
        agents: &agents,
        switch: Some(Switch {
            org_pk: &org_pk,
            permits: &permits,
            policies: &policies,
            memberships: &memberships,
            former: &serde_json::to_string(&former)?,
        }),
    })?;
    write_key_file(app, &key_file)?;
    std::fs::remove_file(app.dir.join(org::NEXT_KEY_FILE)).map_err(AppError::internal)?;
    let pass = owner_pass(&new, &name)?;
    app.admin.unlock(Some(new), pass);
    if had_roster {
        roster::publish(app)?;
    }
    tracing::warn!(%org_pk, "the organization has another key");
    app.db.mark_changed()?;
    app.db.audit("org_transfer", None, None)
}

/// The rooms of a permit file are ours under another key of the organization.
pub fn check_moved(app: &App, theirs: &[(RoomDoc, SignedDoc)]) -> Result<()> {
    let other = || AppError::new("permit_other_org");
    let mut known = 0;
    for ours in app.db.rooms()? {
        let Some((_, doc)) = theirs.iter().find(|(r, _)| r.room_id == ours.room_id) else {
            continue;
        };
        doc.moved_room(&ours.doc.verified_room()?)
            .map_err(|_| other())?;
        known += 1;
    }
    if known == 0 {
        return Err(other());
    }
    Ok(())
}

// ---- delivery ----

/// One cycle: every computer that still knows the former key gets the new one.
pub async fn sync(app: &App) -> Result<()> {
    let Some(former) = former(app)? else {
        return Ok(());
    };
    // The computer starts again with the new key.
    if app.engine.state().lesson.is_some() {
        return Ok(());
    }
    let done: Vec<Pk> = futures_util::stream::iter(former.left)
        .map(|pk| async move {
            match bring(app, &pk).await {
                Ok(true) => Some(pk),
                Ok(false) => None,
                Err(e) => {
                    tracing::info!(agent = %pk, "new key of the organization: {e}");
                    None
                }
            }
        })
        .buffer_unordered(PARALLEL)
        .filter_map(|pk| async { pk })
        .collect()
        .await;
    if done.is_empty() {
        return Ok(());
    }
    for pk in &done {
        tracing::info!(agent = %pk, "has the new key of the organization");
        app.policy_refused.forget(pk);
        app.roster_refused.forget(pk);
        app.list_refused.forget(pk);
        app.internet.refused.forget(pk);
    }
    app.revocations.ask_again();
    if let Some(mut now) = self::former(app)?.filter(|f| f.org_pk == former.org_pk) {
        now.left.retain(|pk| !done.contains(pk));
        let text = if now.left.is_empty() {
            String::new()
        } else {
            serde_json::to_string(&now)?
        };
        app.db.set_meta(M_FORMER_ORG, &text)?;
    }
    Ok(())
}

/// Returns whether the computer has no more to do with the former key.
async fn bring(app: &App, pk: &Pk) -> Result<bool> {
    let row = app.db.agent(pk)?;
    if row.state != ACTIVE && row.state != PENDING {
        return Ok(true);
    }
    if app.engine.address(pk).is_err() {
        return Ok(false);
    }
    let args = OrgTransferArgs {
        room: app.db.room(row.room_id)?.doc,
        membership: row.membership_doc,
        policy: app.db.policy(row.room_id)?.published.map(|p| p.doc),
    };
    let wait = Duration::from_millis(RPC_TIMEOUT_MS);
    match ask::<Value>(app, pk, (ALPN_SESSION, "org.transfer"), &args, wait).await {
        Ok(_) => Ok(true),
        // It does not know the former key any more: the answer of the last time was lost.
        Err(e) if e.code == "unauthorized" => Ok(true),
        Err(e) => Err(e),
    }
}

/// Works also while the administration section is closed: the documents are signed already.
pub async fn sync_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(SYNC_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if let Err(e) = sync(&app).await {
            tracing::error!("new key of the organization: {e}");
        }
    }
}

/// For the "Backup" sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyInfo {
    pub recovery: bool,
    /// Not known for a key of an earlier version.
    pub recovery_ms: Option<i64>,
    pub backup: BackupInfo,
    /// Computers that still know the former key.
    pub left: Vec<String>,
}

pub fn info(app: &App) -> Result<KeyInfo> {
    app.admin.check()?;
    let left = former(app)?.map(|f| f.left).unwrap_or_default();
    let mut left: Vec<String> = app
        .db
        .agents()?
        .into_iter()
        .filter(|a| left.contains(&a.agent_pk))
        .map(|a| a.pc_name)
        .collect();
    left.sort_by(|a, b| crate::engine::natural_cmp(a, b));
    Ok(KeyInfo {
        recovery: recovery_pk(app)?.is_some(),
        recovery_ms: app.db.meta(M_RECOVERY_MS)?.and_then(|v| v.parse().ok()),
        backup: app.db.backup_info()?,
        left,
    })
}
