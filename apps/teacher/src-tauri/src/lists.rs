//! Category lists: the built-in ones, the import and the delivery (5.4.3, 5.4.6-5.4.8).

use crate::app::App;
use crate::db::{ListSync, ACTIVE};
use crate::error::{AppError, Result};
use crate::link::open;
use crate::policy::published;
use futures_util::StreamExt;
use linor_core::consts::{ALPN_ADMIN, ALPN_SESSION, LISTS_DIR, LIST_EXTENSION, LIST_MAX_BYTES};
use linor_core::crypto::Pk;
use linor_core::lists::{build_fst, parse_domain_list, CategoryList, BUILTIN};
use linor_core::policy::base::{BasePolicy, CategoryLevel, PolicySettings};
use linor_core::policy::valid_category;
use linor_core::proto::ListPutArgs;
use linor_core::state::atomic_write;
use linor_net::rpc::RpcClient;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::time::MissedTickBehavior;

const SYNC_EVERY: Duration = Duration::from_secs(30);
/// Computers that get lists at the same time.
const PARALLEL: usize = 4;
const FRAME: usize = 256 * 1024;
/// A computer checks a large list for some time.
const ANSWER_WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListInfo {
    pub name: String,
    pub builtin: bool,
    pub domains: usize,
    #[serde(skip)]
    sha256: String,
}

struct Stored {
    info: ListInfo,
    /// Only of a built-in list; an imported one stays in its file.
    bytes: Option<Arc<Vec<u8>>>,
}

pub struct Lists {
    dir: PathBuf,
    all: Mutex<BTreeMap<String, Stored>>,
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn builtin() -> Result<Vec<Stored>> {
    let build = |(name, text): (&str, &str)| {
        let bytes = build_fst(parse_domain_list(text).domains).map_err(AppError::internal)?;
        let list = CategoryList::from_bytes(bytes.clone()).map_err(AppError::internal)?;
        Ok(Stored {
            info: ListInfo {
                name: name.to_owned(),
                builtin: true,
                domains: list.len(),
                sha256: sha256(&bytes),
            },
            bytes: Some(Arc::new(bytes)),
        })
    };
    BUILTIN.into_iter().map(build).collect()
}

fn read_imported(path: &Path) -> anyhow::Result<Stored> {
    let bytes = std::fs::read(path)?;
    let sha256 = sha256(&bytes);
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    anyhow::ensure!(valid_category(name), "bad name");
    Ok(Stored {
        info: ListInfo {
            name: name.to_owned(),
            builtin: false,
            domains: CategoryList::from_bytes(bytes)?.len(),
            sha256,
        },
        bytes: None,
    })
}

impl Lists {
    pub fn open(dir: &Path) -> Result<Self> {
        let dir = dir.join(LISTS_DIR);
        let mut all = BTreeMap::new();
        // The folder appears with the first import.
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != LIST_EXTENSION) {
                continue;
            }
            match read_imported(&path) {
                Ok(list) => drop(all.insert(list.info.name.clone(), list)),
                Err(e) => tracing::warn!("list {}: {e}", path.display()),
            }
        }
        // A list that became built-in in a later version wins over the imported one.
        all.extend(builtin()?.into_iter().map(|l| (l.info.name.clone(), l)));
        Ok(Self {
            dir,
            all: Mutex::new(all),
        })
    }

    fn all(&self) -> MutexGuard<'_, BTreeMap<String, Stored>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.{LIST_EXTENSION}"))
    }

    pub fn list(&self) -> Vec<ListInfo> {
        self.all().values().map(|l| l.info.clone()).collect()
    }

    /// Hashes of the lists that these settings use. A list of another administrator may be
    /// unknown here.
    pub fn used(&self, settings: &PolicySettings) -> BTreeMap<String, String> {
        let all = self.all();
        let categories = settings.guard.categories.iter();
        categories
            .filter(|(_, level)| **level != CategoryLevel::Off)
            .filter_map(|(name, _)| Some((name.clone(), all.get(name)?.info.sha256.clone())))
            .collect()
    }

    /// Reads a file, so it may take a moment.
    fn load(&self, name: &str) -> Result<(ListInfo, Arc<Vec<u8>>)> {
        let (info, bytes) = {
            let all = self.all();
            let list = all.get(name).ok_or_else(|| AppError::new("not_found"))?;
            (list.info.clone(), list.bytes.clone())
        };
        let bytes = match bytes {
            Some(bytes) => bytes,
            None => Arc::new(std::fs::read(self.file(name)).map_err(AppError::file)?),
        };
        // Damaged on the disk or replaced by an import at this moment.
        if sha256(&bytes) != info.sha256 {
            return Err(AppError::file(format!("list {name} has changed")));
        }
        Ok((info, bytes))
    }

    pub fn category(&self, name: &str) -> Option<CategoryList> {
        let (_, bytes) = self.load(name).ok()?;
        CategoryList::from_bytes(bytes.to_vec()).ok()
    }
}

// ---- import ----

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ImportedList {
    pub name: String,
    pub domains: usize,
    pub bad: usize,
}

