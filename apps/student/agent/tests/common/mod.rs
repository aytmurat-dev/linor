//! An agent core running inside the test, on loopback and in a temporary directory.
#![allow(dead_code)]

use linor_agent::app::{App, Config};
use linor_agent::net::{Building, NetEndpoints};
use linor_agent::pipes::{serve_helper, serve_ui};
use linor_agent::platform::Platform;
use linor_agent::run::Agent;
use linor_agent::state::{load, state_file};
use linor_core::consts::{
    AGENT_DB_FILE, ALPN_ADMIN, ALPN_SESSION, BIN_DIR, COUNTERS_FILE, MEMBERSHIP_FILE, ROOM_FILE,
    STATE_DIR, TEMPLATES_DIR, TMP_DIR, UPDATES_DIR,
};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::dnscfg::Adapter;
use linor_core::doc::{sign_doc, DocKind, MembershipDoc, PermitDoc, Role, RoomDoc, SignedDoc};
use linor_core::freeze::{UwfCmd, UwfStatus};
use linor_core::proto::{ErrCode, HelloArgs, HelloData, HelperMsg, PowerAction, UiMsg};
use linor_core::time::{now_ms, FakeClock};
use linor_core::updaters::{Change, Updaters};
use linor_net::endpoint::{bind_endpoint, lan_addr, EndpointError};
use linor_net::frame::{read_json, write_json};
use linor_net::iroh::Endpoint;
use linor_net::rpc::{RpcClient, RpcError};
use linor_store::Db;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::DuplexStream;
use tokio::task::JoinHandle;
use uuid::Uuid;

const LOOPBACK: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
const DAY: i64 = 86_400_000;

pub struct FakePlatform {
    /// Free disk space in bytes.
    pub free: AtomicU64,
    /// Programs of the student.
    pub programs: Mutex<Vec<(u32, String)>>,
    pub powers: Mutex<Vec<(PowerAction, u32)>>,
    pub keys: Mutex<Vec<bool>>,
    pub flushes: AtomicU32,
    pub adapters: Mutex<Vec<Adapter>>,
    /// How many of the next key changes fail.
    pub key_failures: AtomicU32,
    pub uptime: AtomicI64,
    /// `None`: the state cannot be read.
    pub uwf: Mutex<Option<UwfStatus>>,
    pub uwf_cmds: Mutex<Vec<UwfCmd>>,
    pub prepared: AtomicU32,
    pub updaters: Mutex<Updaters>,
}

impl Default for FakePlatform {
    fn default() -> Self {
        Self {
            free: AtomicU64::new(1 << 40),
            programs: Mutex::default(),
            powers: Mutex::default(),
            keys: Mutex::default(),
            flushes: AtomicU32::default(),
            adapters: Mutex::default(),
            key_failures: AtomicU32::default(),
            uptime: AtomicI64::new(1000),
            uwf: Mutex::new(Some(UwfStatus::off())),
            uwf_cmds: Mutex::default(),
            prepared: AtomicU32::default(),
            updaters: Mutex::default(),
        }
    }
}

