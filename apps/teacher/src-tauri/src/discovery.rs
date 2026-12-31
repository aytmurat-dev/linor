//! Finding computers (1.9.2, 1.9.17, E.2).

use crate::agents;
use crate::app::App;
use crate::db::{ACTIVE, IGNORED, PENDING, REMOVED};
use crate::engine::Seen;
use crate::error::{AppError, Result};
use crate::link::open;
use crate::revocations;
use crate::rotation;
use crate::scan::{due, expand};
use linor_core::consts::{
    ALPN_SESSION, DISCOVERY_INTERVAL_MS, PORT_DISCOVERY, SCAN_SWEEP_IDLE_MS, SCAN_SWEEP_MS,
};
use linor_core::crypto::{org_hash, Pk};
use linor_core::doc::{DocKind, MembershipDoc, SignedDoc};
use linor_core::permit::SignerCheck;
use linor_core::proto::{valid_pc_name, AgentState, Here};
use linor_net::discovery::DiscoveryClient;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

const SWEEP_TICK: Duration = Duration::from_millis(200);
const SCAN_NOW_GAP: Duration = Duration::from_millis(10);
const MAX_TEXT: usize = 64;
/// Computers that wait for the approval. Anyone in the network can make keys.
const MAX_PENDING: usize = 500;
/// A computer is asked for its approval again after this time.
const CHECK_AGAIN: Duration = Duration::from_secs(30);
const PARALLEL_CHECKS: usize = 8;

fn target(ip: Ipv4Addr) -> SocketAddr {
    SocketAddrV4::new(ip, PORT_DISCOVERY).into()
}

#[cfg(windows)]
fn broadcasts() -> Vec<Ipv4Addr> {
    match linor_win::net::ipv4_interfaces() {
        Ok(list) => list.into_iter().map(|i| i.broadcast).collect(),
        Err(e) => {
            tracing::error!("interfaces: {e}");
            Vec::new()
        }
    }
}

#[cfg(not(windows))]
fn broadcasts() -> Vec<Ipv4Addr> {
    Vec::new()
}

/// Text from an unauthenticated datagram: only shown, never trusted.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect()
}

/// Processes one reply (1.9.2). The computer has signed it, so it speaks only for itself.
/// `true`: what it says about its approval differs from what we know, see `check_membership`.
pub fn on_here(app: &App, here: &Here, ip: IpAddr) -> Result<bool> {
    let IpAddr::V4(ip) = ip else {
        return Ok(false);
    };
    let Some(room_id) = here.room_id else {
        return Ok(false);
    };
    let active = match here.state {
        AgentState::Unpaired => return Ok(false),
        AgentState::Pending => false,
        AgentState::Active => true,
    };
    if !app.db.rooms()?.iter().any(|r| r.room_id == room_id) {
        app.unknown_room.store(true, Ordering::Relaxed);
        return Ok(false);
    }
    let pk = &here.agent_pk;
    let name = clean(&here.pc_name);
    let known = app.db.find_agent(pk)?;
    if rotation::is_left(app, pk)? {
        // What it says about its documents is about those of the former key.
        found(app, here, ip)?;
        return Ok(false);
    }
    let mut lost = false;
    let proven = match &known {
        None => {
            let agents = app.db.agents()?;
            if agents.iter().filter(|a| a.state == PENDING).count() >= MAX_PENDING {
                tracing::warn!(agent = %pk, "too many computers wait for the approval");
                return Ok(false);
            }
            app.db.insert_agent(pk, room_id, &name, PENDING)?;
            tracing::info!(agent = %pk, active, "new computer");
            false
        }
        Some(row) => match row.state.as_str() {
            // Moved to another room by the installer.
            PENDING | ACTIVE if row.room_id != room_id => {
                app.db.move_agent(pk, room_id, PENDING, &name)?;
                if row.state == ACTIVE {
                    app.db.mark_changed()?;
                }
                false
            }
            ACTIVE => {
                // Renamed from another teacher application.
                if active && row.pc_name != name && valid_pc_name(&name) {
                    app.db.rename_agent(pk, &name)?;
                    app.db.mark_changed()?;
                }
                if row.membership_doc.is_some() {
                    app.db.set_kept(pk, room_id, row.base_serial, &here.kept)?;
                }
                // It has lost the approval: an administrator gives it back.
                lost = !active && row.membership_doc.is_some() && app.admin.is_unlocked();
                row.membership_doc.is_some()
            }
            PENDING => {
                if row.pc_name != name {
                    app.db.rename_agent(pk, &name)?;
                }
                false
            }
            // Installed again after the removal.
            REMOVED if !active => {
                app.db.move_agent(pk, room_id, PENDING, &name)?;
                true
            }
            // It was away when it was removed, or a new permit does not name it any more.
            REMOVED => row.membership_doc.is_some() && !app.admin.is_unlocked(),
            // `ignored` stays.
            _ => true,
        },
    };
    found(app, here, ip)?;
    Ok(lost || (active && !proven))
}

