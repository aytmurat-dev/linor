//! Base policy and revoked permits: acceptance, storage and use (2.2).

use crate::app::{lock, App};
use crate::commands::{blocking, data, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::dns::system::store_fail_mode;
use crate::lists;
use crate::state::{load_or_mark_bad, state_file};
use anyhow::{bail, Result};
use linor_core::consts::{
    POLICY_BASE_FILE, POLICY_PREV_FILE, REVOKED_DOC_MAX, REVOKED_FILE, REVOKED_SET_MAX, ROOM_FILE,
};
use linor_core::crypto::Pk;
use linor_core::doc::{
    check_serial, DocKind, PermitDoc, RevocationsDoc, RoomDoc, RoomFileDoc, SerialError, SignedDoc,
};
use linor_core::permit::SignerCheck;
use linor_core::policy::base::{is_newer_policy, CategoryLevel};
use linor_core::policy::decide::CategoryLists;
use linor_core::policy::{BasePolicy, Engine, StoredLayer};
use linor_core::proto::{
    DocArgs, ErrCode, PolicyGetData, RevocationsGetArgs, RevocationsGetData, SerialData,
};
use linor_core::state::{atomic_write, read_json_opt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock, RwLockReadGuard};
use tokio::sync::watch;
use uuid::Uuid;

/// An accepted policy together with its signed document.
pub struct ActivePolicy {
    pub doc: SignedDoc,
    pub base: BasePolicy,
}

#[derive(Clone, Default)]
struct Current {
    policy: Option<Arc<ActivePolicy>>,
    layer: Option<Arc<StoredLayer>>,
    /// Always reachable (F.4).
    relay_host: Option<String>,
    engine: Option<Arc<Engine>>,
    /// Loaded lists of the categories that the policy uses.
    lists: CategoryLists,
    /// Categories without a file; each is reported once.
    missing: BTreeSet<String>,
}

/// The rules in force. Readers copy an `Arc`, so a change hardly ever waits for them.
pub struct Guard {
    current: RwLock<Current>,
    lists_dir: PathBuf,
    /// Serial of the policy, for those who wait for a change.
    serials: watch::Sender<Option<u64>>,
    /// Grows by one with every new engine.
    versions: watch::Sender<u32>,
    /// Held from the serial check to the end of the change.
    pub(crate) write: Mutex<()>,
    /// One change of `current` at a time.
    changing: Mutex<()>,
}

impl Guard {
    pub fn new(
        policy: Option<ActivePolicy>,
        layer: Option<StoredLayer>,
        relay_host: Option<String>,
        lists_dir: PathBuf,
    ) -> Self {
        let serial = policy.as_ref().map(|p| p.base.serial);
        let guard = Self {
            current: RwLock::default(),
            lists_dir,
            serials: watch::Sender::new(serial),
            versions: watch::Sender::new(0),
            write: Mutex::new(()),
            changing: Mutex::new(()),
        };
        guard.change(|c| {
            c.policy = policy.map(Arc::new);
            c.layer = layer.map(Arc::new);
            c.relay_host = relay_host;
        });
        guard
    }

    pub fn serials(&self) -> watch::Receiver<Option<u64>> {
        self.serials.subscribe()
    }

    /// Changes the inputs and builds the engine again in one step.
    fn change(&self, set: impl FnOnce(&mut Current)) {
        let _one = lock(&self.changing);
        let mut current = self.read().clone();
        set(&mut current);
        self.load_lists(&mut current);
        let layer = current.layer.as_ref().map(|l| &l.layer);
        let build = |p: &Arc<ActivePolicy>| {
            let relay = current.relay_host.as_deref();
            let engine = Engine::with_categories(&p.base, layer, relay, &current.lists);
            Arc::new(engine)
        };
        let engine = current.policy.as_ref().map(build);
        current.engine = engine;
        // Nobody waits for the files and the engine, only for this line.
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = current;
        self.versions.send_modify(|v| *v = v.wrapping_add(1));
    }

    /// Keeps the lists that the policy uses in memory, and only those. A category without a
    /// usable file counts as empty (5.4.5).
    fn load_lists(&self, current: &mut Current) {
        let levels = current.policy.as_ref();
        let levels = levels.map(|p| p.base.settings.guard.categories.clone());
        let mut wanted = levels.unwrap_or_default();
        wanted.retain(|_, level| *level != CategoryLevel::Off);
        current.lists.retain(|name, _| wanted.contains_key(name));
        current.missing.retain(|name| wanted.contains_key(name));
        for name in wanted.into_keys() {
            if current.lists.contains_key(&name) {
                continue;
            }
            match lists::load(&self.lists_dir, &name) {
                Ok(list) => {
                    current.missing.remove(&name);
                    current.lists.insert(name, list);
                }
                Err(e) => {
                    if current.missing.insert(name.clone()) {
                        tracing::warn!("list of {name}: {e:#}");
                    }
                }
            }
        }
    }

    /// The file of a list is new.
    pub(crate) fn list_changed(&self, name: &str) {
        self.change(|c| {
            c.lists.remove(name);
        });
    }

    /// Changes together with the engine.
    pub fn versions(&self) -> watch::Receiver<u32> {
        self.versions.subscribe()
    }

    fn replace(&self, policy: ActivePolicy) {
        let serial = policy.base.serial;
        self.change(|c| c.policy = Some(Arc::new(policy)));
        self.serials.send_replace(Some(serial));
    }

    pub(crate) fn set_relay(&self, host: Option<String>) {
        if self.read().relay_host != host {
            self.change(|c| c.relay_host = host);
        }
    }

    pub(crate) fn set_layer(&self, layer: Option<StoredLayer>) {
        self.change(|c| c.layer = layer.map(Arc::new));
    }

    fn read(&self) -> RwLockReadGuard<'_, Current> {
        self.current.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn policy(&self) -> Option<Arc<ActivePolicy>> {
        self.read().policy.clone()
    }

    pub fn layer(&self) -> Option<Arc<StoredLayer>> {
        self.read().layer.clone()
    }

    /// `None` until the first policy arrives.
    pub fn engine(&self) -> Option<Arc<Engine>> {
        self.read().engine.clone()
    }

    /// The first few categories of the policy without a list; the teacher sends them again.
    pub fn lists_missing(&self) -> Vec<String> {
        self.read().missing.iter().take(5).cloned().collect()
    }

    pub fn serial(&self) -> Option<u64> {
        self.read().policy.as_ref().map(|p| p.base.serial)
    }

    pub fn policy_id(&self) -> String {
        let current = self.read();
        let policy = current.policy.as_ref();
        policy.map(|p| p.doc.short_id()).unwrap_or_default()
    }
}

fn bad(msg: impl Into<String>) -> CmdError {
    CmdError::new(ErrCode::BadRequest, msg)
}

fn conflict(stored: u64) -> CmdError {
    let mut err = CmdError::new(ErrCode::Conflict, "a newer document is stored");
    err.extra.insert("stored_serial".into(), stored.into());
    err
}

pub(crate) fn room(app: &App) -> Result<Arc<RoomDoc>, CmdError> {
    app.room()
        .ok_or_else(|| CmdError::new(ErrCode::NotPaired, "no room"))
}

// ---- base policy ----

/// Reads the stored policy and checks it again; the one before it is better than none. A damaged
/// file is set aside, one of a later version waits for that version.
pub fn load_policy(data_dir: &Path, room: &RoomDoc) -> Option<ActivePolicy> {
    let file = state_file(data_dir, POLICY_BASE_FILE);
    let doc = read_json_opt::<SignedDoc>(&file).ok().flatten();
    let newer = doc.is_some_and(|doc| doc.verify_sig() && is_newer_policy(&doc));
    if newer {
        tracing::error!("the policy is of a later version");
    }
    let now = || (!newer).then(|| read_policy(&file, room)).flatten();
    now().or_else(|| read_policy(&state_file(data_dir, POLICY_PREV_FILE), room))
}

fn read_policy(path: &Path, room: &RoomDoc) -> Option<ActivePolicy> {
    load_or_mark_bad(path, |path| {
        let Some(doc) = read_json_opt::<SignedDoc>(path)? else {
            return Ok(None);
        };
        if doc.kind != DocKind::PolicyBase {
            bail!("not a policy");
        }
        let base: BasePolicy = doc.payload()?;
        // Revoked permits do not take back what was accepted before.
        let signer = SignerCheck {
            org_pk: &room.org_pk,
            room_id: Some(room.room_id),
            revoked: &[],
        };
        // The limits may have become narrower since it was accepted.
        signer.stored_admin(&doc, base.issued_ms)?;
        if base.room_id != room.room_id {
            bail!("policy of another room");
        }
        Ok(Some(ActivePolicy { doc, base }))
    })
}

pub async fn policy_put(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let doc = parse::<DocArgs>(args)?.doc;
    let room = room(app)?;
    if doc.kind != DocKind::PolicyBase {
        return Err(bad("not a policy"));
    }
    if !doc.verify_sig() {
        return Err(bad("bad_signature"));
    }
    if is_newer_policy(&doc) {
        return Err(CmdError::new(ErrCode::Unsupported, "policy format"));
    }
    let base: BasePolicy = doc.payload().map_err(|e| bad(e.to_string()))?;
    let signer = SignerCheck {
        org_pk: &room.org_pk,
        room_id: Some(room.room_id),
        revoked: &app.revoked().revoked,
    };
    signer
        .new_admin(&doc, base.issued_ms, app.clock.now_ms())
        .map_err(|e| CmdError::new(ErrCode::Forbidden, e.code()))?;
    base.validate().map_err(|e| bad(e.0))?;
    if base.room_id != room.room_id {
        return Err(bad("room_id"));
    }
    let by_org = doc.signer == room.org_pk;
    let serial = base.serial;

    // The signer may be somebody else than the one who brought it.
    let signer = doc
        .chain
        .first()
        .and_then(|p| p.payload::<PermitDoc>().ok());
    let detail = json!({
        "serial": serial,
        "by": ctx.holder_name,
        "permit": ctx.serial,
        "signer": signer.map(|p| p.serial),
    });

    let state = app.clone();
    blocking(move || Ok::<_, String>(accept_policy(&state, ActivePolicy { doc, base }, by_org)))
        .await??;
    app.db.log_event("policy", None, Some(&detail));
    app.ensure.notify_one();
    app.desktop.wake.notify_one();
    {
        let inner = app.inner();
        if inner.locked {
            app.send_lock(&inner);
        }
    }
    data(&SerialData { serial })
}

fn accept_policy(app: &App, policy: ActivePolicy, by_org: bool) -> Result<(), CmdError> {
    let guard = &app.guard;
    let _write = lock(&guard.write);
    let serial = policy.base.serial;
    let stored = guard.serial();
    check_serial(serial, stored, by_org).map_err(|e| match e {
        SerialError::Conflict => conflict(stored.unwrap_or(0)),
        e => bad(e.to_string()),
    })?;
    let bytes = serde_json::to_vec(&policy.doc).map_err(CmdError::internal)?;
    let file = state_file(&app.cfg.data_dir, POLICY_BASE_FILE);
    if let Some(old) = guard.policy() {
        let old = serde_json::to_vec(&old.doc).map_err(CmdError::internal)?;
        atomic_write(&state_file(&app.cfg.data_dir, POLICY_PREV_FILE), &old)
            .map_err(CmdError::internal)?;
    }
    atomic_write(&file, &bytes).map_err(CmdError::internal)?;
    let fail_mode = policy.base.settings.guard.fail_mode;
    if let Err(e) = store_fail_mode(&app.cfg.data_dir, fail_mode) {
        tracing::error!("fail_mode: {e}");
    }
    guard.replace(policy);
    // Old answers must not outlive a change of the rules.
    app.flush.notify_one();
    tracing::info!(serial, "policy accepted");
    app.resend_ui_state();
    app.changed();
    Ok(())
}

pub fn policy_get(app: &App) -> PolicyGetData {
    PolicyGetData {
        doc: app.guard.policy().map(|p| p.doc.clone()),
    }
}

// ---- revoked permits ----

/// Contents of `state\revoked.json`.
#[derive(Debug, Clone, Default)]
pub struct Revocations {
    pub serial: u64,
    /// Oldest first; it only grows, up to `REVOKED_SET_MAX`.
    pub revoked: Vec<Uuid>,
    pub doc: Option<SignedDoc>,
}

#[derive(Serialize, Deserialize)]
struct RevokedFile {
    org_pk: Pk,
    serial: u64,
    revoked: Vec<Uuid>,
    doc: Option<SignedDoc>,
}

/// The list of another organization counts as empty.
pub fn load_revocations(data_dir: &Path, org_pk: &Pk) -> Revocations {
    let path = state_file(data_dir, REVOKED_FILE);
    let stored = load_or_mark_bad(&path, |path| Ok(read_json_opt::<RevokedFile>(path)?))
        .filter(|file| file.org_pk == *org_pk)
        .map(|file| Revocations {
            serial: file.serial,
            revoked: file.revoked,
            doc: file.doc,
        })
        .unwrap_or_default();
    // A computer that was just installed got the list with its room.
    let room = read_json_opt::<RoomFileDoc>(&state_file(data_dir, ROOM_FILE));
    let Some(doc) = room.ok().flatten().and_then(|room| room.revocations) else {
        return stored;
    };
    let signed = doc.kind == DocKind::Revocations && doc.signer == *org_pk && doc.verify_sig();
    let list = doc.payload::<RevocationsDoc>().ok().filter(|_| signed);
    let Some(list) = list.filter(|list| list.serial > stored.serial) else {
        return stored;
    };
    store_revocations(data_dir, org_pk, &stored, doc, &list).unwrap_or_else(|e| {
        tracing::error!("list of the room file: {e}");
        stored
    })
}

/// Adds a newer list to the stored one.
fn store_revocations(
    data_dir: &Path,
    org_pk: &Pk,
    stored: &Revocations,
    doc: SignedDoc,
    list: &RevocationsDoc,
) -> linor_core::error::Result<Revocations> {
    let mut revoked = stored.revoked.clone();
    merge_revoked(&mut revoked, &list.revoked, REVOKED_SET_MAX);
    let file = RevokedFile {
        org_pk: org_pk.clone(),
        serial: list.serial,
        revoked,
        doc: Some(doc),
    };
    let bytes = serde_json::to_vec(&file)?;
    atomic_write(&state_file(data_dir, REVOKED_FILE), &bytes)?;
    tracing::info!(
        serial = file.serial,
        total = file.revoked.len(),
        "revocations accepted"
    );
    Ok(Revocations {
        serial: file.serial,
        revoked: file.revoked,
        doc: file.doc,
    })
}

/// Adds new serials; the oldest ones leave a full set.
fn merge_revoked(set: &mut Vec<Uuid>, new: &[Uuid], max: usize) {
    for serial in new {
        if !set.contains(serial) {
            set.push(*serial);
        }
    }
    let extra = set.len().saturating_sub(max);
    set.drain(..extra);
}

pub async fn revocations_put(app: &Arc<App>, args: Value) -> Reply {
    let doc = parse::<DocArgs>(args)?.doc;
    let org_pk = room(app)?.org_pk.clone();
    if doc.kind != DocKind::Revocations {
        return Err(bad("not a revocation list"));
    }
    if doc.signer != org_pk || !doc.verify_sig() {
        return Err(CmdError::new(
            ErrCode::Forbidden,
            "not signed by the organization",
        ));
    }
    let list: RevocationsDoc = doc.payload().map_err(|e| bad(e.to_string()))?;
    if list.revoked.len() > REVOKED_DOC_MAX {
        return Err(bad("revoked"));
    }
    let serial = list.serial;
    let app = app.clone();
    blocking(move || Ok::<_, String>(accept_revocations(&app, &org_pk, doc, &list))).await??;
    data(&SerialData { serial })
}

fn accept_revocations(
    app: &App,
    org_pk: &Pk,
    doc: SignedDoc,
    list: &RevocationsDoc,
) -> Result<(), CmdError> {
    let _write = lock(&app.guard.write);
    let stored = app.revoked();
    if list.serial <= stored.serial {
        return Err(conflict(stored.serial));
    }
    let new = store_revocations(&app.cfg.data_dir, org_pk, &stored, doc, list);
    let new = new.map_err(CmdError::internal)?;
    app.revocations.send_replace(Arc::new(new));
    app.changed();
    Ok(())
}

pub fn revocations_get(app: &App, args: RevocationsGetArgs) -> RevocationsGetData {
    let stored = app.revoked();
    RevocationsGetData {
        serial: stored.serial,
        doc: stored.doc.clone().filter(|_| stored.serial > args.have),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revoked_set_grows_and_drops_the_oldest() {
        let ids: Vec<Uuid> = (0..6).map(|_| Uuid::new_v4()).collect();
        let mut set = ids[..3].to_vec();
        merge_revoked(&mut set, &[ids[1], ids[3]], 5);
        assert_eq!(set, ids[..4]);
        merge_revoked(&mut set, &ids[4..], 5);
        assert_eq!(set, ids[1..]);
    }
}