impl Platform for FakePlatform {
    fn active_user(&self) -> Option<String> {
        Some("Student".into())
    }
    fn power(&self, action: PowerAction, delay_s: u32) -> anyhow::Result<()> {
        self.powers.lock().unwrap().push((action, delay_s));
        Ok(())
    }
    fn adapters(&self) -> anyhow::Result<Vec<Adapter>> {
        Ok(self.adapters.lock().unwrap().clone())
    }
    fn use_dns_proxy(&self, index: u32) -> anyhow::Result<()> {
        let mut adapters = self.adapters.lock().unwrap();
        let adapter = adapters.iter_mut().find(|a| a.index == index).unwrap();
        adapter.dns_v4 = vec![Ipv4Addr::LOCALHOST];
        adapter.static_v4.clone_from(&adapter.dns_v4);
        Ok(())
    }
    fn flush_dns(&self) -> anyhow::Result<()> {
        self.flushes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn free_space(&self, _dir: &Path) -> anyhow::Result<u64> {
        Ok(self.free.load(Ordering::SeqCst))
    }
    fn launcher_version(&self) -> String {
        "0.1.0".into()
    }
    fn uptime_ms(&self) -> i64 {
        self.uptime.load(Ordering::SeqCst)
    }
    fn memory(&self) -> anyhow::Result<u64> {
        Ok(8 << 30)
    }
    fn uwf_status(&self) -> anyhow::Result<UwfStatus> {
        let status = self.uwf.lock().unwrap().clone();
        status.ok_or_else(|| anyhow::anyhow!("test failure"))
    }
    fn uwf(&self, cmd: &UwfCmd) -> anyhow::Result<()> {
        self.uwf_cmds.lock().unwrap().push(cmd.clone());
        let mut uwf = self.uwf.lock().unwrap();
        let uwf = uwf.as_mut().unwrap();
        match cmd {
            UwfCmd::FilterEnable => uwf.next_enabled = true,
            UwfCmd::FilterDisable => uwf.next_enabled = false,
            UwfCmd::ProtectVolume => uwf.volume_next = true,
            _ => {}
        }
        Ok(())
    }
    fn prepare_shared_dir(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn prepare_freeze(&self, folder_name: &str) -> anyhow::Result<()> {
        assert!(!folder_name.is_empty() && !folder_name.contains("freeze."));
        self.prepared.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn updaters(&self) -> anyhow::Result<Updaters> {
        Ok(self.updaters.lock().unwrap().clone())
    }
    fn change_updater(&self, change: &Change) -> anyhow::Result<()> {
        self.updaters.lock().unwrap().apply(change);
        Ok(())
    }
    fn update_defender(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn session_programs(&self) -> anyhow::Result<Vec<(u32, String)>> {
        Ok(self.programs.lock().unwrap().clone())
    }
    fn end_program(&self, pid: u32, name: &str) -> anyhow::Result<()> {
        let mut programs = self.programs.lock().unwrap();
        programs.retain(|(p, n)| *p != pid || n != name);
        Ok(())
    }
    fn set_focus_keys(&self, on: bool) -> anyhow::Result<()> {
        self.keys.lock().unwrap().push(on);
        let failures = &self.key_failures;
        if failures.load(Ordering::SeqCst) > 0 {
            failures.fetch_sub(1, Ordering::SeqCst);
            anyhow::bail!("test failure");
        }
        Ok(())
    }
}

pub struct Teacher {
    pub key: KeyPair,
    pub endpoint: Endpoint,
    pub permit: SignedDoc,
}

/// Makes endpoints on loopback without a relay and remembers what was asked for.
#[derive(Default)]
pub struct FakeNet {
    pub relays: Mutex<Vec<String>>,
    pub addr: Mutex<Option<std::net::SocketAddr>>,
    /// How many of the next attempts fail.
    pub failures: AtomicU32,
}

impl NetEndpoints for FakeNet {
    fn build<'a>(&'a self, seed: [u8; 32], relay_url: &'a str) -> Building<'a> {
        Box::pin(async move {
            self.relays.lock().unwrap().push(relay_url.into());
            let left = |n: u32| n.checked_sub(1);
            let failing = self
                .failures
                .try_update(Ordering::SeqCst, Ordering::SeqCst, left);
            if failing.is_ok() {
                return Err(EndpointError::Bind("test".into()));
            }
            let endpoint = bind_endpoint(&seed, LOOPBACK).await?;
            *self.addr.lock().unwrap() = endpoint.bound_sockets().first().copied();
            Ok(endpoint)
        })
    }
}

struct Place {
    org: KeyPair,
    room: RoomDoc,
    peers: Vec<std::net::SocketAddr>,
}

pub struct TestAgent {
    pub net: Arc<FakeNet>,
    pub dir: PathBuf,
    pub org: KeyPair,
    pub room: RoomDoc,
    pub app: Arc<App>,
    pub platform: Arc<FakePlatform>,
    /// Stands still until a test moves it.
    pub clock: Arc<FakeClock>,
    pub addr: std::net::SocketAddr,
    pub discovery: std::net::SocketAddr,
    pub task: JoinHandle<()>,
    /// Endpoints of the teachers: a connection ends with its endpoint.
    endpoints: Mutex<Vec<Endpoint>>,
}

impl TestAgent {
    /// `member`: start in the `active` state instead of `pending`.
    pub async fn start(member: bool, lesson_ttl_ms: u64) -> Self {
        Self::start_on(member, lesson_ttl_ms, FakePlatform::default(), json!({})).await
    }

    /// `counters`: content of `counters.json`.
    pub async fn start_on(
        member: bool,
        lesson_ttl_ms: u64,
        platform: FakePlatform,
        counters: Value,
    ) -> Self {
        let org = KeyPair::generate().unwrap();
        let room = RoomDoc {
            org_pk: org.public(),
            org_name: "Org".into(),
            room_id: Uuid::new_v4(),
            room_name: "Room".into(),
            relay_url: None,
            created_ms: now_ms(),
        };
        let place = Place {
            org,
            room,
            peers: Vec::new(),
        };
        Self::start_in(place, member, lesson_ttl_ms, platform, counters).await
    }

    /// Another computer of the same room; it looks for others at `peers`.
    pub async fn neighbour(&self, peers: Vec<std::net::SocketAddr>) -> Self {
        let place = Place {
            org: KeyPair::from_seed(&self.org.seed()),
            room: self.room.clone(),
            peers,
        };
        Self::start_in(place, true, 60_000, FakePlatform::default(), json!({})).await
    }

    async fn start_in(
        place: Place,
        member: bool,
        lesson_ttl_ms: u64,
        platform: FakePlatform,
        counters: Value,
    ) -> Self {
        let Place { org, room, peers } = place;
        let dir = std::env::temp_dir().join(format!("linor-agent-it-{}", Uuid::new_v4()));
        std::fs::create_dir_all(dir.join(STATE_DIR)).unwrap();
        std::fs::create_dir_all(dir.join(TMP_DIR)).unwrap();
        for name in [BIN_DIR, UPDATES_DIR] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        std::fs::create_dir_all(dir.join(STATE_DIR).join(TEMPLATES_DIR)).unwrap();
        let write = |name: &str, doc: &SignedDoc| {
            std::fs::write(state_file(&dir, name), serde_json::to_vec(doc).unwrap()).unwrap();
        };
        write(
            ROOM_FILE,
            &sign_doc(DocKind::Room, &room, &org, None).unwrap(),
        );
        if member {
            let pk = load(&dir, now_ms()).unwrap().identity.public();
            write(
                MEMBERSHIP_FILE,
                &membership(&org, room.room_id, &pk, "PC-01"),
            );
        }
        let loaded = load(&dir, now_ms()).unwrap();
        let db = Db::open(&dir.join(AGENT_DB_FILE)).unwrap();
        std::fs::write(state_file(&dir, COUNTERS_FILE), counters.to_string()).unwrap();
        let platform = Arc::new(platform);
        let net = Arc::new(FakeNet::default());
        let cfg = Config {
            data_dir: dir.clone(),
            lan_addr: LOOPBACK,
            discovery_addr: LOOPBACK,
            dns_addrs: vec![LOOPBACK.into()],
            lesson_ttl: Duration::from_millis(lesson_ttl_ms),
            revoked_check: Duration::from_millis(200),
            release_pk: org.public().to_string(),
            net: net.clone(),
            peers,
        };
        let clock = Arc::new(FakeClock::new(now_ms()));
        let app = App::with_clock(cfg, loaded, db, platform.clone(), clock.clone());
        let agent = Agent::start(app.clone()).await.unwrap();
        Self {
            addr: agent.lan_addr().unwrap(),
            discovery: agent.discovery_addr(),
            task: tokio::spawn(agent.wait()),
            dir,
            org,
            room,
            app,
            platform,
            clock,
            net,
            endpoints: Mutex::default(),
        }
    }

    pub async fn teacher(&self, name: &str, roles: &[Role]) -> Teacher {
        self.teacher_with(name, roles, &self.org, now_ms() + 30 * DAY)
            .await
    }

    pub async fn teacher_with(
        &self,
        name: &str,
        roles: &[Role],
        org: &KeyPair,
        not_after_ms: i64,
    ) -> Teacher {
        let key = KeyPair::generate().unwrap();
        let permit = PermitDoc {
            serial: Uuid::new_v4(),
            holder_pk: key.public(),
            holder_name: name.into(),
            roles: roles.to_vec(),
            rooms: vec!["*".into()],
            not_before_ms: not_after_ms - 60 * DAY,
            not_after_ms,
        };
        let endpoint = bind_endpoint(&key.seed(), LOOPBACK).await.unwrap();
        self.endpoints.lock().unwrap().push(endpoint.clone());
        Teacher {
            endpoint,
            permit: sign_doc(DocKind::Permit, &permit, org, None).unwrap(),
            key,
        }
    }

    pub async fn connect(&self, t: &Teacher, alpn: &[u8]) -> Result<RpcClient, RpcError> {
        self.connect_to(self.addr, t, alpn).await
    }

    pub async fn connect_to(
        &self,
        addr: std::net::SocketAddr,
        t: &Teacher,
        alpn: &[u8],
    ) -> Result<RpcClient, RpcError> {
        let addr = lan_addr(&self.app.agent_pk(), addr).unwrap();
        RpcClient::connect(&t.endpoint, addr, alpn).await
    }

    /// Gives the room a relay and waits for the internet endpoint.
    pub async fn start_net(&self, relay: &str) -> std::net::SocketAddr {
        let t = self.teacher("Admin", &[Role::Admin]).await;
        let doc = self.room_doc(relay);
        ok(&self.admin(&t).await, "room.put", json!({ "doc": doc })).await;
        let up = || self.app.net_up.load(Ordering::Relaxed);
        wait_for("no internet endpoint", up).await;
        let addr = *self.net.addr.lock().unwrap();
        addr.unwrap()
    }

    /// The document of this room with another relay; an empty one means none.
    pub fn room_doc(&self, relay: &str) -> SignedDoc {
        let relay_url = (!relay.is_empty()).then(|| relay.to_owned());
        let room = RoomDoc {
            relay_url,
            ..self.room.clone()
        };
        sign_doc(DocKind::Room, &room, &self.org, None).unwrap()
    }

    pub async fn hello(
        &self,
        t: &Teacher,
        alpn: &[u8],
    ) -> Result<(RpcClient, HelloData), RpcError> {
        self.hello_at(self.addr, t, alpn).await
    }

    pub async fn hello_at(
        &self,
        addr: std::net::SocketAddr,
        t: &Teacher,
        alpn: &[u8],
    ) -> Result<(RpcClient, HelloData), RpcError> {
        let rpc = self.connect_to(addr, t, alpn).await?;
        let args = HelloArgs {
            permit: t.permit.clone(),
            app_ver: "0".into(),
            lang: "uz-Latn".into(),
        };
        let data = rpc.call("hello", &args).await?;
        Ok((rpc, data))
    }

    pub async fn session(&self, t: &Teacher) -> RpcClient {
        self.hello(t, ALPN_SESSION).await.unwrap().0
    }

    pub async fn admin(&self, t: &Teacher) -> RpcClient {
        self.hello(t, ALPN_ADMIN).await.unwrap().0
    }

    /// Publishes a policy signed by the organization; `settings` are the parts of F.1.
    pub async fn put_policy(&self, serial: u64, settings: Value) {
        let mut payload = json!({
            "serial": serial, "room_id": self.room.room_id, "issued_ms": now_ms()
        });
        for (name, value) in settings.as_object().unwrap() {
            payload[name] = value.clone();
        }
        let doc = sign_doc(DocKind::PolicyBase, &payload, &self.org, None).unwrap();
        let t = self.teacher("Admin", &[Role::Admin]).await;
        ok(&self.admin(&t).await, "policy.put", json!({ "doc": doc })).await;
    }

    /// A helper that has said that it is ready.
    pub async fn helper(&self) -> DuplexStream {
        let (mut ours, theirs) = tokio::io::duplex(1 << 20);
        let app = self.app.clone();
        let rx = app.helper.attach();
        tokio::spawn(async move {
            if serve_helper(&app, theirs, rx).await.is_err() {
                app.helper_gone();
            }
        });
        let ready = HelperMsg::Ready {
            session_id: 1,
            user: "Student".into(),
        };
        write_json(&mut ours, &ready).await.unwrap();
        let first: HelperMsg = next(&mut ours).await;
        assert!(matches!(first, HelperMsg::Lock { .. }));
        ours
    }

    /// A student UI that has said that it is ready.
    pub async fn ui(&self) -> DuplexStream {
        let (mut ours, theirs) = tokio::io::duplex(1 << 20);
        let app = self.app.clone();
        let rx = app.ui.attach();
        tokio::spawn(async move { serve_ui(&app, theirs, rx).await.map_err(|_| ()) });
        let ready = UiMsg::Ready { session_id: 1 };
        write_json(&mut ours, &ready).await.unwrap();
        ours
    }

    pub fn events(&self) -> Vec<(String, Value)> {
        self.app.db.flush().unwrap();
        let rows = self.app.db.events_after(0, 1000).unwrap();
        rows.into_iter()
            .map(|r| {
                let detail = r.detail.map(|d| serde_json::from_str(&d).unwrap());
                (r.kind, detail.unwrap_or(Value::Null))
            })
            .collect()
    }
}

impl Drop for TestAgent {
    fn drop(&mut self) {
        self.app.shutdown.send_replace(true);
        self.task.abort();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn membership(org: &KeyPair, room_id: Uuid, agent_pk: &Pk, name: &str) -> SignedDoc {
    let payload = MembershipDoc {
        room_id,
        agent_pk: agent_pk.clone(),
        pc_name: name.into(),
        approved_ms: now_ms(),
    };
    sign_doc(DocKind::Membership, &payload, org, None).unwrap()
}

pub async fn wait_for(what: &str, ready: impl Fn() -> bool) {
    for _ in 0..200 {
        if ready() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("{what}");
}

/// The next message on a pipe.
pub async fn next<T: DeserializeOwned>(pipe: &mut DuplexStream) -> T {
    let message = tokio::time::timeout(Duration::from_secs(10), read_json(pipe));
    message.await.unwrap().unwrap()
}

/// Passes over other messages of the UI until `pick` accepts one.
pub async fn ui_until<T>(ui: &mut DuplexStream, pick: impl Fn(&UiMsg) -> Option<T>) -> T {
    loop {
        let message = next(ui).await;
        if let Some(found) = pick(&message) {
            return found;
        }
    }
}

/// Without a message for a moment.
pub async fn quiet(pipe: &mut DuplexStream) {
    let read = read_json::<_, Value>(pipe);
    if let Ok(message) = tokio::time::timeout(Duration::from_millis(300), read).await {
        panic!("unexpected {message:?}");
    }
}

pub async fn code(rpc: &RpcClient, op: &str, args: Value) -> ErrCode {
    match rpc.call::<Value>(op, &args).await {
        Ok(v) => panic!("{op} must fail, got {v}"),
        Err(e) => e.remote_code().unwrap_or_else(|| panic!("{op}: {e}")),
    }
}

pub async fn ok(rpc: &RpcClient, op: &str, args: Value) -> Value {
    rpc.call(op, &args)
        .await
        .unwrap_or_else(|e| panic!("{op}: {e}"))
}

pub fn claim(id: Uuid, force: bool) -> Value {
    json!({"lesson_id": id, "owner_name": "ignored", "force": force})
}