fn found(app: &App, here: &Here, ip: Ipv4Addr) -> Result<()> {
    let pk = &here.agent_pk;
    app.db.agent_seen(pk, ip)?;
    app.update.heard(pk, clean(&here.ver));
    let seen = Seen {
        addr: SocketAddr::new(ip.into(), here.lan_port),
        at: Instant::now(),
        lesson_of: here.lesson_of.as_deref().map(clean),
        asks_install: here.asks_install,
    };
    app.engine.state().seen.insert(pk.clone(), seen);
    Ok(())
}

/// The document says that an administrator of the organization has approved this computer for
/// the room.
fn proves(app: &App, doc: &SignedDoc, pk: &Pk, room_id: Uuid) -> Result<bool> {
    let org_pk = app
        .org_pk()?
        .ok_or_else(|| AppError::new("not_configured"))?;
    let payload = match doc.payload::<MembershipDoc>() {
        Ok(payload) if doc.kind == DocKind::Membership => payload,
        _ => return Ok(false),
    };
    // The permit of a deputy may have ended since the approval, but not have been revoked.
    let revoked: Vec<Uuid> = revocations::all(app)?.into_iter().collect();
    let signer = SignerCheck {
        org_pk: &org_pk,
        room_id: Some(room_id),
        revoked: &revoked,
    };
    let signed = signer.stored_admin(doc, payload.approved_ms).is_ok();
    Ok(signed && payload.agent_pk == *pk && payload.room_id == room_id)
}

/// Asks a computer for the proof of its approval; with it the row becomes active. A removed
/// computer that still has our approval loses it now, and one that has lost it gets it again.
pub async fn check_membership(app: &App, pk: &Pk) -> Result<()> {
    let row = app.db.agent(pk)?;
    if row.state == ACTIVE {
        if let Some(doc) = row.membership_doc {
            return agents::approve_again(app, pk, doc).await;
        }
    }
    let addr = app.engine.address(pk)?;
    let (rpc, hello) = open(app, pk, addr, ALPN_SESSION).await?;
    rpc.close();
    let row = app.db.agent(pk)?;
    let Some(doc) = hello.membership else {
        return Ok(());
    };
    // The approval that ended with the removal is not one for the computer that came back.
    if row.membership_doc.as_ref() == Some(&doc) {
        if row.state == REMOVED {
            agents::unpair(app, pk).await?;
            tracing::info!(agent = %pk, "taken out of the room after the removal");
        }
        return Ok(());
    }
    let removed = row.state == REMOVED && row.membership_doc.is_some();
    if removed || row.state == IGNORED {
        return Ok(());
    }
    if !proves(app, &doc, pk, row.room_id)? {
        tracing::warn!(agent = %pk, "the approval of this computer is not valid");
        return Ok(());
    }
    let name = clean(&hello.pc_name);
    app.db.approve_agent(pk, &name, &doc)?;
    app.policy_refused.forget(pk);
    app.list_refused.forget(pk);
    tracing::info!(agent = %pk, "approved by another application");
    app.db.mark_changed()
}

