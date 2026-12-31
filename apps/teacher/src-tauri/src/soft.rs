//! Programs of the student computers (Phase 10): the store of installers, the list of what is
//! installed, and the orders to install and remove.

use crate::agents::admin_ask;
use crate::app::App;
use crate::db::{text, AgentRow, ACTIVE};
use crate::discovery::last_seen;
use crate::engine::by_name;
use crate::error::{AppError, Result};
use crate::link::open;
use crate::rotation::recovery_pk;
use crate::update::{copy_hashed, send_file};
use crate::winget;
use linor_core::consts::{ALPN_ADMIN, SOFT_DIR, SOFT_MAX_BYTES, SOFT_STEPS_MAX, SOFT_TARGETS_MAX};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::doc::{sign_doc, DocKind};
use linor_core::proto::{
    DocArgs, ErrCode, SoftCancelArgs, SoftJobInfo, SoftJobsData, SoftListData, SoftPutArgs,
};
use linor_core::soft::{
    compare_versions, detect, quiet_install, title, valid_args, InstalledProgram, InstallerExt,
    InstallerKind, JobState, Removal, Scope, SoftJob, Step,
};
use linor_core::time::now_ms;
use linor_net::rpc::RpcError;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, Semaphore};
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

/// Deliveries at a time, like the updates.
const PARALLEL: usize = 4;
const LISTS_PARALLEL: usize = 10;
/// The computer reads its registry and the files of the uninstallers.
const LIST_WAIT: Duration = Duration::from_secs(30);
const ASK_WAIT: Duration = Duration::from_secs(10);
/// The computer finishes the file before it answers.
const ANSWER_WAIT: Duration = Duration::from_secs(120);
/// The marks of an installer are in its first part.
const HEAD_BYTES: u64 = 4 << 20;
/// The results are asked for so often while the page is open, and otherwise.
const LOOK_FAST: Duration = Duration::from_secs(2);
const LOOK_SLOW: Duration = Duration::from_secs(30);
const PAGE_OPEN: Duration = Duration::from_secs(6);
/// After a computer that did not take an order.
const RETRY: Duration = Duration::from_secs(20);
const DAY_MS: i64 = 24 * 3_600_000;
const EXPIRE_MS: i64 = 7 * DAY_MS;
const HISTORY_MS: i64 = 30 * DAY_MS;
const NAME_MAX: usize = 200;
const PART: &str = "new.part";

// ---- what is stored ----

/// An installer in `soft\`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub item_id: Uuid,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub winget_id: Option<String>,
    pub sha256: String,
    pub size: u64,
    pub ext: InstallerExt,
    pub kind: InstallerKind,
    /// `None`: the administrator has to say how it installs without a window.
    pub args: Option<String>,
    pub ok_codes: Vec<i32>,
    /// `None`: nobody has signed the file.
    pub signer: Option<String>,
    /// Installers that have to run before it.
    pub needs: Vec<Uuid>,
    /// One computer has installed it, so it may go to many.
    pub tested: bool,
    pub added_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowState {
    /// Not at the computer yet; `code` tells why.
    Waiting,
    Sending,
    Queued,
    Running,
    Done,
    Reboot,
    Failed,
    Cancelled,
    /// The computer was off for a week.
    Expired,
}

impl RowState {
    fn is_open(self) -> bool {
        use RowState::{Queued, Running, Sending, Waiting};
        matches!(self, Waiting | Sending | Queued | Running)
    }
}

/// One order for one computer. The computers of an order share its number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub order_id: Uuid,
    pub agent_pk: Pk,
    /// `install` or `remove`.
    pub action: String,
    pub item_id: Option<Uuid>,
    pub name: String,
    pub version: String,
    pub steps: Vec<Step>,
    pub state: RowState,
    pub code: Option<String>,
    pub exit: Option<i32>,
    /// Of the bytes, while it is sent.
    pub percent: u8,
    pub created_ms: i64,
    pub changed_ms: i64,
}

impl Row {
    fn set(&mut self, state: &JobState) {
        (self.state, self.code, self.exit) = match state {
            JobState::Queued => (RowState::Queued, None, None),
            JobState::Running => (RowState::Running, None, None),
            JobState::Done => (RowState::Done, None, None),
            JobState::Reboot => (RowState::Reboot, None, None),
            JobState::Cancelled => (RowState::Cancelled, None, None),
            JobState::Failed { code, exit } => (RowState::Failed, Some(code.clone()), *exit),
        };
    }

    fn label(&self) -> String {
        format!("{} {}", self.name, self.version)
            .trim_end()
            .to_owned()
    }
}

fn items(app: &App) -> Result<Vec<Item>> {
    let conn = app.db.conn();
    let mut sql = conn.prepare("SELECT doc FROM soft_items")?;
    let rows = sql.query_map([], |r| text(r, 0, |s| serde_json::from_str::<Item>(s)))?;
    let mut items: Vec<Item> = rows.collect::<rusqlite::Result<_>>()?;
    items.sort_by_key(|i| (i.name.to_lowercase(), i.added_ms));
    Ok(items)
}

fn item(app: &App, id: Uuid) -> Result<Item> {
    let found = items(app)?.into_iter().find(|i| i.item_id == id);
    found.ok_or_else(|| AppError::new("not_found"))
}

fn save_item(app: &App, item: &Item) -> Result<()> {
    app.db.conn().execute(
        "INSERT OR REPLACE INTO soft_items (item_id, doc) VALUES (?1, ?2)",
        params![item.item_id.to_string(), serde_json::to_string(item)?],
    )?;
    Ok(())
}

