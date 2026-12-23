//! Finding computers (1.9.2, 1.9.17, E.2).

use crate::app::App;
use crate::db::{ACTIVE, PENDING, REMOVED};
use crate::engine::Seen;
use crate::error::{AppError, Result};
use crate::scan::{due, expand};
use linor_core::consts::{
    DISCOVERY_INTERVAL_MS, PORT_DISCOVERY, SCAN_SWEEP_IDLE_MS, SCAN_SWEEP_MS,
};
use linor_core::crypto::{org_hash, Pk};
use linor_core::proto::{AgentState, Here};
use linor_net::discovery::DiscoveryClient;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

const SWEEP_TICK: Duration = Duration::from_millis(200);
const SCAN_NOW_GAP: Duration = Duration::from_millis(10);
const MAX_TEXT: usize = 64;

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

/// Processes one reply (1.9.2).
pub fn on_here(app: &App, here: &Here, ip: IpAddr) -> Result<()> {
    let IpAddr::V4(ip) = ip else { return Ok(()) };
    let Some(room_id) = here.room_id else {
        return Ok(());
    };
    let state = match here.state {
        AgentState::Unpaired => return Ok(()),
        AgentState::Pending => PENDING,
        AgentState::Active => ACTIVE,
    };
    if !app.db.rooms()?.iter().any(|r| r.room_id == room_id) {
        return Ok(());
    }
    let pk = &here.agent_pk;
    let name = clean(&here.pc_name);
    let known = app.db.find_agent(pk)?;
    // Set when the active computers, which the backup holds, become different.
    let mut changed = false;
    match &known {
        None => {
            app.db.insert_agent(pk, room_id, &name, state)?;
            tracing::info!(agent = %pk, state, "new computer");
            changed = state == ACTIVE;
        }
        // Moved to another room by the installer.
        Some(row) if row.room_id != room_id && [PENDING, ACTIVE].contains(&row.state.as_str()) => {
            app.db.move_agent(pk, room_id, state, &name)?;
            changed = row.state == ACTIVE || state == ACTIVE;
        }
        Some(row) => match (row.state.as_str(), state) {
            // Also a removed computer that was installed again.
            (PENDING | REMOVED, PENDING) => app.db.move_agent(pk, room_id, state, &name)?,
            // Approved from another teacher application.
            (PENDING, ACTIVE) => {
                app.db.move_agent(pk, room_id, state, &name)?;
                changed = true;
            }
            // `ignored` stays. An active row is never changed by an unsigned datagram.
            _ => {}
        },
    }
    if changed {
        app.db.mark_changed()?;
    }
    app.db.agent_seen(pk, ip, &clean(&here.ver))?;
    let seen = Seen {
        addr: SocketAddr::new(ip.into(), here.lan_port),
        at: Instant::now(),
    };
    app.engine.state().seen.insert(pk.clone(), seen);
    Ok(())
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
            while let Some((here, ip)) = replies.recv().await {
                if let Err(e) = on_here(&reader, &here, ip) {
                    tracing::error!("discovery reply: {e}");
                }
            }
        });
        tokio::spawn(this.clone().probe_loop());
        tokio::spawn(this.clone().sweep_loop());
        Ok(this)
    }

    fn org(&self) -> Option<String> {
        self.app.org_pk().ok()?.as_ref().map(org_hash)
    }

    async fn probe_loop(self: Arc<Self>) {
        let mut every = tokio::time::interval(Duration::from_millis(DISCOVERY_INTERVAL_MS));
        loop {
            every.tick().await;
            let Some(org) = self.org() else { continue };
            let mut ips = known_ips(&self.app).unwrap_or_default();
            ips.insert(Ipv4Addr::BROADCAST);
            ips.extend(broadcasts());
            let targets: Vec<SocketAddr> = ips.into_iter().map(target).collect();
            if let Err(e) = self.client.probe(&org, &targets).await {
                tracing::error!("probe: {e}");
            }
        }
    }

    /// Slow sweep of the manual ranges of all rooms.
    async fn sweep_loop(self: Arc<Self>) {
        let mut sweeps: HashMap<Uuid, Sweep> = HashMap::new();
        let mut every = tokio::time::interval(SWEEP_TICK);
        loop {
            every.tick().await;
            let Some(org) = self.org() else { continue };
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
                    let _ = self.client.probe_more(&org, target(ip)).await;
                }
            }
        }
    }

    /// The "Search" button: asks every address of the room now.
    pub async fn scan_now(&self, room_id: Uuid) -> Result<()> {
        let org = self.org().ok_or_else(|| AppError::new("not_configured"))?;
        for ip in expand(&self.app.db.scan_ranges(room_id)?)? {
            let _ = self.client.probe_more(&org, target(ip)).await;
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
        }
    }

    #[test]
    fn replies_change_the_list() {
        use AgentState::{Active, Pending, Unpaired};
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "password1").unwrap();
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
        on_here(&app, &here(&pk, Some(room), Active, "PC-1"), ip).unwrap();
        assert_eq!(get(), row(room, ACTIVE, "PC-1"));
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
        org::create(&app, "O", "T", "password1").unwrap();
        let room = rooms::create(&app, "R").unwrap();
        let other = rooms::create(&app, "S").unwrap();
        let ip: IpAddr = "10.0.0.5".parse().unwrap();
        let pk = KeyPair::generate().unwrap().public();
        let stale_after = |pk: &Pk, room, state| {
            app.db.mark_backup().unwrap();
            on_here(&app, &here(pk, Some(room), state, "PC"), ip).unwrap();
            app.db.backup_stale().unwrap()
        };
        assert!(!stale_after(&pk, room, Pending));
        assert!(!stale_after(&pk, other, Pending));
        assert!(stale_after(&pk, other, Active));
        assert!(!stale_after(&pk, other, Active));
        assert!(stale_after(&pk, room, Pending));
        assert!(!stale_after(&pk, room, Pending));
        let new = KeyPair::generate().unwrap().public();
        assert!(stale_after(&new, room, Active));
    }
}