/// Limits the questions of `check_membership`.
#[derive(Default)]
struct Checks(HashMap<Pk, Instant>);

impl Checks {
    fn due(&mut self, pk: &Pk, now: Instant) -> bool {
        self.0.retain(|_, at| now - *at < CHECK_AGAIN);
        if self.0.contains_key(pk) {
            return false;
        }
        self.0.insert(pk.clone(), now);
        true
    }
}

/// Addresses that every cycle asks directly.
fn known_ips(app: &App) -> Result<HashSet<Ipv4Addr>> {
    Ok(app.db.agents()?.iter().filter_map(|a| a.last_ip).collect())
}

pub struct Discovery {
    app: Arc<App>,
    client: DiscoveryClient,
}

impl Discovery {
    /// Starts probing. Runs until the application ends.
    pub async fn start(app: Arc<App>) -> Result<Arc<Self>> {
        let any = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0).into();
        let (client, mut replies) = DiscoveryClient::bind(any)
            .await
            .map_err(AppError::internal)?;
        let this = Arc::new(Self { app, client });
        let reader = this.app.clone();
        tokio::spawn(async move {
            let mut checks = Checks::default();
            let places = Arc::new(Semaphore::new(PARALLEL_CHECKS));
            while let Some((here, ip)) = replies.recv().await {
                match on_here(&reader, &here, ip) {
                    Ok(false) => {}
                    Ok(true) => {
                        let Ok(place) = places.clone().try_acquire_owned() else {
                            continue;
                        };
                        if checks.due(&here.agent_pk, Instant::now()) {
                            let app = reader.clone();
                            tokio::spawn(async move {
                                let _place = place;
                                if let Err(e) = check_membership(&app, &here.agent_pk).await {
                                    tracing::info!(agent = %here.agent_pk, "approval: {e}");
                                }
                            });
                        }
                    }
                    Err(e) => tracing::error!("discovery reply: {e}"),
                }
            }
        });
        tokio::spawn(this.clone().probe_loop());
        tokio::spawn(this.clone().sweep_loop());
        Ok(this)
    }

    /// Also the former key, until every computer has the new one.
    fn orgs(&self) -> Vec<String> {
        let former = rotation::former(&self.app).ok().flatten();
        let own = self.app.org_pk().ok().flatten();
        let keys = own.into_iter().chain(former.map(|f| f.org_pk));
        keys.map(|pk| org_hash(&pk)).collect()
    }

    async fn probe_loop(self: Arc<Self>) {
        let mut every = tokio::time::interval(Duration::from_millis(DISCOVERY_INTERVAL_MS));
        every.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            let orgs = self.orgs();
            if orgs.is_empty() {
                continue;
            }
            let mut ips = known_ips(&self.app).unwrap_or_default();
            ips.insert(Ipv4Addr::BROADCAST);
            ips.extend(broadcasts());
            let targets: Vec<SocketAddr> = ips.into_iter().map(target).collect();
            for org in orgs {
                if let Err(e) = self.client.probe(&org, &targets).await {
                    tracing::error!("probe: {e}");
                }
            }
        }
    }

    /// Slow sweep of the manual ranges of all rooms.
    async fn sweep_loop(self: Arc<Self>) {
        let mut sweeps: HashMap<Uuid, Sweep> = HashMap::new();
        let mut every = tokio::time::interval(SWEEP_TICK);
        every.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            let orgs = self.orgs();
            let Ok(rooms) = self.app.db.rooms() else {
                continue;
            };
            let selected = self.app.engine.state().selected;
            sweeps.retain(|id, _| rooms.iter().any(|r| r.room_id == *id));
            for room in rooms {
                let ranges = self.app.db.scan_ranges(room.room_id).unwrap_or_default();
                let period = Duration::from_millis(if selected == Some(room.room_id) {
                    SCAN_SWEEP_MS
                } else {
                    SCAN_SWEEP_IDLE_MS
                });
                let sweep = sweeps.entry(room.room_id).or_default();
                let known = || known_ips(&self.app).unwrap_or_default();
                for ip in sweep.step(ranges, period, known, Instant::now()) {
                    for org in &orgs {
                        let _ = self.client.probe_more(org, target(ip)).await;
                    }
                }
            }
        }
    }

    /// The "Search" button: asks every address of the room now.
    pub async fn scan_now(&self, room_id: Uuid) -> Result<()> {
        let orgs = self.orgs();
        if orgs.is_empty() {
            return Err(AppError::new("not_configured"));
        }
        for ip in expand(&self.app.db.scan_ranges(room_id)?)? {
            for org in &orgs {
                let _ = self.client.probe_more(org, target(ip)).await;
            }
            tokio::time::sleep(SCAN_NOW_GAP).await;
        }
        Ok(())
    }
}

