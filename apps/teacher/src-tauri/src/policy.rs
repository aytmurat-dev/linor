//! Internet rules of a room: draft, import, publication and delivery (Stage 2.7).

use crate::agents::admin_ask;
use crate::app::App;
use crate::db::{ForeignPolicy, PolicyRow, Published, ACTIVE, M_ORG_NAME};
use crate::engine::{active_rows, Link, LAN_ONLY};
use crate::error::{AppError, Result};
use crate::lesson::ActionResult;
use crate::link::open;
use crate::lists;
use crate::lists::ListInfo;
use crate::org::admin_sign;
use crate::revocations;
use crate::screens::lock;
use linor_core::consts::{
    ALPN_SESSION, APPLOCKER_OK, EXT_ID_CHROME, EXT_ID_EDGE, MAX_JSON_FRAME, ORG_KEY_FILE,
    POLICY_MAX_RULES, PROBLEM_ADMIN, RPC_TIMEOUT_MS, SERIAL_MAX,
};
use linor_core::crypto::Pk;
use linor_core::doc::{check_serial, DocKind, PermitDoc, SerialError, SignedDoc};
use linor_core::lists::parse_rules;
use linor_core::permit::SignerCheck;
use linor_core::policy::base::{needed_format, ApplockerMode, CategoryLevel, PolicySettings};
use linor_core::policy::{normalize_rule, valid_exe, BasePolicy, Rule};
use linor_core::proto::{DocArgs, ErrCode, PolicyGetData, SerialData};
use linor_core::time::now_ms;
use linor_net::rpc::{RpcClient, RpcError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::{Arc, PoisonError};
use std::time::Duration;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

const QUEUE_EVERY: Duration = Duration::from_secs(30);
/// Far more than `POLICY_MAX_RULES` lines need, also with comments.
const IMPORT_MAX_BYTES: u64 = 16 * 1024 * 1024;

/// Room for the other fields of the `policy.put` request.
pub const REQUEST_EXTRA: usize = 1024;

/// Refusal of a document signed by a deputy administrator (D.8). It comes as the text of `bad_request`.
const SERIAL_JUMP: &str = "serial_jump";

// ---- draft ----

pub fn normalize(text: &str) -> Result<String> {
    normalize_rule(text)
        .map(|rule| rule.to_string())
        .map_err(|_| AppError::new("bad_rule"))
}

/// Browsers without the policies of the room; the same set as `SETS.browsers` of the page.
const OTHER_BROWSERS: [&str; 5] = [
    "brave.exe",
    "browser.exe",
    "opera.exe",
    "tor.exe",
    "vivaldi.exe",
];

/// Draft of a new room. The setting for the extension waits until both stores have it (5.5.7).
pub fn new_draft() -> PolicySettings {
    let mut draft = PolicySettings::default();
    let around = ["bypass", "doh"].map(|name| (name.to_owned(), CategoryLevel::Hard));
    draft.guard.categories.extend(around);
    draft.apps.deny_exe = OTHER_BROWSERS.map(str::to_owned).into();
    draft.browser.force_extension = EXTENSION_READY;
    draft
}

/// The extension has its identifiers from both stores.
pub const EXTENSION_READY: bool = !EXT_ID_CHROME.is_empty() && !EXT_ID_EDGE.is_empty();

/// What the sheet needs besides the draft.
#[derive(Debug, Serialize)]
pub struct Options {
    lists: Vec<ListInfo>,
    extension_ready: bool,
    applocker_ok: bool,
    freeze_ok: bool,
}

pub fn options(app: &App) -> Result<Options> {
    app.admin.check()?;
    Ok(Options {
        lists: app.lists.list(),
        extension_ready: EXTENSION_READY,
        applocker_ok: APPLOCKER_OK,
        freeze_ok: app.freeze_ok,
    })
}

/// Name of a program file as the policy stores it.
pub fn normalize_exe(text: &str) -> Result<String> {
    let name = text.trim().to_lowercase();
    if valid_exe(&name) {
        Ok(name)
    } else {
        Err(AppError::new("bad_exe"))
    }
}

/// Full path of a folder with `\\` at its end.
pub fn normalize_folder(text: &str) -> Result<String> {
    let path = format!("{}\\", text.trim().trim_end_matches('\\'));
    let mut settings = PolicySettings::default();
    settings.apps.allow_paths = vec![path.clone()];
    let checked = settings.validate();
    checked.map_err(|_| AppError::new("bad_folder"))?;
    Ok(path)
}

fn validate(settings: &PolicySettings) -> Result<()> {
    settings
        .validate()
        .map_err(|e| AppError::new("bad_policy").with("field", e.0))
}

pub fn set_draft(app: &App, room_id: Uuid, draft: &PolicySettings) -> Result<()> {
    app.admin.touch()?;
    validate(draft)?;
    if !APPLOCKER_OK && draft.apps.applocker != ApplockerMode::Off {
        return Err(AppError::new("applocker_not_ready"));
    }
    app.db.set_draft(room_id, draft)
}

pub fn copy_from(app: &App, room_id: Uuid, from: Uuid) -> Result<()> {
    app.admin.touch()?;
    app.db.set_draft(room_id, &app.db.policy(from)?.draft)
}

// ---- import ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum List {
    Hard,
    Block,
    Allow,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Imported {
    /// New rules in the order of the file.
    pub rules: Vec<String>,
    pub duplicates: usize,
    pub bad: usize,
    /// Numbers of the first of them.
    pub bad_lines: Vec<usize>,
}

const BAD_LINES: usize = 10;

fn import(text: &str, list: List, existing: &[String]) -> Result<Imported> {
    let mut known: HashSet<String> = existing.iter().cloned().collect();
    let mut done = Imported::default();
    for (line, rule) in parse_rules(text) {
        match rule {
            // Rules of the allow list have no path (F.1).
            Ok(rule) if list != List::Allow || !rule.is_path() => {
                let rule = Rule::to_string(&rule);
                if known.insert(rule.clone()) {
                    done.rules.push(rule);
                } else {
                    done.duplicates += 1;
                }
            }
            _ => {
                done.bad += 1;
                if done.bad_lines.len() < BAD_LINES {
                    done.bad_lines.push(line);
                }
            }
        }
    }
    if known.len() > POLICY_MAX_RULES {
        return Err(AppError::new("too_many_rules").with("max", POLICY_MAX_RULES));
    }
    Ok(done)
}

pub fn import_file(path: &Path, list: List, existing: &[String]) -> Result<Imported> {
    if std::fs::metadata(path).map_err(AppError::file)?.len() > IMPORT_MAX_BYTES {
        return Err(AppError::new("too_large"));
    }
    let bytes = std::fs::read(path).map_err(AppError::file)?;
    import(&String::from_utf8_lossy(&bytes), list, existing)
}

// ---- publication ----

/// The policy that the computers of the room should have; also for the room page.
pub fn published(app: &App, room_id: Uuid) -> Result<Option<BasePolicy>> {
    let published = app.db.policy(room_id)?.published;
    Ok(published.map(|p| p.doc.payload()).transpose()?)
}

/// Signs the draft with the next serial and stores it. `theirs` becomes the draft first.
fn sign_draft(app: &App, room_id: Uuid, theirs: Option<PolicySettings>) -> Result<()> {
    app.admin.touch()?;
    let gate = &app.engine.publish_gate;
    let _gate = gate.lock().unwrap_or_else(PoisonError::into_inner);
    let mut row = app.db.policy(room_id)?;
    let adopted = theirs.is_some();
    row.draft = theirs.unwrap_or(row.draft);
    let lists = app.lists.used(&row.draft);
    sign(app, room_id, row, lists, adopted)
}

/// Signs the published policies whose signer has no permit any more, or a newer one: a new
/// computer would refuse them and stay without any rules (H01-03).
pub fn sign_again(app: &App) {
    let one = |room_id| -> Result<()> {
        let gate = &app.engine.publish_gate;
        let _gate = gate.lock().unwrap_or_else(PoisonError::into_inner);
        let mut row = app.db.policy(room_id)?;
        let Some(doc) = row.published.as_ref().map(|p| p.doc.clone()) else {
            return Ok(());
        };
        let newer = app.db.foreign_policy(room_id)?;
        let newer =
            newer.is_some_and(|f| row.published.as_ref().is_some_and(|p| f.serial > p.serial));
        if newer || !signer_gone(app, &doc)? {
            return Ok(());
        }
        // Not the draft: nobody has asked to publish that.
        let policy: BasePolicy = doc.payload()?;
        row.draft = policy.settings;
        sign(app, room_id, row, policy.lists, false)?;
        tracing::info!(room = %room_id, "the policy is signed again");
        Ok(())
    };
    let rooms = app.db.rooms().unwrap_or_default();
    for room in rooms {
        if let Err(e) = one(room.room_id) {
            tracing::error!(room = %room.room_id, "the policy is not signed again: {e}");
        }
    }
}

fn signer_gone(app: &App, doc: &SignedDoc) -> Result<bool> {
    let Some(permit) = doc.chain.first() else {
        return Ok(false);
    };
    let permit: PermitDoc = permit.payload()?;
    let mine = app.db.my_permit()?;
    let mine = mine.map(|m| m.payload::<PermitDoc>()).transpose()?;
    let renewed = mine.is_some_and(|m| m.admin_pk == permit.admin_pk && m.serial != permit.serial);
    Ok(renewed || now_ms() > permit.not_after_ms || revocations::is_revoked(app, permit.serial)?)
}

fn sign(
    app: &App,
    room_id: Uuid,
    row: PolicyRow,
    lists: BTreeMap<String, String>,
    adopted: bool,
) -> Result<()> {
    let own = row.published.map_or(0, |p| p.serial);
    let foreign = app.db.foreign_policy(room_id)?;
    // Written down before the limit existed: a serial that no computer would have accepted.
    let foreign = foreign.filter(|f| fits(f.serial, Some(own), f.permit.is_none()));
    let foreign = foreign.map_or(0, |f| f.serial);
    let policy = BasePolicy {
        format: needed_format(&row.draft),
        serial: own.max(foreign) + 1,
        room_id,
        issued_ms: now_ms(),
        lists,
        settings: row.draft,
    };
    if policy.serial > SERIAL_MAX {
        return Err(AppError::internal("no serials are left"));
    }
    validate(&policy.settings)?;
    let doc = admin_sign(app, DocKind::PolicyBase, &policy)?;
    // A larger request cannot be sent, which would look like a network error for ever.
    if serde_json::to_vec(&doc)?.len() + REQUEST_EXTRA > MAX_JSON_FRAME {
        return Err(AppError::new("too_large"));
    }
    let draft = adopted.then_some(&policy.settings);
    app.db.set_published(room_id, policy.serial, &doc, draft)?;
    app.db.mark_changed()?;
    app.db.audit(
        "policy_publish",
        Some(&room_id.to_string()),
        Some(&policy.serial.to_string()),
    )
}

// ---- two administrators (8.1.7) ----

/// Computers that are asked for their policy before a publication. One of them may have been
/// switched off when the other administrator published.
const ASKED: usize = 3;

/// Looks for a policy that another administrator published. `Err`: the person has to choose.
async fn check_elsewhere(app: &App, room_id: Uuid) -> Result<()> {
    app.admin.touch()?;
    let online = active_rows(app, room_id)?.into_iter();
    let online = online.filter(|r| app.engine.address(&r.agent_pk).is_ok());
    let answers = online.take(ASKED).map(|row| async move {
        let wait = Duration::from_millis(RPC_TIMEOUT_MS);
        let answer = admin_ask(app, &row.agent_pk, "policy.get", &json!({}), wait).await;
        answer
            .inspect_err(|e| tracing::info!(agent = %row.agent_pk, "policy.get: {e}"))
            .map(|data: PolicyGetData| data.doc)
            .ok()
            .flatten()
    });
    let answers = futures_util::future::join_all(answers).await;
    let ours = app.db.policy(room_id)?.published;
    let serial = ours.as_ref().map_or(0, |p| p.serial);
    let mut newest: Option<(ForeignPolicy, SignedDoc)> = None;
    for doc in answers.into_iter().flatten() {
        if ours.as_ref().is_some_and(|p| p.doc == doc) {
            continue;
        }
        if let Some(theirs) = foreign(app, room_id, &doc)? {
            if newest
                .as_ref()
                .is_none_or(|(n, _)| n.serial < theirs.serial)
            {
                newest = Some((theirs, doc));
            }
        }
    }
    let mut elsewhere = lock(&app.engine.elsewhere);
    elsewhere.remove(&room_id);
    if let Some((theirs, doc)) = newest {
        app.db.raise_foreign_policy(room_id, &theirs)?;
        if theirs.serial >= serial && !signer_left(app, &doc)? {
            elsewhere.insert(room_id, doc);
        }
    }
    match app.db.foreign_policy(room_id)? {
        // Every publication of ours takes a higher serial.
        Some(theirs) if theirs.serial >= serial => {
            let can_accept = elsewhere.contains_key(&room_id);
            let error = AppError::new("policy_changed_elsewhere").with("name", theirs.name);
            Err(error.with("can_accept", can_accept))
        }
        _ => Ok(()),
    }
}

/// The administrator who signed the document has lost the permit.
fn signer_revoked(app: &App, policy: &ForeignPolicy) -> Result<bool> {
    match policy.permit {
        Some(permit) => revocations::is_revoked(app, permit),
        None => Ok(false),
    }
}

/// The same for a document in hand; also when the permit is over.
fn signer_left(app: &App, doc: &SignedDoc) -> Result<bool> {
    let Some(permit) = doc.chain.first() else {
        return Ok(false);
    };
    let permit: PermitDoc = permit.payload()?;
    Ok(now_ms() > permit.not_after_ms || revocations::is_revoked(app, permit.serial)?)
}

/// The same limit as on the computers (D.8): one document of an administrator must not use up
/// the serials (V12S-02). The organization key may take any.
fn fits(serial: u64, known: Option<u64>, by_org: bool) -> bool {
    !matches!(
        check_serial(serial, known.filter(|k| *k > 0), by_org),
        Err(SerialError::Jump)
    )
}

/// Takes the policy that stopped the last publication.
pub fn accept_elsewhere(app: &App, room_id: Uuid) -> Result<()> {
    app.admin.touch()?;
    let doc = lock(&app.engine.elsewhere).remove(&room_id);
    let doc = doc.ok_or_else(|| AppError::new("not_found"))?;
    // Signed by us, so that it does not depend on the permit of the other administrator.
    let theirs: BasePolicy = doc.payload()?;
    sign_draft(app, room_id, Some(theirs.settings))
}

/// Publishes the draft and sends it to the computers that are online. Without `force` it stops
/// when another administrator was faster.
pub async fn publish(app: &App, room_id: Uuid, force: bool) -> Result<Vec<ActionResult>> {
    if !force {
        check_elsewhere(app, room_id).await?;
    }
    sign_draft(app, room_id, None)?;
    let rows = active_rows(app, room_id)?;
    let calls = rows
        .into_iter()
        // A computer that is connected over the internet answers `lan_only`.
        .filter(|r| !matches!(app.engine.address(&r.agent_pk), Err(e) if e.code == "offline"))
        .map(|r| async move {
            let result = deliver(app, &r.agent_pk, room_id).await;
            ActionResult {
                agent_pk: r.agent_pk,
                error: result.err().map(|e| e.code),
            }
        });
    Ok(futures_util::future::join_all(calls).await)
}

// ---- delivery ----

/// Sends the published policy to one computer and remembers the outcome.
async fn deliver(app: &App, pk: &Pk, room_id: Uuid) -> Result<()> {
    let Some(sent) = app.db.policy(room_id)?.published else {
        return Ok(());
    };
    let refused = |e: AppError| {
        app.policy_refused.add(pk, sent.serial, &e);
        Err(e)
    };
    match exchange(app, pk, &sent.doc).await {
        Ok(None) => app.db.set_base_serial(pk, room_id, sent.serial),
        Ok(Some(found)) => {
            if settle(app, pk, room_id, &found)? {
                Ok(())
            } else {
                refused(AppError::new(ErrCode::Conflict.as_str()))
            }
        }
        // Tried again in the next cycle.
        Err(e) if e.is_network() || e.code == LAN_ONLY => Err(e),
        Err(e) => refused(e),
    }
}

/// `None` when the computer accepted `doc`; otherwise the newer document that it keeps.
async fn exchange(app: &App, pk: &Pk, doc: &SignedDoc) -> Result<Option<SignedDoc>> {
    let addr = app.engine.address(pk)?;
    let (rpc, _) = open(app, pk, addr, ALPN_SESSION).await?;
    let result = put(&rpc, doc).await;
    rpc.close();
    result
}

async fn put(rpc: &RpcClient, doc: &SignedDoc) -> Result<Option<SignedDoc>> {
    let args = DocArgs { doc: doc.clone() };
    match rpc.call::<SerialData>("policy.put", &args).await {
        Ok(_) => Ok(None),
        Err(RpcError::Remote {
            code: ErrCode::Conflict,
            ..
        }) => {
            let stored: PolicyGetData = rpc.call("policy.get", &json!({})).await?;
            let conflict = || AppError::new(ErrCode::Conflict.as_str());
            stored.doc.map(Some).ok_or_else(conflict)
        }
        Err(RpcError::Remote {
            code: ErrCode::BadRequest,
            msg,
            ..
        }) if msg == SERIAL_JUMP => Err(AppError::new(SERIAL_JUMP)),
        Err(e) => Err(e.into()),
    }
}

/// Looks at the document found on a computer after a conflict. Returns true when it is ours.
fn settle(app: &App, pk: &Pk, room_id: Uuid, found: &SignedDoc) -> Result<bool> {
    // Read again: a newer publication may have been faster.
    let ours = app.db.policy(room_id)?.published;
    if let Some(ours) = ours.as_ref().filter(|p| p.doc == *found) {
        app.db.set_base_serial(pk, room_id, ours.serial)?;
        return Ok(true);
    }
    if let Some(theirs) = foreign(app, room_id, found)? {
        app.db.raise_foreign_policy(room_id, &theirs)?;
        // With our serial it would look like ours after the next start.
        let twin = ours.is_some_and(|p| p.serial == theirs.serial);
        app.db
            .set_base_serial(pk, room_id, theirs.serial - u64::from(twin))?;
    }
    Ok(false)
}

/// Serial and signer of a policy published from another application. A document that no
/// administrator signed must not move our serials.
pub fn foreign(app: &App, room_id: Uuid, doc: &SignedDoc) -> Result<Option<ForeignPolicy>> {
    let Some(org_pk) = app.org_pk()? else {
        return Ok(None);
    };
    let Ok(policy) = doc.payload::<BasePolicy>() else {
        return Ok(None);
    };
    let signer = SignerCheck {
        org_pk: &org_pk,
        room_id: Some(room_id),
        revoked: &[],
    };
    if doc.kind != DocKind::PolicyBase
        || policy.room_id != room_id
        || policy.serial > SERIAL_MAX
        || signer.stored_admin(doc, policy.issued_ms).is_err()
    {
        tracing::warn!("a computer holds a policy without a valid signature");
        return Ok(None);
    }
    // A document of the organization key has no permit: its owner is the organization.
    let (name, permit) = match doc.chain.first() {
        Some(permit) => {
            let permit: PermitDoc = permit.payload()?;
            (permit.holder_name, Some(permit.serial))
        }
        None => (app.db.meta(M_ORG_NAME)?.unwrap_or_default(), None),
    };
    // Also of a revoked one: the next publication has to be above it.
    let known = crate::known::policy_serial(app, room_id)?;
    let foreign = app.db.foreign_policy(room_id)?.map_or(0, |f| f.serial);
    if !fits(policy.serial, Some(known.max(foreign)), permit.is_none()) {
        tracing::warn!(
            name,
            serial = policy.serial,
            "the serial of a policy is too far"
        );
        return Ok(None);
    }
    Ok(Some(ForeignPolicy {
        serial: policy.serial,
        name,
        permit,
    }))
}

fn refusal(app: &App, pk: &Pk, published: &Published) -> Option<String> {
    app.policy_refused.code(pk, published.serial)
}

/// One cycle of the queue: online computers of all rooms with an older policy.
pub async fn send_waiting(app: &App) -> Result<()> {
    let agents = app.db.agents()?;
    let mut waiting = Vec::new();
    for room in app.db.rooms()? {
        let Some(published) = app.db.policy(room.room_id)?.published else {
            continue;
        };
        waiting.extend(agents.iter().filter(|a| {
            a.room_id == room.room_id
                && a.state == ACTIVE
                && a.base_serial < published.serial
                && app.engine.address(&a.agent_pk).is_ok()
                && !app.policy_refused.holds(&a.agent_pk, published.serial)
        }));
    }
    let calls = waiting.into_iter().map(|a| async move {
        match deliver(app, &a.agent_pk, a.room_id).await {
            Ok(()) => tracing::info!(agent = %a.agent_pk, "policy delivered"),
            Err(e) => tracing::info!(agent = %a.agent_pk, "policy not delivered: {e}"),
        }
    });
    futures_util::future::join_all(calls).await;
    Ok(())
}

/// Works also while the administration section is closed: the documents are signed already.
pub async fn queue_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(QUEUE_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if let Err(e) = send_waiting(&app).await {
            tracing::error!("policy queue: {e}");
        }
    }
}

