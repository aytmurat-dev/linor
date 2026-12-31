//! The lesson manager against real agent cores on loopback (1.9.18).

use crate::admin::Pass;
use crate::app::App;
use crate::engine::{snapshot, PcInfo, RoomSnapshot, Seen, Timing};
use crate::internet::{self, Relays};
use crate::journal::LogFilter;
use crate::lesson::{AllWord, Targets};
use crate::permits_tests::enter;
use crate::testing::TempDir;
use crate::{agents, lesson, link, org, policy, rooms, roster, saved, seats, share, students};
use linor_agent::app::{App as AgentApp, Config};
use linor_agent::installs::InstallTimes;
use linor_agent::net::{Building, NetEndpoints};
use linor_agent::platform::Platform;
use linor_agent::run::Agent;
use linor_agent::soft::Times;
use linor_agent::state::{load, state_file};
use linor_core::applocker::{AppEvents, EventMarks};
use linor_core::consts::{
    AGENT_DB_FILE, ALPN_SESSION, BIN_DIR, MEMBERSHIP_FILE, ROOM_FILE, STATE_DIR, TEMPLATES_DIR,
    UPDATES_DIR,
};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::doc::{sign_doc, DocKind, PermitDoc, Role};
use linor_core::freeze::{UwfCmd, UwfStatus};
use linor_core::installs::FileInfo;
use linor_core::policy::base::{Launcher, LoginMode, PolicySettings};
use linor_core::proto::{HelloArgs, HelloData, PowerAction, UiMsg};
use linor_core::restrict::{ActiveUser, Wanted};
use linor_core::soft::{InstalledProgram, InstallerExt, InstallerKind, Removal, Removed};
use linor_core::time::now_ms;
use linor_core::updaters::{Change, Updaters};
use linor_net::endpoint::{bind_endpoint, lan_addr, EndpointError};
use linor_net::iroh::{Endpoint, EndpointAddr};
use linor_net::rpc::RpcClient;
use linor_store::Db;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

const LOOPBACK: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
pub const ALL: Targets = Targets::All(AllWord::All);

/// Signs the update packages of the tests.
pub fn release_key() -> KeyPair {
    KeyPair::from_seed(&[7; 32])
}

pub struct FakePlatform {
    pub power: Mutex<Vec<PowerAction>>,
    /// `None`: the state cannot be read.
    pub uwf: Mutex<Option<UwfStatus>>,
    /// Rows of the list of programs.
    pub installed: Mutex<Vec<InstalledProgram>>,
    /// What an installer adds; without it an installer fails with code 2.
    pub adds: Mutex<Option<InstalledProgram>>,
}

impl Default for FakePlatform {
    fn default() -> Self {
        Self {
            power: Mutex::default(),
            uwf: Mutex::new(Some(UwfStatus::off())),
            installed: Mutex::default(),
            adds: Mutex::default(),
        }
    }
}