/// Orders of the last month, the newest first; `open`: only the ones that are not over.
fn orders(app: &App, open: bool) -> Result<Vec<Row>> {
    let conn = app.db.conn();
    let sql = "SELECT doc FROM soft_jobs WHERE open >= ?1 ORDER BY created_ms DESC, rowid DESC";
    let mut sql = conn.prepare(sql)?;
    let rows = sql.query_map([open], |r| text(r, 0, |s| serde_json::from_str::<Row>(s)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn save_row(conn: &Connection, row: &Row) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO soft_jobs (order_id, agent_pk, created_ms, open, doc)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            row.order_id.to_string(),
            row.agent_pk.as_str(),
            row.created_ms,
            row.state.is_open(),
            serde_json::to_string(row)?
        ],
    )?;
    Ok(())
}

/// Changes an order that is not over yet, and writes down how it ended.
fn change(app: &App, old: &Row, act: impl FnOnce(&mut Row)) -> Result<()> {
    let row = {
        let conn = app.db.conn();
        let mut sql = conn
            .prepare("SELECT doc FROM soft_jobs WHERE order_id = ?1 AND agent_pk = ?2 AND open")?;
        let key = params![old.order_id.to_string(), old.agent_pk.as_str()];
        let mut found = sql.query_map(key, |r| text(r, 0, |s| serde_json::from_str::<Row>(s)))?;
        let Some(mut row) = found.next().transpose()? else {
            return Ok(());
        };
        let before = row.clone();
        act(&mut row);
        if row == before {
            return Ok(());
        }
        row.changed_ms = now_ms();
        save_row(&conn, &row)?;
        row
    };
    let good = [RowState::Done, RowState::Reboot].contains(&row.state);
    if !good && row.state != RowState::Failed {
        return Ok(());
    }
    memory(app).stale.insert(row.agent_pk.clone());
    if let (true, Some(id)) = (good, row.item_id) {
        // It may be deleted by now.
        if let Ok(mut item) = item(app, id) {
            item.tested = true;
            save_item(app, &item)?;
            if let Some(id) = item.winget_id {
                memory(app).linking.insert(row.agent_pk.clone(), id);
            }
        }
    }
    let (action, detail) = match &row.code {
        None => ("soft_done", row.label()),
        Some(code) => ("soft_failed", format!("{}: {code}", row.label())),
    };
    app.db
        .audit(action, Some(row.agent_pk.as_str()), Some(&detail))
}

// ---- memory ----

struct Sending {
    order_id: Uuid,
    percent: u8,
    /// The administrator does not want it any more.
    stop: bool,
}

/// Answer of `soft.list`.
#[derive(Clone)]
struct PcList {
    programs: Vec<InstalledProgram>,
    truncated: bool,
}

/// A download from winget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fetch {
    pub winget_id: String,
    pub name: String,
    /// Why it has failed; `None`: it goes on.
    pub code: Option<String>,
}

#[derive(Default)]
struct Memory {
    sending: HashMap<Pk, Sending>,
    tried: HashMap<(Uuid, Pk), Instant>,
    lists: HashMap<Pk, PcList>,
    /// Their lists have changed: the page asks for them again.
    stale: HashSet<Pk>,
    /// Why there is no newer list.
    errors: HashMap<Pk, String>,
    /// The next list of this computer shows what the package is called in Windows.
    linking: HashMap<Pk, String>,
    fetches: Vec<Fetch>,
    /// The last versions are being asked for.
    checking: bool,
    /// The page has asked then.
    page: Option<Instant>,
    looked: Option<Instant>,
}

pub struct Soft {
    memory: Mutex<Memory>,
    /// Held while a file is checked and stored.
    loading: Mutex<()>,
    places: Semaphore,
    /// Held while the computers are asked for the results.
    looking: tokio::sync::Mutex<()>,
    wake: Notify,
    pub retry: Duration,
    #[cfg(test)]
    pub most: std::sync::atomic::AtomicUsize,
}