// ---- state for the sheet ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PcPolicy {
    /// Nothing is published for the room yet.
    None,
    Current,
    Queued,
    Offline,
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PcPolicyInfo {
    pub agent_pk: Pk,
    pub pc_name: String,
    pub state: PcPolicy,
    pub serial: u64,
    pub error: Option<String>,
    /// Category lists that the computer does not have yet: their sites are open there.
    pub lists: Vec<String>,
    /// Why they are not there.
    pub lists_error: Option<String>,
    /// The student is an administrator there, so nothing of Windows is restricted.
    pub student_admin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PolicyStatus {
    pub published_serial: u64,
    pub published_ms: Option<i64>,
    /// Places where the draft differs from the published policy; 0 before the first one.
    pub changes: usize,
    /// The draft differs from the published policy.
    pub unpublished: bool,
    /// Name of another administrator whose policy is newer than ours.
    pub foreign: Option<String>,
    /// When it was published; known while that policy is at hand.
    pub foreign_ms: Option<i64>,
    /// That administrator has lost the permit (8.2.4).
    pub foreign_revoked: bool,
    /// That policy is at hand after a publication that it stopped.
    pub can_accept: bool,
    /// A computer accepts only a policy signed with the organization key.
    pub serial_jump: bool,
    pub has_org_key: bool,
    pub pcs: Vec<PcPolicyInfo>,
}

/// How many values are different; in a list the ones that were added or taken away.
fn differences(old: &Value, new: &Value) -> usize {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            let keys: BTreeSet<_> = old.keys().chain(new.keys()).collect();
            let of = |map: &serde_json::Map<String, Value>, key| map.get(key).cloned();
            keys.into_iter()
                .map(|k| {
                    let (old, new) = (of(old, k), of(new, k));
                    differences(&old.unwrap_or_default(), &new.unwrap_or_default())
                })
                .sum()
        }
        (Value::Array(old), Value::Array(new)) => {
            let gone = old.iter().filter(|v| !new.contains(v)).count();
            gone + new.iter().filter(|v| !old.contains(v)).count()
        }
        _ => usize::from(old != new),
    }
}

