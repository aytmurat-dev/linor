//! The way over the internet (6.2): the own endpoint, the relay of the rooms and the delivery
//! of the changed room documents.

use crate::agents::carry;
use crate::app::App;
use crate::db::{ACTIVE, M_RELAY_URL};
use crate::error::{AppError, Result};
use crate::refusals::Refusals;
use crate::screens::lock;
use futures_util::StreamExt;
use linor_core::consts::DEFAULT_RELAY_URL;
use linor_core::crypto::{sha256_hex, KeyPair, Pk};
use linor_core::doc::{sign_doc, DocKind, SignedDoc};
use linor_core::net::{split_relay_url, valid_relay_url};
use linor_net::endpoint::{build_net_endpoint, net_addr, watch_relay, EndpointError};
use linor_net::iroh::{Endpoint, EndpointAddr};
use serde::Serialize;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

const SYNC_EVERY: Duration = Duration::from_secs(30);
const CHECK_LIMIT: Duration = Duration::from_secs(10);
const KEEP_EVERY: Duration = Duration::from_millis(500);
const BUILD_RETRY: Duration = Duration::from_secs(15);
const PARALLEL: usize = 8;

pub type Building<'a> = Pin<Box<dyn Future<Output = Built> + Send + 'a>>;
type Built = std::result::Result<Endpoint, EndpointError>;

/// Makes the endpoint and the addresses; tests have their own.
pub trait Relays: Send + Sync {
    fn build<'a>(&'a self, seed: [u8; 32], relay_url: &'a str) -> Building<'a>;
    fn addr(&self, pk: &Pk, relay_url: &str) -> std::result::Result<EndpointAddr, EndpointError>;
}

struct RealRelays;

impl Relays for RealRelays {
    fn build<'a>(&'a self, seed: [u8; 32], relay_url: &'a str) -> Building<'a> {
        Box::pin(async move { build_net_endpoint(&seed, 0, relay_url).await })
    }

    fn addr(&self, pk: &Pk, relay_url: &str) -> std::result::Result<EndpointAddr, EndpointError> {
        net_addr(pk, relay_url)
    }
}

#[derive(Clone)]
struct Up {
    relay_url: String,
    endpoint: Endpoint,
    /// The relay answers.
    online: Arc<AtomicBool>,
}

pub struct Internet {
    pub relays: Box<dyn Relays>,
    up: Mutex<Option<Up>>,
    /// Computers that refused a room document, by its hash and their version.
    pub refused: Refusals,
}

impl Default for Internet {
    fn default() -> Self {
        Self {
            relays: Box::new(RealRelays),
            up: Mutex::default(),
            refused: Refusals::default(),
        }
    }
}

impl Internet {
    fn up(&self, relay_url: &str) -> Option<Up> {
        let up = lock(&self.up).clone();
        up.filter(|up| up.relay_url == relay_url)
    }

    /// The endpoint for this relay works.
    pub fn is_up(&self, relay_url: &str) -> bool {
        self.up(relay_url).is_some()
    }

    pub fn is_online(&self, relay_url: &str) -> bool {
        self.up(relay_url)
            .is_some_and(|up| up.online.load(Ordering::Relaxed))
    }

    pub fn route(&self, pk: &Pk, relay_url: &str) -> Result<(Endpoint, EndpointAddr)> {
        let up = self.up(relay_url).ok_or_else(|| AppError::new("offline"))?;
        let addr = self
            .relays
            .addr(pk, relay_url)
            .map_err(AppError::internal)?;
        Ok((up.endpoint, addr))
    }
}

/// Relay of a room; `None` while the internet is off for it.
pub fn relay_of(app: &App, room_id: Uuid) -> Result<Option<String>> {
    Ok(app.db.room(room_id)?.doc.verified_room()?.relay_url)
}

// ---- the own endpoint ----

/// The relay of the selected room, or of any room.
fn wanted(app: &App) -> Result<Option<String>> {
    let selected = app.engine.state().selected;
    let mut rooms = app.db.rooms()?;
    rooms.sort_by_key(|r| Some(r.room_id) != selected);
    for room in rooms {
        if let Some(relay) = room.doc.verified_room()?.relay_url {
            return Ok(Some(relay));
        }
    }
    Ok(None)
}