impl Default for Soft {
    fn default() -> Self {
        Self {
            memory: Mutex::default(),
            loading: Mutex::default(),
            places: Semaphore::new(PARALLEL),
            looking: tokio::sync::Mutex::default(),
            wake: Notify::new(),
            retry: RETRY,
            #[cfg(test)]
            most: Default::default(),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn memory(app: &App) -> MutexGuard<'_, Memory> {
    lock(&app.soft.memory)
}

// ---- the store ----

fn item_file(app: &App, sha256: &str, ext: InstallerExt) -> PathBuf {
    app.dir
        .join(SOFT_DIR)
        .join(format!("{sha256}.{}", ext.as_str()))
}

/// What is known about a file besides its content.
#[derive(Debug, Default)]
pub struct About {
    pub name: Option<String>,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub winget_id: Option<String>,
    pub args: Option<String>,
    pub ok_codes: Vec<i32>,
    pub needs: Vec<Uuid>,
    /// The content has to be this one.
    pub sha256: Option<String>,
}

#[cfg(windows)]
fn describe(file: &Path, kind: InstallerKind) -> (Option<String>, About) {
    let info = linor_win::soft::describe(file, kind).unwrap_or_else(|e| {
        tracing::warn!("{}: {e}", file.display());
        Default::default()
    });
    let about = About {
        name: info.name,
        version: info.version,
        publisher: info.publisher,
        ..About::default()
    };
    (info.signer, about)
}

#[cfg(not(windows))]
fn describe(_: &Path, _: InstallerKind) -> (Option<String>, About) {
    Default::default()
}

/// Copies an installer into the store. Slow: the signature of the file is checked.
pub fn add_file(app: &App, source: &Path, known: About) -> Result<Item> {
    app.admin.key()?;
    let _loading = lock(&app.soft.loading);
    if std::fs::metadata(source).map_err(AppError::file)?.len() > SOFT_MAX_BYTES {
        return Err(AppError::new("too_large"));
    }
    let dir = app.dir.join(SOFT_DIR);
    std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
    let part = dir.join(PART);
    // The copy is checked, so a later change of the source does not matter.
    let result = store(app, source, &part, known);
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn store(app: &App, source: &Path, part: &Path, known: About) -> Result<Item> {
    let mut out = File::create(part).map_err(AppError::internal)?;
    let (size, sha256) = copy_hashed(source, &mut out).map_err(AppError::file)?;
    out.sync_all().map_err(AppError::internal)?;
    drop(out);
    if known
        .sha256
        .as_ref()
        .is_some_and(|wanted| *wanted != sha256)
    {
        return Err(AppError::new("soft_hash"));
    }
    let mut head = Vec::new();
    let file = File::open(part).map_err(AppError::internal)?;
    let read = file.take(HEAD_BYTES).read_to_end(&mut head);
    read.map_err(AppError::internal)?;
    let kind = detect(&head);
    let ext = match kind {
        InstallerKind::Msi => InstallerExt::Msi,
        _ if head.starts_with(b"MZ") => InstallerExt::Exe,
        _ => return Err(AppError::new("soft_not_installer")),
    };
    let same = items(app)?.into_iter().find(|i| i.sha256 == sha256);
    let path = item_file(app, &sha256, ext);
    std::fs::rename(part, &path).map_err(AppError::internal)?;
    let (signer, told) = describe(&path, kind);
    let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned());
    let short = |text: Option<String>| -> String {
        text.unwrap_or_default().chars().take(NAME_MAX).collect()
    };
    let args = known.args.or_else(|| quiet_install(kind).map(Into::into));
    let mut item = Item {
        item_id: Uuid::new_v4(),
        name: short(known.name.or(told.name).or(stem)),
        version: short(known.version.or(told.version)),
        publisher: short(known.publisher.or(told.publisher)),
        winget_id: known.winget_id,
        sha256,
        size,
        ext,
        kind,
        args,
        ok_codes: known.ok_codes,
        signer,
        needs: known.needs,
        tested: false,
        added_ms: now_ms(),
    };
    if let Some(same) = same {
        // What the administrator has written stays.
        item.item_id = same.item_id;
        item.args = item.args.or(same.args.clone());
        item.tested = same.tested && item.args == same.args;
    }
    save_item(app, &item)?;
    app.db.audit("soft_add", None, Some(&item.name))?;
    Ok(item)
}

/// The names and the parameters that the administrator has corrected.
pub fn set_item(app: &App, id: Uuid, name: &str, version: &str, args: &str) -> Result<()> {
    app.admin.key()?;
    let _loading = lock(&app.soft.loading);
    let (name, version, args) = (name.trim(), version.trim(), args.trim());
    let fits = |text: &str| text.chars().count() <= NAME_MAX && !text.chars().any(char::is_control);
    if name.is_empty() || !fits(name) || !fits(version) || !valid_args(args) {
        return Err(AppError::new("bad_request"));
    }
    let mut item = item(app, id)?;
    item.tested &= item.args.as_deref() == Some(args);
    item.name = name.to_owned();
    item.version = version.to_owned();
    item.args = Some(args.to_owned());
    save_item(app, &item)
}

/// Deletes an installer from the store.
pub fn forget(app: &App, id: Uuid) -> Result<()> {
    app.admin.key()?;
    let _loading = lock(&app.soft.loading);
    let gone = item(app, id)?;
    let of_order = |row: &Row| {
        let file = |s: &Step| matches!(s, Step::Install { sha256, .. } if *sha256 == gone.sha256);
        row.steps.iter().any(file)
    };
    let needed = items(app)?.iter().any(|i| i.needs.contains(&id));
    if needed || orders(app, true)?.iter().any(of_order) {
        return Err(AppError::new("soft_in_use"));
    }
    let sql = "DELETE FROM soft_items WHERE item_id = ?1";
    app.db.conn().execute(sql, [id.to_string()])?;
    let file = item_file(app, &gone.sha256, gone.ext);
    if let Err(e) = std::fs::remove_file(&file) {
        tracing::warn!("{}: {e}", file.display());
    }
    Ok(())
}

/// Files without a row, rows without a file (after a restored backup) and old results.
fn tidy(app: &App) -> Result<()> {
    let _loading = lock(&app.soft.loading);
    let mut kept = HashSet::new();
    for item in items(app)? {
        let file = item_file(app, &item.sha256, item.ext);
        if file.exists() {
            kept.insert(file);
        } else {
            let sql = "DELETE FROM soft_items WHERE item_id = ?1";
            app.db.conn().execute(sql, [item.item_id.to_string()])?;
        }
    }
    let files = std::fs::read_dir(app.dir.join(SOFT_DIR));
    for file in files.into_iter().flatten().flatten() {
        if !kept.contains(&file.path()) {
            let _ = std::fs::remove_file(file.path());
        }
    }
    let sql = "DELETE FROM soft_jobs WHERE NOT open AND created_ms < ?1";
    app.db.conn().execute(sql, [now_ms() - HISTORY_MS])?;
    Ok(())
}

/// Downloads a package of winget into the store. `state` shows it until it is there.
pub fn fetch(app: &App, winget_id: &str, name: &str) -> Result<()> {
    app.admin.key()?;
    {
        let mut memory = memory(app);
        let known = memory.fetches.iter().find(|f| f.winget_id == winget_id);
        if known.is_some_and(|f| f.code.is_none()) {
            return Ok(());
        }
        memory.fetches.retain(|f| f.winget_id != winget_id);
        memory.fetches.push(Fetch {
            winget_id: winget_id.to_owned(),
            name: name.to_owned(),
            code: None,
        });
    }
    let result = winget::fetch(app, winget_id);
    let mut memory = memory(app);
    memory.fetches.retain_mut(|f| {
        if f.winget_id == winget_id {
            f.code = result.as_ref().err().map(|e| e.code.clone());
        }
        f.winget_id != winget_id || f.code.is_some()
    });
    result.map(drop)
}

// ---- the list ----

fn pcs(app: &App) -> Result<Vec<AgentRow>> {
    let mut rows = app.db.agents()?;
    rows.retain(|r| r.state == ACTIVE);
    rows.sort_by(by_name);
    Ok(rows)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SoftPc {
    pub agent_pk: Pk,
    pub room_id: Uuid,
    pub pc_name: String,
    pub online: bool,
    /// Its programs are in the list.
    pub known: bool,
    /// Has more programs than it tells.
    pub truncated: bool,
    pub error: Option<String>,
}

/// One version of a program on one computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnPc {
    pub agent_pk: Pk,
    pub version: String,
    pub scope: Scope,
    pub removal: Removal,
    /// `None`: nobody knows the last version or cannot compare it.
    pub old: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Program {
    pub name: String,
    pub publisher: String,
    /// The package that it is; `None`: nobody knows it.
    pub winget_id: Option<String>,
    pub latest: Option<String>,
    /// Its newest installer in the store.
    pub item_id: Option<Uuid>,
    pub protected: bool,
    pub on: Vec<OnPc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Programs {
    pub pcs: Vec<SoftPc>,
    pub programs: Vec<Program>,
}

/// All versions of one program have the same key.
fn family(p: &InstalledProgram) -> (String, String) {
    let name = title(&p.name, &p.version).to_lowercase();
    (name, p.publisher.to_lowercase())
}

struct Link {
    winget_id: String,
    latest: Option<String>,
}

type Links = HashMap<(String, String), Link>;

fn links(app: &App) -> Result<Links> {
    let conn = app.db.conn();
    let mut sql = conn.prepare("SELECT name, publisher, winget_id, latest FROM soft_links")?;
    let rows = sql.query_map([], |r| {
        let link = Link {
            winget_id: r.get(2)?,
            latest: r.get(3)?,
        };
        Ok(((r.get(0)?, r.get(1)?), link))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The administrator, or an installation, has told which package the program is. `None`: it is
/// another one.
pub fn link(app: &App, name: &str, publisher: &str, winget_id: Option<&str>) -> Result<()> {
    app.admin.key()?;
    if winget_id.is_some_and(|id| !winget::valid_id(id)) {
        return Err(AppError::new("bad_request"));
    }
    save_link(
        app,
        (&name.to_lowercase(), &publisher.to_lowercase()),
        winget_id,
    )?;
    app.soft.wake.notify_one();
    Ok(())
}

fn save_link(app: &App, (name, publisher): (&str, &str), winget_id: Option<&str>) -> Result<()> {
    let conn = app.db.conn();
    match winget_id {
        Some(id) => conn.execute(
            "INSERT INTO soft_links (name, publisher, winget_id) VALUES (?1, ?2, ?3)
             ON CONFLICT (name, publisher) DO UPDATE SET winget_id = ?3, latest = NULL,
             checked_ms = 0 WHERE winget_id <> ?3",
            [name, publisher, id],
        )?,
        None => conn.execute(
            "DELETE FROM soft_links WHERE name = ?1 AND publisher = ?2",
            [name, publisher],
        )?,
    };
    Ok(())
}

/// Packages whose last version was not asked for today.
fn unchecked(app: &App) -> Result<Vec<String>> {
    let conn = app.db.conn();
    let mut sql =
        conn.prepare("SELECT DISTINCT winget_id FROM soft_links WHERE checked_ms < ?1")?;
    let rows = sql.query_map([now_ms() - DAY_MS], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Asks for the last versions again.
pub fn check_latest(app: &App) -> Result<()> {
    app.admin.key()?;
    app.db
        .conn()
        .execute("UPDATE soft_links SET checked_ms = 0", [])?;
    app.soft.wake.notify_one();
    Ok(())
}

/// One package after another: `winget` works with one list.
fn ask_latest(app: &App, ids: Vec<String>) {
    for id in ids {
        let latest = match winget::latest(&id) {
            Ok(latest) => latest,
            // Without the internet the known version stays until tomorrow.
            Err(e) => {
                tracing::info!("last version of {id}: {e}");
                None
            }
        };
        let sql = "UPDATE soft_links SET latest = COALESCE(?2, latest), checked_ms = ?3
                   WHERE winget_id = ?1";
        let saved = app.db.conn().execute(sql, params![id, latest, now_ms()]);
        if let Err(e) = saved {
            tracing::error!("last version of {id}: {e}");
        }
    }
    memory(app).checking = false;
}

/// The newest installer of the program in the store.
fn newest_item<'a>(items: &'a [Item], link: Option<&Link>, name: &str) -> Option<&'a Item> {
    let same = |item: &&Item| {
        title(&item.name, &item.version).to_lowercase() == name
            || link.is_some_and(|l| item.winget_id.as_ref() == Some(&l.winget_id))
    };
    let newer = |a: &Item, b: &Item| match compare_versions(&b.version, &a.version) {
        Some(order) => order == Ordering::Greater,
        None => b.added_ms > a.added_ms,
    };
    let found = items.iter().filter(same);
    found.reduce(|a, b| if newer(a, b) { b } else { a })
}

/// The newest known version: in the store or at winget.
fn latest(item: Option<&Item>, link: Option<&Link>) -> Option<String> {
    let known = link.and_then(|l| l.latest.as_deref());
    let own = item.map(|i| i.version.as_str()).filter(|v| !v.is_empty());
    let newer =
        |own: &&str| known.is_none_or(|n| compare_versions(own, n) == Some(Ordering::Greater));
    own.filter(newer).or(known).map(Into::into)
}

/// A program that came with the last installation.
fn learn(app: &App, pk: &Pk, id: &str, old: Option<&PcList>, new: &[InstalledProgram]) {
    let Some(old) = old else { return };
    let before: HashSet<_> = old.programs.iter().map(|p| (&p.key, &p.version)).collect();
    let mut came = new
        .iter()
        .filter(|p| !before.contains(&(&p.key, &p.version)));
    // Two new rows do not tell which one it is.
    if let (Some(program), None) = (came.next(), came.next()) {
        let (name, publisher) = family(program);
        tracing::info!(agent = %pk, "{name} is {id}");
        if let Err(e) = save_link(app, (&name, &publisher), Some(id)) {
            tracing::error!("package of {name}: {e}");
        }
    }
}

/// What is installed where. `refresh`: asks every computer again, otherwise only the new ones and
/// the ones where something has changed.
pub async fn programs(app: &App, refresh: bool) -> Result<Programs> {
    app.admin.check()?;
    let rows = pcs(app)?;
    let known: HashSet<Pk> = {
        let memory = memory(app);
        let known = memory.lists.keys().filter(|pk| !memory.stale.contains(pk));
        known.cloned().collect()
    };
    let asked = rows
        .iter()
        .filter(|r| last_seen(app, &r.agent_pk) && (refresh || !known.contains(&r.agent_pk)))
        .map(|r| r.agent_pk.clone());
    ask_lists(app, asked.collect()).await;

    let (items, links) = (items(app)?, links(app)?);
    let memory = memory(app);
    let mut programs: BTreeMap<(String, String), Program> = BTreeMap::new();
    for row in &rows {
        let list = memory.lists.get(&row.agent_pk);
        for p in list.into_iter().flat_map(|l| &l.programs) {
            let key = family(p);
            let program = programs.entry(key.clone()).or_insert_with(|| {
                let link = links.get(&key);
                let item = newest_item(&items, link, &key.0);
                Program {
                    name: title(&p.name, &p.version),
                    publisher: p.publisher.clone(),
                    winget_id: link.map(|l| l.winget_id.clone()),
                    latest: latest(item, link),
                    item_id: item.map(|i| i.item_id),
                    protected: p.protected,
                    on: Vec::new(),
                }
            });
            let newest = program.latest.as_deref();
            let order = newest.and_then(|n| compare_versions(&p.version, n));
            program.on.push(OnPc {
                agent_pk: row.agent_pk.clone(),
                version: p.version.clone(),
                scope: p.scope,
                removal: p.removal,
                old: order.map(|o| o == Ordering::Less),
            });
        }
    }
    let pcs = rows.into_iter().map(|row| {
        let list = memory.lists.get(&row.agent_pk);
        SoftPc {
            online: last_seen(app, &row.agent_pk),
            known: list.is_some(),
            truncated: list.is_some_and(|l| l.truncated),
            error: memory.errors.get(&row.agent_pk).cloned(),
            agent_pk: row.agent_pk,
            room_id: row.room_id,
            pc_name: row.pc_name,
        }
    });
    Ok(Programs {
        pcs: pcs.collect(),
        programs: programs.into_values().collect(),
    })
}

async fn ask_lists(app: &App, asked: Vec<Pk>) {
    use futures_util::StreamExt;
    futures_util::stream::iter(asked)
        .for_each_concurrent(LISTS_PARALLEL, |pk| async move {
            let args = &json!({});
            // Before the question: a change during the answer counts again.
            let stale = memory(app).stale.remove(&pk);
            let answer = admin_ask::<SoftListData>(app, &pk, "soft.list", args, LIST_WAIT).await;
            if let Ok(data) = &answer {
                let (id, old) = {
                    let mut memory = memory(app);
                    (memory.linking.remove(&pk), memory.lists.get(&pk).cloned())
                };
                if let Some(id) = id {
                    learn(app, &pk, &id, old.as_ref(), &data.programs);
                }
            }
            let mut memory = memory(app);
            match answer {
                Ok(data) => {
                    memory.errors.remove(&pk);
                    let list = PcList {
                        programs: data.programs,
                        truncated: data.truncated,
                    };
                    memory.lists.insert(pk, list);
                }
                Err(e) => {
                    if stale {
                        memory.stale.insert(pk.clone());
                    }
                    memory.errors.insert(pk, too_old(e).code);
                }
            }
        })
        .await;
}

/// A computer with an older Linor does not know these commands.
fn too_old(e: AppError) -> AppError {
    match e.code == ErrCode::Unsupported.as_str() {
        true => AppError::new("soft_old"),
        false => e,
    }
}

// ---- orders ----

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Wanted {
    Install {
        item_id: Uuid,
    },
    Remove {
        name: String,
        publisher: String,
        /// Only this version, or all of them.
        version: Option<String>,
        /// For a program that Linor cannot remove by itself.
        args: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SoftState {
    /// A deputy may only look.
    pub owner: bool,
    /// There is a recovery key: without it nothing is installed.
    pub recovery: bool,
    pub items: Vec<Item>,
    pub rows: Vec<Row>,
    pub fetches: Vec<Fetch>,
    /// The last versions are being asked for.
    pub checking: bool,
}

pub fn state(app: &App) -> Result<SoftState> {
    app.admin.check()?;
    let mut rows = orders(app, false)?;
    let mut memory = memory(app);
    memory.page = Some(Instant::now());
    for row in rows.iter_mut().filter(|r| r.state == RowState::Waiting) {
        let sending = memory.sending.get(&row.agent_pk);
        if let Some(s) = sending.filter(|s| s.order_id == row.order_id) {
            (row.state, row.percent) = (RowState::Sending, s.percent);
        }
    }
    let (fetches, checking) = (memory.fetches.clone(), memory.checking);
    drop(memory);
    Ok(SoftState {
        fetches,
        checking,
        owner: app.admin.peek_key().is_some(),
        recovery: recovery_pk(app)?.is_some(),
        items: items(app)?,
        rows,
    })
}

fn install_step(item: &Item) -> Result<Step> {
    Ok(Step::Install {
        sha256: item.sha256.clone(),
        ext: item.ext,
        kind: item.kind,
        args: item
            .args
            .clone()
            .ok_or_else(|| AppError::new("soft_no_args"))?,
        name: item.name.clone(),
        version: item.version.clone(),
        ok_codes: item.ok_codes.clone(),
    })
}

/// Writes the orders down; `soft_loop` brings them to the computers.
pub fn run(app: &App, wanted: &Wanted, targets: &[Pk]) -> Result<()> {
    app.admin.key()?;
    if recovery_pk(app)?.is_none() {
        return Err(AppError::new("no_recovery"));
    }
    let chosen: HashSet<&Pk> = targets.iter().collect();
    let mut pks: Vec<Pk> = pcs(app)?.into_iter().map(|r| r.agent_pk).collect();
    pks.retain(|pk| chosen.contains(pk));
    if pks.is_empty() || pks.len() > SOFT_TARGETS_MAX {
        return Err(AppError::new("no_targets"));
    }
    let now = now_ms();
    let row =
        |pk: Pk, item_id: Option<Uuid>, (name, version): (&str, &str), steps: Vec<Step>| Row {
            order_id: Uuid::nil(),
            agent_pk: pk,
            action: steps.last().map_or("", Step::action).to_owned(),
            item_id,
            name: name.to_owned(),
            version: version.to_owned(),
            steps,
            state: RowState::Waiting,
            code: None,
            exit: None,
            percent: 0,
            created_ms: now,
            changed_ms: now,
        };
    let mut rows = Vec::new();
    match wanted {
        Wanted::Install { item_id } => {
            let item = item(app, *item_id)?;
            if pks.len() > 1 && !item.tested {
                return Err(AppError::new("soft_not_tested"));
            }
            let mut steps = Vec::new();
            for id in &item.needs {
                steps.push(install_step(&self::item(app, *id)?)?);
            }
            steps.push(install_step(&item)?);
            let label = (&*item.name, &*item.version);
            rows.extend(
                pks.into_iter()
                    .map(|pk| row(pk, Some(*item_id), label, steps.clone())),
            );
        }
        Wanted::Remove {
            name,
            publisher,
            version,
            args,
        } => {
            if !args.as_deref().is_none_or(valid_args) {
                return Err(AppError::new("bad_request"));
            }
            let key = (name.to_lowercase(), publisher.to_lowercase());
            let memory = memory(app);
            for pk in pks {
                let list = memory.lists.get(&pk).map(|l| &*l.programs);
                let found = list.unwrap_or_default().iter().filter(|p| {
                    family(p) == key
                        && p.scope == Scope::Machine
                        && !p.protected
                        && version.as_ref().is_none_or(|v| p.version == *v)
                });
                let found: Vec<_> = found.take(SOFT_STEPS_MAX).collect();
                let Some(first) = found.first() else { continue };
                let steps = found.iter().map(|p| Step::Remove {
                    key: p.key.clone(),
                    name: p.name.clone(),
                    args: args.clone(),
                });
                rows.push(row(pk, None, (name, &first.version), steps.collect()));
            }
        }
    }
    let open = orders(app, true)?;
    // The same thing twice at once helps nobody.
    rows.retain(|new| {
        !open
            .iter()
            .any(|o| o.agent_pk == new.agent_pk && o.steps == new.steps)
    });
    let Some(label) = rows.first().map(Row::label) else {
        return Err(AppError::new("soft_nothing"));
    };
    let action = format!("soft_{}", rows[0].action);
    let order_id = Uuid::new_v4();
    let mut conn = app.db.conn();
    let tx = conn.transaction()?;
    for row in &mut rows {
        row.order_id = order_id;
        save_row(&tx, row)?;
    }
    tx.commit()?;
    drop(conn);
    app.db
        .audit(&action, None, Some(&format!("{label} ({})", rows.len())))?;
    app.soft.wake.notify_one();
    Ok(())
}

/// Takes back what no computer has begun. `pk`: only for this computer.
pub async fn cancel(app: &App, order_id: Uuid, pk: Option<&Pk>) -> Result<()> {
    app.admin.key()?;
    let mut failure = None;
    for row in orders(app, true)? {
        if row.order_id != order_id || pk.is_some_and(|pk| *pk != row.agent_pk) {
            continue;
        }
        let sent = [RowState::Queued, RowState::Running].contains(&row.state);
        if !sent {
            let mut memory = memory(app);
            let sending = memory.sending.get_mut(&row.agent_pk);
            if let Some(s) = sending.filter(|s| s.order_id == order_id) {
                s.stop = true;
                continue;
            }
            drop(memory);
            change(app, &row, |r| r.set(&JobState::Cancelled))?;
            continue;
        }
        let args = SoftCancelArgs { job_id: order_id };
        match admin_ask::<Value>(app, &row.agent_pk, "soft.cancel", &args, ASK_WAIT).await {
            Ok(_) => change(app, &row, |r| r.set(&JobState::Cancelled))?,
            // It runs or is over: the next answer of the computer tells it.
            Err(e) if e.code == "conflict" => failure = Some(AppError::new("soft_running")),
            Err(e) => failure = Some(e),
        }
    }
    failure.map_or(Ok(()), Err)
}

// ---- delivery ----

/// Meaning of the answers to `soft.put` and `soft.run`.
fn answer_error(e: RpcError) -> AppError {
    let RpcError::Remote { code, msg, .. } = &e else {
        return e.into();
    };
    match (code, msg.as_str()) {
        (ErrCode::Conflict, "no_recovery") => AppError::new("soft_pc_no_recovery"),
        (ErrCode::Conflict, "frozen") => AppError::new("soft_frozen"),
        (ErrCode::BadRequest, "1" | "timeout") => AppError::new("timeout"),
        (ErrCode::NotFound, "file") => AppError::new("timeout"),
        (ErrCode::Busy, _) => AppError::new("soft_busy"),
        (ErrCode::Internal, "disk space") => AppError::new("update_no_space"),
        _ => too_old(e.into()),
    }
}

/// The order stays with these: the next attempt may go better.
fn goes_on(code: &str) -> bool {
    [
        "offline",
        "timeout",
        "lan_only",
        "admin_locked",
        "org_key_needed",
        "soft_busy",
        // The computer gets the document of its room by itself.
        "soft_pc_no_recovery",
    ]
    .contains(&code)
}

/// Orders that can go now, at most one for every computer. `busy`: deliveries that ran before
/// `open` was read, because their rows may have changed since.
fn claim(app: &App, busy: &HashSet<Pk>, open: &[Row]) -> Result<Vec<Row>> {
    let active: HashSet<Pk> = pcs(app)?.into_iter().map(|r| r.agent_pk).collect();
    let mut claimed: Vec<Row> = Vec::new();
    // The oldest first: a program may need the one before it.
    for row in open.iter().rev().filter(|r| r.state == RowState::Waiting) {
        let pk = &row.agent_pk;
        if busy.contains(pk) || !active.contains(pk) || app.engine.address(pk).is_err() {
            continue;
        }
        let mut memory = memory(app);
        let key = (row.order_id, pk.clone());
        let tried = memory.tried.get(&key);
        if memory.sending.contains_key(pk) || tried.is_some_and(|t| t.elapsed() < app.soft.retry) {
            continue;
        }
        let sending = Sending {
            order_id: row.order_id,
            percent: 0,
            stop: false,
        };
        memory.sending.insert(pk.clone(), sending);
        claimed.push(row.clone());
    }
    Ok(claimed)
}

fn stopped(app: &App, row: &Row) -> bool {
    memory(app)
        .sending
        .get(&row.agent_pk)
        .is_none_or(|s| s.stop)
}

async fn deliver(app: &App, row: Row) {
    let result = async {
        // Never closed.
        let _place = app.soft.places.acquire().await;
        #[cfg(test)]
        {
            let used = PARALLEL - app.soft.places.available_permits();
            app.soft
                .most
                .fetch_max(used, std::sync::atomic::Ordering::SeqCst);
        }
        // Nothing new begins after the administration section is closed.
        let key = app.admin.peek_key();
        let key = key.ok_or_else(|| AppError::new("admin_locked"))?;
        send(app, &row, &key).await
    }
    .await;
    let changed = match result {
        Ok(Some(info)) => change(app, &row, |r| r.set(&info.state)),
        Ok(None) => change(app, &row, |r| r.set(&JobState::Cancelled)),
        Err(e) if goes_on(&e.code) => {
            let key = (row.order_id, row.agent_pk.clone());
            memory(app).tried.insert(key, Instant::now());
            change(app, &row, |r| r.code = Some(e.code))
        }
        Err(e) => change(app, &row, |r| r.set(&JobState::failed(&e.code, None))),
    };
    if let Err(e) = changed {
        tracing::error!(agent = %row.agent_pk, "order: {e}");
    }
    memory(app).sending.remove(&row.agent_pk);
    app.soft.wake.notify_one();
}

/// `None`: stopped before the computer had the whole order.
async fn send(app: &App, row: &Row, key: &KeyPair) -> Result<Option<SoftJobInfo>> {
    let job = SoftJob {
        job_id: row.order_id,
        issued_ms: now_ms(),
        targets: vec![row.agent_pk.clone()],
        steps: row.steps.clone(),
    };
    let doc = sign_doc(DocKind::SoftJob, &job, key, None)?;
    let mut files = Vec::new();
    for step in &row.steps {
        if let Step::Install { sha256, ext, .. } = step {
            let path = item_file(app, sha256, *ext);
            let size = std::fs::metadata(&path).map_err(AppError::file)?.len();
            files.push((path, sha256, *ext, size));
        }
    }
    let all: u64 = files.iter().map(|f| f.3).sum();
    // The section may close itself before the end.
    let _pass = app.admin.pass()?;
    let addr = app.engine.address(&row.agent_pk)?;
    let (rpc, _) = open(app, &row.agent_pk, addr, ALPN_ADMIN).await?;
    let run = async {
        let mut before = 0;
        for (path, sha256, ext, size) in files {
            let args = SoftPutArgs {
                sha256: sha256.clone(),
                size,
                ext,
            };
            let progress = |sent: u64| {
                let percent = (before + sent.min(size)) * 100 / all.max(1);
                match memory(app).sending.get_mut(&row.agent_pk) {
                    Some(s) if !s.stop => s.percent = u8::try_from(percent).unwrap_or(100),
                    _ => return Err(AppError::new("cancelled")),
                }
                Ok(())
            };
            let request = ("soft.put", &args);
            send_file::<Value>(&rpc, request, &path, ANSWER_WAIT, answer_error, progress).await?;
            before += size;
        }
        if stopped(app, row) {
            return Err(AppError::new("cancelled"));
        }
        let info = rpc.clone().with_timeout(ANSWER_WAIT);
        let info = info.call::<SoftJobInfo>("soft.run", &DocArgs { doc }).await;
        info.map_err(answer_error)
    };
    let result = run.await;
    rpc.close();
    match result {
        Ok(info) => Ok(Some(info)),
        Err(e) if e.code == "cancelled" => Ok(None),
        Err(e) => Err(e),
    }
}

// ---- results ----

/// Asks the computers that have orders how it goes.
async fn look(app: &App, open: Vec<Row>) {
    let mut waiting: HashMap<Pk, Vec<Row>> = HashMap::new();
    for row in open {
        let sent = [RowState::Queued, RowState::Running].contains(&row.state);
        if sent && last_seen(app, &row.agent_pk) {
            waiting.entry(row.agent_pk.clone()).or_default().push(row);
        }
    }
    let calls = waiting.into_iter().map(|(pk, rows)| async move {
        let args = &json!({});
        let answer = admin_ask::<SoftJobsData>(app, &pk, "soft.jobs", args, ASK_WAIT).await;
        let Ok(data) = answer else { return };
        for row in rows {
            let info = data.jobs.iter().find(|j| j.job_id == row.order_id);
            // The computer was set up again since.
            let lost = JobState::failed("lost", None);
            let state = info.map_or(&lost, |i| &i.state);
            if let Err(e) = change(app, &row, |r| r.set(state)) {
                tracing::error!(agent = %pk, "result: {e}");
            }
        }
    });
    futures_util::future::join_all(calls).await;
}

async fn step(app: &Arc<App>) -> Result<()> {
    let busy: HashSet<Pk> = memory(app).sending.keys().cloned().collect();
    let open = orders(app, true)?;
    let now = now_ms();
    for row in open.iter().filter(|r| r.state == RowState::Waiting) {
        if now - row.created_ms > EXPIRE_MS {
            change(app, row, |r| r.state = RowState::Expired)?;
        }
    }
    let page = memory(app).page.is_some_and(|t| t.elapsed() < PAGE_OPEN);
    if page {
        let ids = unchecked(app)?;
        if !ids.is_empty() && !std::mem::replace(&mut memory(app).checking, true) {
            let app = app.clone();
            tokio::task::spawn_blocking(move || ask_latest(&app, ids));
        }
    }
    // Without the key nobody can sign, and without the pass nobody answers.
    if open.is_empty() || app.admin.check().is_err() {
        return Ok(());
    }
    if app.admin.peek_key().is_some() {
        for row in claim(app, &busy, &open)? {
            let app = app.clone();
            tokio::spawn(async move { deliver(&app, row).await });
        }
    }
    let due = {
        let mut memory = memory(app);
        let every = if page { LOOK_FAST } else { LOOK_SLOW };
        let every = every.min(app.soft.retry);
        let due = memory.looked.is_none_or(|t| t.elapsed() >= every);
        if due {
            memory.looked = Some(Instant::now());
        }
        due
    };
    if due {
        let app = app.clone();
        tokio::spawn(async move {
            // A silent computer must not hold up the rest.
            if let Ok(_looking) = app.soft.looking.try_lock() {
                look(&app, open).await;
            }
        });
    }
    Ok(())
}

pub async fn soft_loop(app: Arc<App>) {
    let here = app.clone();
    match tokio::task::spawn_blocking(move || tidy(&here)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::error!("programs: {e}"),
        Err(e) => tracing::error!("programs: {e}"),
    }
    let mut every = tokio::time::interval(LOOK_FAST.min(app.soft.retry));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = every.tick() => {}
            () = app.soft.wake.notified() => {}
        }
        if let Err(e) = step(&app).await {
            tracing::error!("programs: {e}");
        }
    }
}