pub fn status(app: &App, room_id: Uuid) -> Result<PolicyStatus> {
    app.admin.check()?;
    let row = app.db.policy(room_id)?;
    let current = published(app, room_id)?;
    let serial = row.published.as_ref().map_or(0, |p| p.serial);
    let sent = app.db.list_sync(|_| true)?;
    let admins: HashSet<Pk> = {
        let state = app.engine.state();
        let is_admin = |l: &Link| l.problems.iter().any(|p| p == PROBLEM_ADMIN);
        let links = state.links.iter().filter(|(_, l)| is_admin(l));
        links.map(|(pk, _)| pk.clone()).collect()
    };
    let pcs: Vec<PcPolicyInfo> = active_rows(app, room_id)?
        .into_iter()
        .map(|a| {
            let waiting = current.as_ref();
            let waiting = waiting.map(|p| lists::missing(app, p, &sent, &a.agent_pk));
            let waiting = waiting.unwrap_or_default();
            let refused = row
                .published
                .as_ref()
                .and_then(|p| refusal(app, &a.agent_pk, p))
                // Known also after a restart: a newer policy of another administrator.
                .or_else(|| (a.base_serial > serial).then(|| ErrCode::Conflict.as_str().into()));
            let state = if refused.is_some() {
                PcPolicy::Refused
            } else if serial == 0 {
                PcPolicy::None
            } else if a.base_serial == serial {
                PcPolicy::Current
            } else if app.engine.address(&a.agent_pk).is_ok() {
                PcPolicy::Queued
            } else {
                PcPolicy::Offline
            };
            PcPolicyInfo {
                lists_error: app
                    .list_refused
                    .code(&a.agent_pk, lists::key(&waiting))
                    .filter(|_| !waiting.is_empty()),
                lists: waiting.into_keys().collect(),
                state,
                serial: a.base_serial,
                student_admin: admins.contains(&a.agent_pk),
                error: refused.or_else(|| {
                    let away = state == PcPolicy::Offline && app.engine.over_internet(&a.agent_pk);
                    away.then(|| LAN_ONLY.to_owned())
                }),
                agent_pk: a.agent_pk,
                pc_name: a.pc_name,
            }
        })
        .collect();
    // Every publication of ours takes a higher serial.
    let foreign = app.db.foreign_policy(room_id)?;
    let foreign = foreign.filter(|f| f.serial >= serial);
    let revoked = foreign.as_ref().map(|f| signer_revoked(app, f));
    let settings = |s: &PolicySettings| serde_json::to_value(s);
    let at_hand = match lock(&app.engine.elsewhere).get(&room_id) {
        Some(doc) if foreign.is_some() => Some(doc.payload::<BasePolicy>()?.issued_ms),
        _ => None,
    };
    Ok(PolicyStatus {
        published_ms: current.as_ref().map(|p| p.issued_ms),
        changes: match &current {
            Some(p) => differences(&settings(&p.settings)?, &settings(&row.draft)?),
            None => 0,
        },
        published_serial: serial,
        // Also when a list was imported again: only the signed one goes to the computers.
        unpublished: current
            .is_none_or(|p| p.settings != row.draft || p.lists != app.lists.used(&row.draft)),
        can_accept: at_hand.is_some(),
        foreign_ms: at_hand,
        foreign_revoked: revoked.transpose()?.unwrap_or(false),
        foreign: foreign.map(|f| f.name),
        serial_jump: pcs.iter().any(|p| p.error.as_deref() == Some(SERIAL_JUMP)),
        has_org_key: app.dir.join(ORG_KEY_FILE).exists(),
        pcs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_understands_three_formats() {
        let text = "\u{feff}# comment\r\n! adblock comment\r\n\r\n\
            0.0.0.0 ads.example.com\r\n127.0.0.1\tTracker.example.com # note\r\n\
            ||banner.example.com^\nhttps://www.Example.org/Path/\nknown.uz\n\
            example.org/path\n0.0.0.0 a.uz b.uz\nnot a domain\n@@||x.uz^\n";
        let known = ["known.uz".to_owned()];
        let done = import(text, List::Block, &known).unwrap();
        let rules = [
            "ads.example.com",
            "tracker.example.com",
            "banner.example.com",
            "example.org/path",
        ];
        assert_eq!(done.rules, rules);
        assert_eq!((done.duplicates, done.bad), (2, 3));
        assert_eq!(done.bad_lines, [10, 11, 12]);

        // The allow list takes no paths.
        let done = import(text, List::Allow, &known).unwrap();
        assert_eq!(done.rules, rules[..3]);
        assert_eq!((done.duplicates, done.bad), (1, 5));
    }

    #[test]
    fn import_stops_at_the_limit() {
        let text: String = (0..POLICY_MAX_RULES)
            .map(|n| format!("s{n}.uz\n"))
            .collect();
        assert_eq!(
            import(&text, List::Hard, &[]).unwrap().rules.len(),
            POLICY_MAX_RULES
        );
        let error = import(&text, List::Hard, &["one.more".into()]).unwrap_err();
        assert_eq!(error.code, "too_many_rules");
    }

    #[test]
    fn changes_are_counted() {
        let old = json!({"a": 1, "list": ["x", "y"], "in": {"b": true}});
        let new = json!({"a": 2, "list": ["y", "z"], "in": {"b": true, "c": 1}});
        assert_eq!(differences(&old, &new), 4);
        assert_eq!(differences(&old, &old), 0);
    }

    #[test]
    fn typed_rules() {
        assert_eq!(normalize(" HTTPS://www.a.uz/ ").unwrap(), "a.uz");
        assert_eq!(normalize("a b").unwrap_err().code, "bad_rule");
    }
}