/// Makes a list from a text file. An imported list with this name is replaced; the name of a
/// built-in one is refused, because it would change what the policies of all rooms mean.
pub fn import(app: &App, path: &Path, name: &str) -> Result<ImportedList> {
    app.admin.touch()?;
    let name = name.trim().to_lowercase();
    if !valid_category(&name) {
        return Err(AppError::new("bad_list_name"));
    }
    if BUILTIN.iter().any(|(known, _)| *known == name) {
        return Err(AppError::new("list_builtin").with("name", name));
    }
    if std::fs::metadata(path).map_err(AppError::file)?.len() > LIST_MAX_BYTES {
        return Err(AppError::new("too_large"));
    }
    let text = std::fs::read(path).map_err(AppError::file)?;
    let list = parse_domain_list(&String::from_utf8_lossy(&text));
    if list.domains.is_empty() {
        return Err(AppError::new("list_empty"));
    }
    let bytes = build_fst(list.domains).map_err(AppError::internal)?;
    if bytes.len() as u64 > LIST_MAX_BYTES {
        return Err(AppError::new("too_large"));
    }
    let info = {
        let mut all = app.lists.all();
        std::fs::create_dir_all(&app.lists.dir).map_err(AppError::file)?;
        let file = app.lists.file(&name);
        atomic_write(&file, &bytes).map_err(AppError::file)?;
        let stored = read_imported(&file).map_err(AppError::internal)?;
        let info = stored.info.clone();
        all.insert(name, stored);
        info
    };
    app.engine.state().forget_rules();
    Ok(ImportedList {
        name: info.name,
        domains: info.domains,
        bad: list.bad,
    })
}

// ---- delivery ----

/// The lists of a policy that the computer does not have, with the hashes that it should have.
pub fn missing(
    app: &App,
    policy: &BasePolicy,
    sent: &ListSync,
    pk: &Pk,
) -> BTreeMap<String, String> {
    let mut used = app.lists.used(&policy.settings);
    for (name, sha) in &mut used {
        // Imported again since the publication: the signed one still counts.
        if let Some(named) = policy.lists.get(name) {
            sha.clone_from(named);
        }
    }
    let has = sent.get(pk.as_str());
    used.retain(|name, sha| has.and_then(|l| l.get(name)) != Some(sha));
    used
}

/// Names what was refused: other lists are tried at once.
pub fn key(lists: &BTreeMap<String, String>) -> String {
    let parts = lists.iter().map(|(name, sha)| format!("{name} {sha}"));
    parts.collect::<Vec<_>>().join(",")
}

/// One cycle: online computers whose room uses a list that they do not have. A computer that
/// was installed again is forgotten when it is approved (`db::forget_sync`).
pub async fn sync(app: &App) -> Result<()> {
    let mut agents = app.db.agents()?;
    agents.retain(|a| a.state == ACTIVE);
    let sent = {
        let active: HashSet<&str> = agents.iter().map(|a| a.agent_pk.as_str()).collect();
        app.db.list_sync(|pk| active.contains(pk))?
    };
    let mut waiting = Vec::new();
    for room in app.db.rooms()? {
        let Some(policy) = published(app, room.room_id)? else {
            continue;
        };
        // The computers take only what the signed policy names. A policy of the first versions
        // names nothing: then it has to be an administrator.
        let admin = app.admin.is_unlocked();
        let own = app.lists.used(&policy.settings);
        for a in agents.iter().filter(|a| a.room_id == room.room_id) {
            let mut lists = missing(app, &policy, &sent, &a.agent_pk);
            let refused = app.list_refused.holds(&a.agent_pk, key(&lists));
            let what = key(&lists);
            lists.retain(|name, sha| {
                own.get(name) == Some(sha) && (admin || policy.lists.contains_key(name))
            });
            if !lists.is_empty() && !refused && app.engine.address(&a.agent_pk).is_ok() {
                waiting.push((a.agent_pk.clone(), lists, what));
            }
        }
    }
    futures_util::stream::iter(waiting)
        .for_each_concurrent(PARALLEL, |(pk, lists, what)| async move {
            if let Err(e) = deliver(app, &pk, lists.keys()).await {
                tracing::info!(agent = %pk, "lists not delivered: {e}");
                if !e.is_network() {
                    app.list_refused.add(&pk, what, &e);
                }
            }
        })
        .await;
    Ok(())
}

async fn deliver(app: &App, pk: &Pk, names: impl Iterator<Item = &String>) -> Result<()> {
    let addr = app.engine.address(pk)?;
    // An administrator may also send a list that an old policy does not name.
    let pass = app.admin.pass().ok();
    let alpn = if pass.is_some() {
        ALPN_ADMIN
    } else {
        ALPN_SESSION
    };
    let (rpc, _) = open(app, pk, addr, alpn).await?;
    let mut result = Ok(());
    for name in names {
        match put(app, &rpc, name).await {
            Ok(sha256) => {
                app.db.list_sent(pk, name, &sha256)?;
                tracing::info!(agent = %pk, name, "list delivered");
            }
            Err(e) => {
                let lost = e.is_network();
                result = Err(e);
                if lost {
                    break;
                }
            }
        }
    }
    rpc.close();
    result
}

/// Returns the hash of the list that the computer accepted.
async fn put(app: &App, rpc: &RpcClient, name: &str) -> Result<String> {
    let (info, bytes) = app.lists.load(name)?;
    let args = ListPutArgs {
        name: info.name,
        size: bytes.len() as u64,
        sha256: info.sha256.clone(),
        count: info.domains as u64,
    };
    let mut upload = rpc.upload("lists.put", &args).await?;
    for frame in bytes.chunks(FRAME) {
        if !upload.send(frame).await? {
            break;
        }
    }
    upload.finish::<Value>(ANSWER_WAIT).await?;
    Ok(info.sha256)
}

/// Works also while the administration section is closed, like the delivery of the policies.
pub async fn sync_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(SYNC_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if let Err(e) = sync(&app).await {
            tracing::error!("lists: {e}");
        }
    }
}