/// One pass over the ranges of a room.
#[derive(Default)]
struct Sweep {
    ranges: Vec<String>,
    period: Duration,
    started: Option<Instant>,
    addrs: Vec<Ipv4Addr>,
    sent: usize,
}

impl Sweep {
    fn new(ranges: Vec<String>, period: Duration, known: &HashSet<Ipv4Addr>, now: Instant) -> Self {
        let mut addrs = expand(&ranges).unwrap_or_default();
        addrs.retain(|ip| !known.contains(ip));
        Self {
            ranges,
            period,
            started: Some(now),
            addrs,
            sent: 0,
        }
    }

    /// Addresses to ask now. A finished pass gives its last addresses before a new one starts.
    fn step(
        &mut self,
        ranges: Vec<String>,
        period: Duration,
        known: impl Fn() -> HashSet<Ipv4Addr>,
        now: Instant,
    ) -> Vec<Ipv4Addr> {
        if self.started.is_none() || self.ranges != ranges || self.period != period {
            *self = Self::new(ranges.clone(), period, &known(), now);
        }
        let elapsed = self.started.map(|t| now - t).unwrap_or_default();
        let until = due(self.addrs.len(), elapsed, period).max(self.sent);
        let out = self.addrs[self.sent..until].to_vec();
        self.sent = until;
        if elapsed >= period {
            *self = Self::new(ranges, period, &known(), now);
        }
        out
    }
}