async fn keep(app: &App) -> Result<()> {
    let want = wanted(app)?;
    let old = {
        let mut up = lock(&app.internet.up);
        if up.as_ref().map(|u| &u.relay_url) == want.as_ref() {
            return Ok(());
        }
        up.take()
    };
    if let Some(old) = old {
        old.endpoint.close().await;
    }
    let Some(relay_url) = want else {
        return Ok(());
    };
    let relays = &app.internet.relays;
    let endpoint = relays.build(*app.teacher.seed(), &relay_url).await;
    let endpoint = endpoint.map_err(AppError::internal)?;
    let online = Arc::new(AtomicBool::new(false));
    let (watched, state) = (endpoint.clone(), online.clone());
    // Ends together with the endpoint.
    tokio::spawn(async move {
        let report = |on| {
            tracing::info!(on, "relay");
            state.store(on, Ordering::Relaxed);
        };
        watch_relay(&watched, report).await;
    });
    *lock(&app.internet.up) = Some(Up {
        relay_url,
        endpoint,
        online,
    });
    Ok(())
}

/// Drops the connection to the relay; the loop below makes a new one at once.
pub async fn retry(app: &App) {
    let old = lock(&app.internet.up).take();
    if let Some(old) = old {
        old.endpoint.close().await;
    }
}

/// Keeps the endpoint equal to the room documents.
pub async fn keep_loop(app: Arc<App>) {
    loop {
        let pause = match keep(&app).await {
            Ok(()) => KEEP_EVERY,
            Err(e) => {
                tracing::error!("internet: {e}");
                BUILD_RETRY
            }
        };
        tokio::time::sleep(pause).await;
    }
}

// ---- the sheet of the administration section ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoomInternet {
    pub room_id: Uuid,
    pub name: String,
    pub on: bool,
    /// Computers of the room, and those that have its newest document.
    pub total: usize,
    pub synced: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InternetInfo {
    pub relay_url: String,
    pub rooms: Vec<RoomInternet>,
}

/// After a restore only the room documents know the address.
fn stored_url(app: &App) -> Result<String> {
    if let Some(url) = app.db.meta(M_RELAY_URL)? {
        return Ok(url);
    }
    Ok(wanted(app)?.unwrap_or_else(|| DEFAULT_RELAY_URL.into()))
}

pub fn info(app: &App) -> Result<InternetInfo> {
    app.admin.check()?;
    let agents = app.db.agents()?;
    let sync = app.db.room_sync()?;
    let rooms = app.db.rooms()?.into_iter().map(|room| {
        let hash = doc_hash(&room.doc)?;
        let own = agents
            .iter()
            .filter(|a| a.room_id == room.room_id && a.state == ACTIVE);
        let synced = |a: &&_| has(&sync, a, &hash);
        Ok(RoomInternet {
            on: room.doc.verified_room()?.relay_url.is_some(),
            total: own.clone().count(),
            synced: own.filter(synced).count(),
            room_id: room.room_id,
            name: room.name,
        })
    });
    Ok(InternetInfo {
        rooms: rooms.collect::<Result<_>>()?,
        relay_url: stored_url(app)?,
    })
}

fn checked_url(url: &str) -> Result<String> {
    let url = url.trim().trim_end_matches('/').to_lowercase();
    if valid_relay_url(&url) {
        Ok(url)
    } else {
        Err(AppError::new("bad_relay_url"))
    }
}

/// Waits until the relay answers. A key of its own: the relay would take the second
/// connection of the same key for a new one of this application and drop the first.
pub async fn check(app: &App, url: &str) -> Result<()> {
    let url = checked_url(url)?;
    let key = KeyPair::generate().map_err(AppError::internal)?;
    let endpoint = app.internet.relays.build(*key.seed(), &url).await;
    let endpoint = endpoint.map_err(AppError::internal)?;
    let online = Arc::new(tokio::sync::Notify::new());
    let watch = watch_relay(&endpoint, |on| {
        if on {
            online.notify_one();
        }
    });
    let answers = tokio::time::timeout(CHECK_LIMIT, async {
        tokio::select! {
            () = watch => false,
            () = online.notified() => true,
        }
    });
    let answers = answers.await.unwrap_or(false);
    endpoint.close().await;
    if answers {
        Ok(())
    } else {
        Err(AppError::new("relay_unreachable"))
    }
}