impl Platform for FakePlatform {
    fn session_user(&self) -> anyhow::Result<Option<ActiveUser>> {
        Ok(None)
    }
    fn restrict(&self, _sid: Option<&str>, _wanted: &Wanted) -> anyhow::Result<bool> {
        Ok(false)
    }
    fn prepare_public_dir(&self, dir: &Path) -> anyhow::Result<()> {
        Ok(std::fs::create_dir_all(dir)?)
    }
    fn session_programs(&self) -> anyhow::Result<Vec<(u32, String)>> {
        Ok(Vec::new())
    }
    fn end_program(&self, _pid: u32, _name: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn free_space(&self, _dir: &Path) -> anyhow::Result<u64> {
        Ok(1 << 40)
    }
    fn uptime_ms(&self) -> i64 {
        1000
    }
    fn boot_id(&self) -> anyhow::Result<String> {
        Ok("boot".into())
    }
    fn memory(&self) -> anyhow::Result<u64> {
        Ok(8 << 30)
    }
    fn uwf_status(&self) -> anyhow::Result<UwfStatus> {
        let status = self.uwf.lock().unwrap().clone();
        status.ok_or_else(|| anyhow::anyhow!("test failure"))
    }
    fn uwf(&self, cmd: &UwfCmd) -> anyhow::Result<()> {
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
    fn restore_dns(&self, _data_dir: &Path) -> anyhow::Result<()> {
        Ok(())
    }
    fn prepare_shared_dir(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn prepare_freeze(&self, _folder_name: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn updaters(&self) -> anyhow::Result<Updaters> {
        Ok(Updaters::default())
    }
    fn change_updater(&self, _change: &Change) -> anyhow::Result<()> {
        Ok(())
    }
    fn update_defender(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn launcher_version(&self) -> String {
        "0.1.0".into()
    }
    fn active_user(&self) -> Option<String> {
        Some("Student".into())
    }
    fn power(&self, action: PowerAction, _: u32) -> anyhow::Result<()> {
        self.power.lock().unwrap().push(action);
        Ok(())
    }
    fn adapters(&self) -> anyhow::Result<Vec<linor_core::dnscfg::Adapter>> {
        Ok(Vec::new())
    }
    fn use_dns_proxy(&self, _index: u32) -> anyhow::Result<()> {
        Ok(())
    }
    fn free_port(&self, _port: u16) -> anyhow::Result<Vec<String>> {
        Ok(Vec::new())
    }
    fn flush_dns(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn set_applocker(&self, _: Option<&str>) -> anyhow::Result<()> {
        Ok(())
    }
    fn applocker_events(&self, _: Option<EventMarks>) -> anyhow::Result<AppEvents> {
        Ok(AppEvents::default())
    }
    fn installed_programs(&self) -> anyhow::Result<Vec<InstalledProgram>> {
        Ok(self.installed.lock().unwrap().clone())
    }
    fn describe_installer(&self, _: &Path, _: InstallerKind) -> anyhow::Result<FileInfo> {
        Ok(FileInfo::default())
    }
    fn install_program(
        &self,
        _file: &Path,
        _ext: InstallerExt,
        _args: &str,
        _log: &Path,
        _times: &Times,
    ) -> anyhow::Result<Option<i32>> {
        let Some(new) = self.adds.lock().unwrap().clone() else {
            return Ok(Some(2));
        };
        let mut list = self.installed.lock().unwrap();
        list.retain(|p| p.key != new.key);
        list.push(new);
        Ok(Some(0))
    }
    fn remove_program(
        &self,
        key: &str,
        _name: &str,
        _args: Option<&str>,
        _tmp: &Path,
        _times: &Times,
    ) -> anyhow::Result<Removed> {
        self.installed.lock().unwrap().retain(|p| p.key != key);
        Ok(Removed::Ended {
            removal: Removal::Nsis,
            exit: Some(0),
        })
    }
    fn set_focus_keys(&self, _: bool) -> anyhow::Result<()> {
        Ok(())
    }
}

/// Stands in for the relay: tells where the endpoint of every computer is.
static NET: Mutex<BTreeMap<Pk, SocketAddr>> = Mutex::new(BTreeMap::new());

pub struct LocalNet;

impl NetEndpoints for LocalNet {
    fn build<'a>(&'a self, seed: [u8; 32], _relay_url: &'a str) -> Building<'a> {
        Box::pin(async move {
            let endpoint = bind_endpoint(&seed, LOOPBACK).await?;
            let addr = endpoint.bound_sockets()[0];
            let pk = KeyPair::from_seed(&seed).public();
            NET.lock().unwrap().insert(pk, addr);
            Ok(endpoint)
        })
    }
}

impl Relays for LocalNet {
    fn build<'a>(&'a self, seed: [u8; 32], _relay_url: &'a str) -> internet::Building<'a> {
        Box::pin(async move { bind_endpoint(&seed, LOOPBACK).await })
    }

    fn addr(&self, pk: &Pk, _relay_url: &str) -> Result<EndpointAddr, EndpointError> {
        let known = NET.lock().unwrap().get(pk).copied();
        lan_addr(pk, known.ok_or(EndpointError::Key)?)
    }
}

/// One student computer; it can be stopped and started again.
pub struct Pc {
    pub dir: PathBuf,
    pub pk: Pk,
    pub app: Arc<AgentApp>,
    pub platform: Arc<FakePlatform>,
    pub addr: SocketAddr,
    task: tokio::task::JoinHandle<()>,
}

impl Pc {
    pub async fn start(dir: &Path) -> Self {
        Self::start_near(dir, LOOPBACK, &[]).await
    }

    /// `peers`: where the discovery of this computer finds the others.
    pub async fn start_near(dir: &Path, discovery: SocketAddrV4, peers: &[SocketAddr]) -> Self {
        let platform = Arc::new(FakePlatform::default());
        let cfg = Config {
            data_dir: dir.to_owned(),
            lan_addr: LOOPBACK,
            discovery_addr: discovery,
            dns_addrs: vec![LOOPBACK.into()],
            dns_retry: Duration::from_secs(10),
            lesson_ttl: Duration::from_secs(60),
            revoked_check: Duration::from_secs(60),
            release_pks: vec![release_key().public().to_string()],
            net: Arc::new(LocalNet),
            peers: peers.to_vec(),
            applocker: false,
            freeze: true,
            soft: Times {
                step: Duration::from_secs(5),
                remove_wait: Duration::from_secs(1),
                retry: Duration::from_millis(50),
            },
            installs: InstallTimes {
                request: Duration::from_secs(60),
                code: Duration::from_secs(60),
                pause: Duration::from_millis(500),
            },
        };
        let loaded = load(dir, now_ms()).unwrap();
        let db = Db::open(&dir.join(AGENT_DB_FILE)).unwrap();
        let app = AgentApp::new(cfg, loaded, db, platform.clone());
        let agent = Agent::start(app.clone()).await.unwrap();
        Self {
            dir: dir.to_owned(),
            pk: app.agent_pk(),
            addr: agent.lan_addr().unwrap(),
            task: tokio::spawn(async { agent.wait().await.unwrap() }),
            app,
            platform,
        }
    }

    pub async fn stop(self) -> PathBuf {
        self.app.shutdown.send_replace(true);
        self.task.await.unwrap();
        self.dir
    }
}

pub struct Room {
    pub dir: TempDir,
    pub app: Arc<App>,
    pub room_id: Uuid,
}

impl Room {
    pub async fn new() -> Self {
        let (dir, app) = Self::app();
        org::create(&app, "O", "Ustoz", "olma-anor-1").unwrap();
        let room_id = rooms::create(&app, "R").unwrap();
        Self::run(dir, app, room_id).await
    }

    /// The application of another teacher with a permit for this room.
    pub async fn other(&self, name: &str, admin: bool) -> Self {
        let (dir, app) = Self::app();
        enter(&self.app, &app, &dir, name, admin);
        Self::run(dir, app, self.room_id).await
    }

    fn app() -> (TempDir, App) {
        let dir = TempDir::new();
        let mut app = App::open(dir.path()).unwrap();
        app.engine.timing = Timing {
            status: Duration::from_millis(100),
            renew: Duration::from_millis(100),
            retry: Duration::from_millis(100),
            logs: Duration::from_millis(100),
            net_wait: Duration::from_millis(100),
            settle: Duration::from_millis(300),
        };
        app.internet.relays = Box::new(LocalNet);
        app.update.prove = Duration::from_millis(300);
        app.soft.retry = Duration::from_millis(200);
        app.freeze_ok = true;
        app.release_pks = vec![release_key().public().to_string()];
        (dir, app)
    }

    async fn run(dir: TempDir, app: App, room_id: Uuid) -> Self {
        let endpoint = bind_endpoint(&app.teacher.seed(), LOOPBACK).await.unwrap();
        app.engine.endpoint.set(endpoint).unwrap();
        link::select_room(&app, Some(room_id)).await.unwrap();
        let app = Arc::new(app);
        tokio::spawn(share::share_loop(app.clone()));
        let manager = app.clone();
        tokio::spawn(async move {
            loop {
                link::manage(&manager).unwrap();
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });
        Self { dir, app, room_id }
    }

    /// Starts a computer and approves it through the administration connection.
    pub async fn add(&self, name: &str) -> Pc {
        self.add_near(name, LOOPBACK, &[]).await
    }

    pub async fn add_near(&self, name: &str, discovery: SocketAddrV4, peers: &[SocketAddr]) -> Pc {
        let dir = self.dir.path().join(name);
        std::fs::create_dir_all(dir.join(STATE_DIR).join(TEMPLATES_DIR)).unwrap();
        for name in [BIN_DIR, UPDATES_DIR] {
            std::fs::create_dir(dir.join(name)).unwrap();
        }
        rooms::export(&self.app, self.room_id, &state_file(&dir, ROOM_FILE)).unwrap();
        let pc = Pc::start_near(&dir, discovery, peers).await;
        self.app
            .db
            .insert_agent(&pc.pk, self.room_id, "WIN", "pending")
            .unwrap();
        self.see(&pc);
        agents::approve(&self.app, &pc.pk, name, None)
            .await
            .unwrap();
        pc
    }

    /// Stands in for a discovery reply.
    pub fn see(&self, pc: &Pc) {
        let seen = Seen {
            addr: pc.addr,
            at: Instant::now(),
            lesson_of: None,
            asks_install: false,
        };
        self.app.engine.state().seen.insert(pc.pk.clone(), seen);
    }

    pub fn snapshot(&self) -> RoomSnapshot {
        snapshot(&self.app).unwrap().unwrap()
    }

    pub async fn wait(&self, what: &str, ok: impl Fn(&RoomSnapshot) -> bool) {
        for _ in 0..200 {
            if ok(&self.snapshot()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{what}: {:#?}", self.snapshot());
    }

    pub async fn wait_pcs(&self, what: &str, ok: impl Fn(&PcInfo) -> bool) {
        self.wait(what, |s| s.pcs.iter().all(&ok)).await;
    }

    /// Another teacher of the same organization.
    pub async fn colleague(&self, pc: &Pc) -> (Endpoint, RpcClient) {
        let key = KeyPair::generate().unwrap();
        let permit = PermitDoc {
            serial: Uuid::new_v4(),
            holder_pk: key.public(),
            holder_name: "Hamkasb".into(),
            roles: vec![Role::Teacher],
            admin_pk: None,
            rooms: vec!["*".into()],
            net: true,
            not_before_ms: 0,
            not_after_ms: now_ms() + 86_400_000,
        };
        let org = self.app.admin.key().unwrap();
        let endpoint = bind_endpoint(&key.seed(), LOOPBACK).await.unwrap();
        let addr = lan_addr(&pc.pk, pc.addr).unwrap();
        let rpc = RpcClient::connect(&endpoint, addr, ALPN_SESSION)
            .await
            .unwrap();
        let args = HelloArgs {
            permit: sign_doc(DocKind::Permit, &permit, &org, None).unwrap(),
            app_ver: String::new(),
            lang: String::new(),
        };
        rpc.call::<HelloData>("hello", &args).await.unwrap();
        (endpoint, rpc)
    }
}

async fn owner(pc: &Pc, room: &Room) -> Option<String> {
    let (_endpoint, rpc) = room.colleague(pc).await;
    let status: Value = rpc.call("status.get", &json!({})).await.unwrap();
    status["lesson"]["owner_name"].as_str().map(str::to_owned)
}

#[tokio::test(flavor = "multi_thread")]
async fn students_come_to_their_seats() {
    let room = Room::new().await;
    let app = &room.app;
    let ali = students::add(app, "Ali", "5-A").unwrap();
    let vali = students::add(app, "Vali", "5-A").unwrap();
    let pc1 = room.add("PC-01").await;
    let pc2 = room.add("PC-02").await;
    room.wait_pcs("connected", |p| p.connected).await;
    let places = BTreeMap::from([(pc1.pk.clone(), ali)]);
    let seats = BTreeMap::from([("5-A".to_owned(), places)]);
    seats::set(app, room.room_id, &seats).unwrap();
    let mut settings = PolicySettings::default();
    settings.login.mode = LoginMode::Seat;
    policy::set_draft(app, room.room_id, &settings).unwrap();
    policy::publish(app, room.room_id, true).await.unwrap();
    roster::publish(app).unwrap();
    roster::sync(app).await.unwrap();
    for pc in [&pc1, &pc2] {
        pc.app.session_changed(Some(1));
    }

    let class = Some("5-A".to_owned());
    lesson::start(app, room.room_id, class).await.unwrap();
    let mut ui = pc1.app.ui.attach();
    let asked = async {
        while !matches!(ui.recv().await, Some(UiMsg::LoginAssign { student_id, .. }) if student_id == ali)
        {
        }
    };
    let ready = async {
        // The question may have come before the student UI.
        loop {
            pc1.app.ui_ready(1);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::select! {
        () = asked => {}
        () = ready => {}
        () = tokio::time::sleep(Duration::from_secs(5)) => panic!("nobody was asked"),
    }
    pc1.app.login_confirm(true);
    let name = |s: &RoomSnapshot, i: usize| s.pcs[i].student.as_ref().map(|s| s.name.clone());
    room.wait("Ali", |s| name(s, 0).as_deref() == Some("Ali"))
        .await;
    assert_eq!(name(&room.snapshot(), 1), None);

    // By hand, on the computer without a seat.
    let done = lesson::student_assign(app, &pc2.pk, vali).await.unwrap();
    assert_eq!(done[0].error, None);
    pc2.app.login_confirm(true);
    room.wait("Vali", |s| name(s, 1).as_deref() == Some("Vali"))
        .await;
    let done = lesson::student_logout(app, &Targets::Some(vec![pc1.pk.clone()])).await;
    assert_eq!(done.unwrap()[0].error, None);
    // The seat was told once and does not bring the student back.
    room.wait("gone", |s| name(s, 0).is_none()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(name(&room.snapshot(), 0), None);

    let filter = LogFilter {
        room_id: room.room_id,
        agent_pk: Some(pc2.pk.clone()),
        student: None,
        from_ms: None,
        to_ms: None,
        group: None,
        host: String::new(),
        offset: 0,
        max_id: None,
    };
    let known = || {
        let rows = app.db.events(&filter, 100).unwrap();
        rows.iter()
            .any(|r| r.kind == "login" && r.student.as_deref() == Some("Vali"))
    };
    for _ in 0..100 {
        if known() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(known(), "the journal has no name");
    lesson::end(app).await.unwrap();
}

/// An ordinary teacher has no administration section: the policy and the students come from the
/// computers (H02-01).
#[tokio::test(flavor = "multi_thread")]
async fn an_ordinary_teacher_knows_the_room() {
    let room = Room::new().await;
    let ali = students::add(&room.app, "Ali", "5-A").unwrap();
    students::make_pins(&room.app, &[ali]).unwrap();
    let pc = room.add("PC-01").await;
    let places = BTreeMap::from([(pc.pk.clone(), ali)]);
    let seats = BTreeMap::from([("5-A".to_owned(), places)]);
    seats::set(&room.app, room.room_id, &seats).unwrap();
    let mut settings = PolicySettings::default();
    settings.login.mode = LoginMode::Seat;
    settings.apps.launchers.push(Launcher {
        id: Uuid::new_v4(),
        name: "Paint".into(),
        path: r"C:\Windows\System32\mspaint.exe".into(),
        args: String::new(),
    });
    policy::set_draft(&room.app, room.room_id, &settings).unwrap();
    policy::publish(&room.app, room.room_id, true)
        .await
        .unwrap();
    roster::publish(&room.app).unwrap();
    roster::sync(&room.app).await.unwrap();

    let vali = room.other("Vali", false).await;
    let app = &vali.app;
    vali.see(&pc);
    vali.wait("rights", |s| s.rights.is_some()).await;
    let seating = || seats::get(app, room.room_id).unwrap();
    for _ in 0..100 {
        if !seating().students.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(seating().students[0].name, "Ali");
    assert_eq!(seating().seats, seats);
    assert!(app.db.students().unwrap()[0].pin.is_none());
    let programs = lesson::launchers(app, room.room_id).unwrap();
    assert_eq!(programs[0].name, "Paint");
    // It is never taken for a policy of this application.
    assert_eq!(app.db.published_serial(room.room_id).unwrap(), 0);

    pc.app.session_changed(Some(1));
    let class = Some("5-A".to_owned());
    lesson::start(app, room.room_id, class).await.unwrap();
    for _ in 0..100 {
        pc.app.login_confirm(true);
        if vali.snapshot().pcs[0].student.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(vali.snapshot().pcs[0].student.as_ref().unwrap().name, "Ali");
    lesson::end(app).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn lesson_life() {
    let room = Room::new().await;
    let app = &room.app;
    let none = lesson::start(app, room.room_id, None).await.unwrap_err();
    assert_eq!(none.code, "no_agents");
    let pc1 = room.add("PC-01").await;
    let pc2 = room.add("PC-02").await;
    room.wait_pcs("connected", |p| {
        p.connected && p.user.as_deref() == Some("Student") && !p.clock_bad
    })
    .await;
    let early = lesson::lock_set(app, &ALL, true, String::new()).await;
    assert_eq!(early.unwrap_err().code, "no_lesson");

    let class = || Some("5-A".to_owned());
    let unknown = lesson::start(app, room.room_id, class()).await;
    assert_eq!(unknown.unwrap_err().code, "not_found");
    students::add(app, "Ali", "5-A").unwrap();
    lesson::start(app, room.room_id, class()).await.unwrap();
    let info = room.snapshot().lesson.unwrap();
    assert_eq!(info.class, class());
    let last = || seats::get(app, room.room_id).unwrap().last_class;
    assert_eq!(last(), class());
    assert!(info.mine && info.started_ms.is_some());
    assert_eq!(owner(&pc1, &room).await.as_deref(), Some("Ustoz"));
    let other = link::select_room(app, None).await.unwrap_err();
    assert_eq!(other.code, "lesson_active");

    let done = lesson::lock_set(app, &ALL, true, "Diqqat".into())
        .await
        .unwrap();
    assert!(done.len() == 2 && done.iter().all(|r| r.error.is_none()));
    room.wait_pcs("locked", |p| p.locked).await;
    // One computer only: the desired state of the room stays.
    lesson::sound_mute(app, &Targets::Some(vec![pc2.pk.clone()]), true)
        .await
        .unwrap();
    let one = Targets::Some(vec![pc1.pk.clone()]);
    lesson::lock_set(app, &one, false, String::new())
        .await
        .unwrap();
    room.wait("one is open", |s| !s.pcs[0].locked && s.pcs[1].locked)
        .await;
    lesson::power_send(app, &one, PowerAction::Restart, 0)
        .await
        .unwrap();
    assert_eq!(*pc1.platform.power.lock().unwrap(), [PowerAction::Restart]);
    let long = lesson::msg_send(app, &ALL, "x".repeat(501), 0).await;
    assert_eq!(long.unwrap_err().code, "bad_request");

    // Both keep their own state after the network was away (V05C-02).
    let dir = [pc1.stop().await, pc2.stop().await];
    room.wait("gone", |s| s.pcs.iter().all(|p| !p.connected))
        .await;
    let pc1 = Pc::start(&dir[0]).await;
    let pc2 = Pc::start(&dir[1]).await;
    room.see(&pc1);
    room.see(&pc2);
    room.wait("again", |s| {
        s.pcs.iter().all(|p| p.connected) && s.pcs[1].locked
    })
    .await;
    wait_pc(&pc2, "silent", |a| a.inner().muted).await;
    assert!(!pc1.app.inner().locked && !pc1.app.inner().muted);

    // A computer that comes late joins the lesson and is locked.
    let pc3 = room.add("PC-03").await;
    room.wait("late computer", |s| s.pcs.len() == 3 && s.pcs[2].locked)
        .await;
    assert_eq!(owner(&pc3, &room).await.as_deref(), Some("Ustoz"));

    lesson::end(app).await.unwrap();
    assert_eq!(lesson::end(app).await.unwrap_err().code, "no_lesson");
    room.wait_pcs("open again", |p| !p.locked).await;
    assert_eq!(owner(&pc2, &room).await, None);
    assert!(room.snapshot().lesson.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn busy_room_is_left_alone() {
    let room = Room::new().await;
    let pc1 = room.add("PC-01").await;
    let pc2 = room.add("PC-02").await;
    room.wait_pcs("connected", |p| p.connected).await;
    let (_endpoint, rpc) = room.colleague(&pc2).await;
    let claim = |id: Uuid| json!({"lesson_id": id, "owner_name": "", "force": false});
    let id = Uuid::new_v4();
    let _: Value = rpc.call("lesson.claim", &claim(id)).await.unwrap();

    let error = lesson::start(&room.app, room.room_id, None)
        .await
        .unwrap_err();
    assert_eq!(error.code, "busy");
    assert_eq!(error.params["owner_name"], "Hamkasb");
    // The computer taken first was given back.
    assert_eq!(owner(&pc1, &room).await, None);
    room.wait("busy is shown", |s| {
        let lesson = s.lesson.as_ref();
        lesson.is_some_and(|l| !l.mine && l.owner_name.as_deref() == Some("Hamkasb"))
            && s.pcs[1].busy_owner.as_deref() == Some("Hamkasb")
    })
    .await;

    // The others can begin without it.
    let skip = lesson::begin(&room.app, room.room_id, None, lesson::Busy::Skip);
    skip.await.unwrap();
    assert!(owner(&pc1, &room).await.is_some());
    assert_eq!(owner(&pc2, &room).await.as_deref(), Some("Hamkasb"));
    lesson::end(&room.app).await.unwrap();

    // During a lesson a busy computer is skipped, and joins when it is free.
    let _: Value = rpc
        .call("lesson.release", &json!({"lesson_id": id}))
        .await
        .unwrap();
    room.wait("free", |s| s.lesson.is_none()).await;
    let taken = pc2.stop().await;
    room.wait("gone", |s| !s.pcs[1].connected).await;
    room.app.engine.state().seen.clear();
    room.see(&pc1);
    lesson::start(&room.app, room.room_id, None).await.unwrap();
    let pc2 = Pc::start(&taken).await;
    let (_endpoint, rpc) = room.colleague(&pc2).await;
    let _: Value = rpc.call("lesson.claim", &claim(id)).await.unwrap();
    room.see(&pc2);
    room.wait("skipped", |s| s.pcs[1].busy_owner.is_some())
        .await;
    let results = lesson::lock_set(&room.app, &ALL, true, String::new())
        .await
        .unwrap();
    assert_eq!(results.len(), 1);
    let _: Value = rpc
        .call("lesson.release", &json!({"lesson_id": id}))
        .await
        .unwrap();
    room.wait("joined", |s| {
        s.pcs[1].locked && s.pcs[1].busy_owner.is_none()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn lost_lesson_is_claimed_again() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(&room.app, room.room_id, None).await.unwrap();
    lesson::lock_set(&room.app, &ALL, true, String::new())
        .await
        .unwrap();
    // The agent forgets the lesson while the connection stays: `renew` gives not_found.
    let id = room.snapshot().lesson.unwrap().lesson_id;
    let rpc = {
        let state = room.app.engine.state();
        state.links[&pc.pk].rpc.clone().unwrap()
    };
    let _: Value = rpc
        .call("lesson.release", &json!({"lesson_id": id}))
        .await
        .unwrap();
    for _ in 0..100 {
        if pc.app.inner().locked {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(pc.app.inner().locked);

    // A restarted computer is locked again.
    let dir = pc.stop().await;
    room.wait("gone", |s| !s.pcs[0].connected).await;
    let pc = Pc::start(&dir).await;
    room.see(&pc);
    room.wait("locked again", |s| s.pcs[0].locked).await;
    assert!(pc.app.inner().locked);
    assert_eq!(owner(&pc, &room).await.as_deref(), Some("Ustoz"));
}

/// Waits for a state inside a student computer.
pub async fn wait_pc(pc: &Pc, what: &str, ok: impl Fn(&AgentApp) -> bool) {
    for _ in 0..200 {
        if ok(&pc.app) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}");
}

fn lock_now(room: &Room, pc: &Pc) -> bool {
    room.app.engine.state().links[&pc.pk].claimed.is_some() && pc.app.inner().locked
}

#[tokio::test(flavor = "multi_thread")]
async fn unlock_reaches_a_computer_that_was_away() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    let lock = |on| lesson::lock_set(app, &ALL, on, String::new());
    lock(true).await.unwrap();
    assert!(lock_now(&room, &pc));

    // The connection breaks and the agent keeps the lesson and the lock.
    app.engine.state().seen.clear();
    let rpc = app.engine.state().links[&pc.pk].rpc.clone().unwrap();
    rpc.close();
    room.wait_pcs("away", |p| !p.connected).await;
    assert!(lock(false).await.unwrap().is_empty());
    assert!(pc.app.inner().locked);
    room.see(&pc);
    wait_pc(&pc, "unlocked", |a| !a.inner().locked).await;

    // The same after an application that died: its lesson is replaced by a new one.
    lock(true).await.unwrap();
    app.engine.state().lesson = None;
    lesson::start(app, room.room_id, None).await.unwrap();
    assert!(!pc.app.inner().locked);
}

/// Everything that a teacher sees of the computer that is or is not in the lesson.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_lesson_asks() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    lesson::lock_set(app, &ALL, true, "Jim".into())
        .await
        .unwrap();
    lesson::sound_mute(app, &ALL, true).await.unwrap();
    room.wait_pcs("silent", |p| p.muted && p.in_lesson).await;
    let id = app.engine.state().lesson.as_ref().unwrap().lesson_id;
    let asks = |s: &RoomSnapshot| s.lesson.as_ref().is_some_and(|l| l.asks.is_some());
    let away = || {
        app.engine.state().seen.clear();
        let rpc = app.engine.state().links[&pc.pk].rpc.clone().unwrap();
        rpc.close();
    };

    // The notebook slept for hours: the agent has ended the lesson by itself.
    away();
    room.wait_pcs("away", |p| !p.connected).await;
    {
        let mut inner = pc.app.inner();
        pc.app
            .end_lesson(&mut inner, linor_agent::lesson::EndReason::Expired);
    }
    app.engine.state().lesson.as_mut().unwrap().alive_ms -= 13 * 60_000;
    room.see(&pc);
    room.wait("the question", asks).await;
    room.wait_pcs("connected", |p| p.connected).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!pc.app.inner().locked && pc.app.inner().lesson.is_none());
    assert_eq!(
        lesson::lock_set(app, &ALL, true, "Jim".into()).await,
        Ok(vec![])
    );
    lesson::go_on(app).unwrap();
    wait_pc(&pc, "locked again", |a| a.inner().locked && a.inner().muted).await;
    assert_eq!(lesson::go_on(app).unwrap_err().code, "no_lesson");

    // The application ends without a word and starts again.
    saved::save(app).unwrap();
    away();
    room.wait_pcs("away", |p| !p.connected).await;
    app.engine.state().lesson = None;
    app.engine.state().selected = None;
    saved::restore(app).unwrap();
    let interrupted = room.snapshot().lesson.unwrap().asks.unwrap();
    assert_eq!(interrupted.locked, 1);
    assert!(now_ms() - interrupted.at_ms < 60_000);
    lesson::go_on(app).unwrap();
    room.see(&pc);
    room.wait_pcs("in the lesson", |p| p.in_lesson && p.locked)
        .await;
    assert_eq!(app.engine.state().lesson.as_ref().unwrap().lesson_id, id);
    let text = pc.app.inner().lock_text.clone();
    assert_eq!(text, "Jim");

    // An ended lesson is forgotten, and a computer that was away hears about the end.
    away();
    room.wait_pcs("away", |p| !p.connected).await;
    assert!(lesson::end(app).await.unwrap().is_empty());
    assert!(pc.app.inner().locked);
    room.see(&pc);
    wait_pc(&pc, "opened", |a| {
        !a.inner().locked && a.inner().lesson.is_none()
    })
    .await;
    saved::restore(app).unwrap();
    assert!(app.engine.state().lesson.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn lock_state_is_never_reversed() {
    let room = Room::new().await;
    let app = &room.app;
    let pc1 = room.add("PC-01").await;
    let pc2 = room.add("PC-02").await;
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    let lock = |on| lesson::lock_set(app, &ALL, on, String::new());
    for round in 0..20u64 {
        let last = round % 2 == 0;
        // One computer joins again while the teacher changes the state.
        let rpc = app.engine.state().links[&pc2.pk].rpc.clone();
        if let Some(rpc) = rpc {
            rpc.close();
        }
        tokio::time::sleep(Duration::from_millis(round * 11)).await;
        room.see(&pc1);
        room.see(&pc2);
        let (a, b, c) = tokio::join!(lock(last), lock(!last), lock(last));
        for result in [a, b, c] {
            result.unwrap();
        }
        for pc in [&pc1, &pc2] {
            wait_pc(pc, "joined", |_| {
                app.engine.state().links[&pc.pk].claimed.is_some()
            })
            .await;
            wait_pc(pc, "last state", |a| a.inner().locked == last).await;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(
            (pc1.app.inner().locked, pc2.app.inner().locked),
            (last, last)
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn removed_computer_is_released() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    lesson::lock_set(app, &ALL, true, String::new())
        .await
        .unwrap();
    assert!(lock_now(&room, &pc));
    assert!(agents::remove(app, &pc.pk).await.unwrap());
    let state = pc.app.cfg.data_dir.join(STATE_DIR);
    assert!(!state.join(ROOM_FILE).exists() && !state.join(MEMBERSHIP_FILE).exists());
    wait_pc(&pc, "released", |a| {
        let inner = a.inner();
        inner.lesson.is_none() && !inner.locked
    })
    .await;
    assert!(room.snapshot().pcs.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn new_name_is_used_by_the_next_lesson() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    let twin = room.add("PC-02").await;
    let same = agents::rename(app, &twin.pk, "pc-01").await;
    assert_eq!(same.unwrap_err().code, "pc_name_used");
    agents::rename(app, &twin.pk, "pc-02").await.unwrap();
    assert!(agents::remove(app, &twin.pk).await.unwrap());
    room.wait_pcs("connected", |p| p.connected).await;
    let rename = |name: &'static str| async move {
        org::rename_me(app, name).unwrap();
        link::reopen(app).await;
    };
    rename("Birinchi").await;
    room.wait_pcs("connected again", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    assert_eq!(owner(&pc, &room).await.as_deref(), Some("Birinchi"));

    // A running lesson is not disturbed.
    rename("Ikkinchi").await;
    assert!(room.snapshot().pcs[0].connected);
    lesson::end(app).await.unwrap();
    room.see(&pc);
    room.wait_pcs("connected again", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    assert_eq!(owner(&pc, &room).await.as_deref(), Some("Ikkinchi"));
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_connection_is_shown() {
    let room = Room::new().await;
    let app = &room.app;
    let good = room.add("PC-01").await;
    let error = |s: &RoomSnapshot, i: usize| s.pcs[i].error.clone();
    room.wait("connected without an error", |s| {
        assert_eq!(error(s, 0), None);
        s.pcs[0].connected
    })
    .await;

    // Somebody else answers at this address, so the connection fails.
    let ghost = KeyPair::generate().unwrap().public();
    let add = |pk: &Pk, name| {
        app.db
            .insert_agent(pk, room.room_id, name, "active")
            .unwrap();
    };
    let see = |pk: &Pk, addr| {
        let at = Instant::now();
        let seen = Seen {
            addr,
            at,
            lesson_of: None,
            asks_install: false,
        };
        app.engine.state().seen.insert(pk.clone(), seen);
    };
    add(&ghost, "PC-02");
    see(&ghost, good.addr);
    for _ in 0..200 {
        // It may have been switched off after its last reply.
        assert_eq!(error(&room.snapshot(), 1), None);
        let failed = {
            let state = app.engine.state();
            let link = state.links.get(&ghost);
            link.is_some_and(|l| l.unreachable.is_some())
        };
        if failed {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    see(&ghost, good.addr);
    assert_eq!(error(&room.snapshot(), 1).as_deref(), Some("offline"));
    app.engine.state().seen.remove(&ghost);
    room.wait("off", |s| !s.pcs[1].online && s.pcs[1].error.is_none())
        .await;

    // A computer of another organization refuses, later for a while without looking (D.6).
    let foreign = Room::new().await;
    let other = foreign.add("PC-03").await;
    add(&other.pk, "PC-03");
    see(&other.pk, other.addr);
    room.wait("refused", |s| s.pcs[2].error.is_some()).await;
    for _ in 0..30 {
        let code = error(&room.snapshot(), 2).unwrap();
        assert!(["unauthorized", "permit_blocked"].contains(&code.as_str()));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn only_a_deleted_room_is_deselected() {
    let room = Room::new().await;
    let app = &room.app;
    let selected = || app.engine.state().selected;
    let delete = || link::delete_room(app, room.room_id);
    app.admin.lock();
    assert_eq!(delete().await.unwrap_err().code, "admin_locked");
    assert_eq!(selected(), Some(room.room_id));
    org::unlock(app, "olma-anor-1").unwrap();
    let pk = KeyPair::generate().unwrap().public();
    app.db
        .insert_agent(&pk, room.room_id, "PC", "active")
        .unwrap();
    assert_eq!(delete().await.unwrap_err().code, "room_in_use");
    assert_eq!(selected(), Some(room.room_id));
    app.db.set_agent_state(&pk, "removed").unwrap();
    delete().await.unwrap();
    assert_eq!(selected(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_late_computer_is_silent_too() {
    let room = Room::new().await;
    let app = &room.app;
    let pc1 = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    let silent = async |pc: &Pc, on: bool| {
        for _ in 0..200 {
            if pc.app.inner().muted == on {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("muted is not {on}");
    };
    let done = lesson::sound_mute(app, &ALL, true).await.unwrap();
    assert_eq!(done[0].error, None);
    silent(&pc1, true).await;
    let pc2 = room.add("PC-02").await;
    silent(&pc2, true).await;
    lesson::end(app).await.unwrap();
    silent(&pc1, false).await;
    silent(&pc2, false).await;
}

/// Waits until the application was told who took its room.
async fn taken_by(room: &Room) -> String {
    for _ in 0..200 {
        let taken = room.app.engine.taken_over.lock().unwrap().take();
        if let Some(owner) = taken {
            return owner;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("nobody took the room: {:#?}", room.snapshot());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_takes_the_room() {
    let room = Room::new().await;
    let (pc1, pc2) = (room.add("PC-01").await, room.add("PC-02").await);
    let karim = room.other("Karim", false).await;
    let vali = room.other("Vali", false).await;
    let boss = room.other("Boss", true).await;
    for teacher in [&karim, &vali, &boss] {
        teacher.see(&pc1);
        teacher.see(&pc2);
        teacher.wait_pcs("connected", |p| p.connected).await;
    }
    let id = room.room_id;
    lesson::start(&karim.app, id, None).await.unwrap();
    lesson::lock_set(&karim.app, &ALL, true, String::new())
        .await
        .unwrap();
    let busy = |s: &RoomSnapshot| {
        let lesson = s.lesson.as_ref();
        lesson.is_some_and(|l| l.owner_name.as_deref() == Some("Karim"))
    };
    boss.wait("busy", busy).await;
    let refused = lesson::start(&boss.app, id, None).await.unwrap_err();
    assert_eq!(refused.code, "busy");
    let refused = lesson::force(&vali.app, id, None).await.unwrap_err();
    assert_eq!(refused.code, "admin_locked");
    // The computers look at the permit, not only at the wish.
    let mine = vali.app.db.my_permit().unwrap().unwrap();
    let pass = Pass::new(vali.app.teacher.clone(), mine);
    vali.app.admin.unlock(None, pass);
    let refused = lesson::force(&vali.app, id, None).await.unwrap_err();
    assert_eq!(
        (refused.code.as_str(), pc1.app.inner().locked),
        ("busy", true)
    );

    let refused = lesson::force(&boss.app, id, None).await.unwrap_err();
    assert_eq!(refused.code, "admin_locked");
    org::set_password(&boss.app, "olma-anor-2").unwrap();
    lesson::force(&boss.app, id, None).await.unwrap();
    assert_eq!(
        boss.app.db.audit_actions(),
        ["admin_unlock", "lesson_force"]
    );
    assert_eq!(taken_by(&karim).await, "Boss");
    assert!(!karim.app.engine.lesson_active());
    for pc in [&pc1, &pc2] {
        assert!(!pc.app.inner().locked);
        assert_eq!(owner(pc, &room).await.as_deref(), Some("Boss"));
    }
    karim
        .wait("busy", |s| s.lesson.as_ref().is_some_and(|l| !l.mine))
        .await;
    // Told once.
    assert_eq!(*karim.app.engine.taken_over.lock().unwrap(), None);
    lesson::end(&boss.app).await.unwrap();
    assert_eq!(*boss.app.engine.taken_over.lock().unwrap(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_room_is_taken_while_the_teacher_is_away() {
    let room = Room::new().await;
    let pc = room.add("PC-01").await;
    let karim = room.other("Karim", false).await;
    let boss = room.other("Boss", true).await;
    for teacher in [&karim, &boss] {
        teacher.see(&pc);
        teacher.wait_pcs("connected", |p| p.connected).await;
    }
    lesson::start(&karim.app, room.room_id, None).await.unwrap();
    {
        let mut state = karim.app.engine.state();
        state.seen.clear();
        let rpc = state.links[&pc.pk].rpc.clone().unwrap();
        rpc.close();
    }
    karim.wait_pcs("away", |p| !p.connected).await;
    org::set_password(&boss.app, "olma-anor-2").unwrap();
    lesson::force(&boss.app, room.room_id, None).await.unwrap();
    karim.see(&pc);
    assert_eq!(taken_by(&karim).await, "Boss");
}