/// Last known address and the time since the last reply.
pub fn last_seen(app: &App, pk: &Pk) -> bool {
    app.engine.state().seen.get(pk).is_some_and(Seen::online)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::IGNORED;
    use crate::testing::TempDir;
    use crate::{org, rooms};
    use linor_core::crypto::KeyPair;
    use linor_core::proto::Kept;

    fn here(pk: &Pk, room_id: Option<Uuid>, state: AgentState, name: &str) -> Here {
        Here {
            v: 1,
            nonce: String::new(),
            agent_pk: pk.clone(),
            lan_port: 47801,
            state,
            room_id,
            pc_name: name.into(),
            ver: "0.1.0".into(),
            kept: Kept::default(),
            ip: "10.0.0.5".parse().unwrap(),
            sig: String::new(),
            lesson_of: None,
            asks_install: false,
        }
    }

    #[test]
    fn replies_change_the_list() {
        use AgentState::{Active, Pending, Unpaired};
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        let room = rooms::create(&app, "R").unwrap();
        let other = rooms::create(&app, "S").unwrap();
        let pk = KeyPair::generate().unwrap().public();
        let ip: IpAddr = "10.0.0.5".parse().unwrap();
        let get = || {
            let a = app.db.agent(&pk).unwrap();
            (a.room_id, a.state, a.pc_name)
        };
        let row = |room: Uuid, state: &str, name: &str| (room, state.to_owned(), name.to_owned());

        // Unknown rooms and unpaired computers are dropped.
        on_here(&app, &here(&pk, Some(Uuid::new_v4()), Pending, "A"), ip).unwrap();
        on_here(&app, &here(&pk, None, Unpaired, "A"), ip).unwrap();
        assert!(app.db.agents().unwrap().is_empty());

        on_here(&app, &here(&pk, Some(room), Pending, "A\u{7}"), ip).unwrap();
        assert_eq!(get(), row(room, PENDING, "A"));
        assert!(last_seen(&app, &pk));
        assert_eq!(
            app.db.agent(&pk).unwrap().last_ip.unwrap().to_string(),
            "10.0.0.5"
        );
        on_here(&app, &here(&pk, Some(room), Pending, "B"), ip).unwrap();
        assert_eq!(get(), row(room, PENDING, "B"));

        app.db.set_agent_state(&pk, IGNORED).unwrap();
        on_here(&app, &here(&pk, Some(room), Pending, "C"), ip).unwrap();
        assert_eq!(get(), row(room, IGNORED, "B"));

        app.db.set_agent_state(&pk, PENDING).unwrap();
        // Its word is not enough: the approval has to be proven.
        assert!(on_here(&app, &here(&pk, Some(room), Active, "PC-1"), ip).unwrap());
        assert_eq!(get(), row(room, PENDING, "PC-1"));
        app.db.set_agent_state(&pk, ACTIVE).unwrap();
        // A forged or late reply does not take the approval away.
        on_here(&app, &here(&pk, Some(room), Pending, "X"), ip).unwrap();
        assert_eq!(get(), row(room, ACTIVE, "PC-1"));

        on_here(&app, &here(&pk, Some(other), Pending, "X"), ip).unwrap();
        assert_eq!(get(), row(other, PENDING, "X"));
        app.db.set_agent_state(&pk, REMOVED).unwrap();
        on_here(&app, &here(&pk, Some(other), Active, "X"), ip).unwrap();
        assert_eq!(get(), row(other, REMOVED, "X"));
        on_here(&app, &here(&pk, Some(other), Pending, "Y"), ip).unwrap();
        assert_eq!(get(), row(other, PENDING, "Y"));
    }

    #[test]
    fn sweep_asks_every_unknown_address_once() {
        let known = || HashSet::from(["10.0.0.1".parse().unwrap()]);
        let period = Duration::from_millis(SCAN_SWEEP_MS);
        for (range, count) in [
            ("10.1.5.20", 1),
            ("10.0.0.0/29", 5),
            ("10.1.0.0-10.1.3.255", 1024),
        ] {
            let mut sweep = Sweep::default();
            let start = Instant::now();
            let mut asked = Vec::new();
            let mut now = start;
            // Ticks as in `sweep_loop`, until the one that ends the pass.
            loop {
                asked.extend(sweep.step(vec![range.into()], period, known, now));
                if now - start >= period {
                    break;
                }
                now += SWEEP_TICK;
            }
            assert_eq!(asked.len(), count, "{range}");
            assert_eq!(asked.iter().collect::<HashSet<_>>().len(), count);
            // The next pass starts again.
            let next = sweep.step(vec![range.into()], period, known, now + SWEEP_TICK);
            assert_eq!(next[0], asked[0]);
        }
    }

    #[test]
    fn active_computers_make_the_backup_stale() {
        use AgentState::{Active, Pending};
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        let room = rooms::create(&app, "R").unwrap();
        let other = rooms::create(&app, "S").unwrap();
        let ip: IpAddr = "10.0.0.5".parse().unwrap();
        let pk = KeyPair::generate().unwrap().public();
        let stale_after = |pk: &Pk, room, state| {
            let seen = app.db.changed_ms().unwrap();
            app.db.mark_backup(seen).unwrap();
            on_here(&app, &here(pk, Some(room), state, "PC"), ip).unwrap();
            app.db.backup_stale().unwrap()
        };
        assert!(!stale_after(&pk, room, Pending));
        assert!(!stale_after(&pk, other, Active));
        app.db.set_agent_state(&pk, ACTIVE).unwrap();
        assert!(!stale_after(&pk, other, Active));
        assert!(stale_after(&pk, room, Pending));
        assert!(!stale_after(&pk, room, Pending));
    }
}