fn sign_room(app: &App, room_id: Uuid, relay_url: Option<String>) -> Result<()> {
    let org = app.admin.key()?;
    let old = app.db.room(room_id)?.doc;
    let mut room = old.verified_room()?;
    if room.relay_url == relay_url {
        return Ok(());
    }
    room.relay_url = relay_url;
    room.renew();
    let doc = sign_doc(DocKind::Room, &room, &org, old.chain.into_iter().next())?;
    app.db.update_room(&room, &doc)?;
    let url = room.relay_url.as_deref();
    let detail = url.map_or("off", |u| split_relay_url(u).0);
    app.db
        .audit("room_internet", Some(&room_id.to_string()), Some(detail))?;
    app.db.mark_changed()
}

/// Stores the address and gives it to every room that uses the internet.
pub fn save_url(app: &App, url: &str) -> Result<()> {
    app.admin.key()?;
    let url = checked_url(url)?;
    app.db.set_meta(M_RELAY_URL, &url)?;
    for room in app.db.rooms()? {
        if room.doc.verified_room()?.relay_url.is_some() {
            sign_room(app, room.room_id, Some(url.clone()))?;
        }
    }
    Ok(())
}

pub fn set_room(app: &App, room_id: Uuid, on: bool) -> Result<()> {
    let relay_url = on.then(|| checked_url(&stored_url(app)?)).transpose()?;
    sign_room(app, room_id, relay_url)
}

// ---- delivery of the room documents ----

fn doc_hash(doc: &SignedDoc) -> Result<String> {
    Ok(sha256_hex(&serde_json::to_vec(doc)?))
}

fn has(sync: &crate::db::RoomSync, agent: &crate::db::AgentRow, hash: &str) -> bool {
    sync.get(agent.agent_pk.as_str())
        .is_some_and(|sent| sent == hash)
}

/// The document and the version that answered.
fn sent_to(hash: &str, agent: &crate::db::AgentRow) -> String {
    format!("{hash} {}", agent.agent_ver.as_deref().unwrap_or_default())
}

/// One cycle: every computer on the local network gets the newest document of its room.
pub async fn sync(app: &App) -> Result<()> {
    let agents = app.db.agents()?;
    let sync = app.db.room_sync()?;
    let mut waiting = Vec::new();
    for room in app.db.rooms()? {
        let hash = doc_hash(&room.doc)?;
        let own = agents
            .iter()
            .filter(|a| a.room_id == room.room_id && a.state == ACTIVE);
        for a in own {
            let refused = app.internet.refused.holds(&a.agent_pk, sent_to(&hash, a));
            if !refused && !has(&sync, a, &hash) && app.engine.address(&a.agent_pk).is_ok() {
                waiting.push((a, room.doc.clone(), hash.clone()));
            }
        }
    }
    futures_util::stream::iter(waiting)
        .for_each_concurrent(PARALLEL, |(agent, doc, hash)| async move {
            let pk = &agent.agent_pk;
            let stored = match carry(app, pk, "room.put", doc).await {
                Ok(()) => app.db.room_sent(pk, &hash),
                // The next cycle finds our copy replaced.
                Err(e) if e.code == "conflict" => newer_room(app, agent.room_id, &e),
                Err(e) => {
                    if !e.is_network() {
                        // An older version does not know the command. It is asked again after
                        // its update or a new document.
                        app.internet.refused.add(pk, sent_to(&hash, agent), &e);
                    }
                    Err(e)
                }
            };
            match stored {
                Ok(()) => tracing::info!(agent = %pk, "room document delivered"),
                Err(e) => tracing::info!(agent = %pk, "room document not delivered: {e}"),
            }
        })
        .await;
    Ok(())
}

/// Takes the document that a computer has got from another application of the organization.
fn newer_room(app: &App, room_id: Uuid, answer: &AppError) -> Result<()> {
    let bad = || AppError::new("bad_request");
    let doc = answer.params.get("doc").cloned().ok_or_else(bad)?;
    let doc: SignedDoc = serde_json::from_value(doc).map_err(|_| bad())?;
    let theirs = doc.verified_room().map_err(|_| bad())?;
    let ours = app.db.room(room_id)?.doc.verified_room()?;
    let same = theirs.org_pk == ours.org_pk && theirs.room_id == room_id;
    if !same || !theirs.keeps_recovery(&ours) {
        return Err(bad());
    }
    if theirs.issued_ms > ours.issued_ms {
        app.db.update_room(&theirs, &doc)?;
        tracing::info!(%room_id, "newer room document");
    }
    Ok(())
}

/// Works also while the administration section is closed: the documents are signed already.
pub async fn sync_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(SYNC_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if let Err(e) = sync(&app).await {
            tracing::error!("room documents: {e}");
        }
    }
}
