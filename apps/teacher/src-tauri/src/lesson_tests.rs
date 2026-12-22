//! The lesson manager against real agent cores on loopback (1.9.18).

use crate::app::App;
use crate::engine::{snapshot, PcInfo, RoomSnapshot, Seen, Timing};
use crate::lesson::{AllWord, Targets};
use crate::testing::TempDir;
use crate::{agents, lesson, link, org, rooms};
use linor_agent::app::{App as AgentApp, Config};
use linor_agent::platform::Platform;
use linor_agent::run::Agent;
use linor_agent::state::{load, state_file};
use linor_core::consts::{AGENT_DB_FILE, ALPN_SESSION, ROOM_FILE, STATE_DIR};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::doc::{sign_doc, DocKind, PermitDoc, Role};
use linor_core::proto::{HelloArgs, HelloData, PowerAction};
use linor_core::time::now_ms;
use linor_net::endpoint::{bind_endpoint, lan_addr};
use linor_net::iroh::Endpoint;
use linor_net::rpc::RpcClient;
use linor_store::Db;
use serde_json::{json, Value};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

const LOOPBACK: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
const ALL: Targets = Targets::All(AllWord::All);

#[derive(Default)]
struct FakePlatform(Mutex<Vec<PowerAction>>);

impl Platform for FakePlatform {
    fn active_user(&self) -> Option<String> {
        Some("Student".into())
    }
    fn power(&self, action: PowerAction, _: u32) -> anyhow::Result<()> {
        self.0.lock().unwrap().push(action);
        Ok(())
    }
    fn set_focus_keys(&self, _: bool) -> anyhow::Result<()> {
        Ok(())
    }
}

/// One student computer; it can be stopped and started again.
struct Pc {
    dir: PathBuf,
    pk: Pk,
    app: Arc<AgentApp>,
    platform: Arc<FakePlatform>,
    addr: SocketAddr,
    task: tokio::task::JoinHandle<()>,
}

impl Pc {
    async fn start(dir: &Path) -> Self {
        let platform = Arc::new(FakePlatform::default());
        let cfg = Config {
            data_dir: dir.to_owned(),
            lan_addr: LOOPBACK,
            discovery_addr: LOOPBACK,
            lesson_ttl: Duration::from_secs(60),
        };
        let loaded = load(dir, now_ms()).unwrap();
        let db = Db::open(&dir.join(AGENT_DB_FILE)).unwrap();
        let app = AgentApp::new(cfg, loaded, db, platform.clone());
        let agent = Agent::start(app.clone()).await.unwrap();
        Self {
            dir: dir.to_owned(),
            pk: app.agent_pk(),
            addr: agent.lan_addr().unwrap(),
            task: tokio::spawn(agent.wait()),
            app,
            platform,
        }
    }

    async fn stop(self) -> PathBuf {
        self.app.shutdown.send_replace(true);
        self.task.await.unwrap();
        self.dir
    }
}

struct Room {
    dir: TempDir,
    app: Arc<App>,
    room_id: Uuid,
}

impl Room {
    async fn new() -> Self {
        let dir = TempDir::new();
        let mut app = App::open(dir.path()).unwrap();
        app.engine.timing = Timing {
            status: Duration::from_millis(100),
            renew: Duration::from_millis(100),
            retry: Duration::from_millis(100),
        };
        org::create(&app, "O", "Ustoz", "password1").unwrap();
        let room_id = rooms::create(&app, "R").unwrap();
        let endpoint = bind_endpoint(&app.teacher.seed(), LOOPBACK).await.unwrap();
        app.engine.endpoint.set(endpoint).unwrap();
        link::select_room(&app, Some(room_id)).await.unwrap();
        let app = Arc::new(app);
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
    async fn add(&self, name: &str) -> Pc {
        let dir = self.dir.path().join(name);
        std::fs::create_dir_all(dir.join(STATE_DIR)).unwrap();
        rooms::export(&self.app, self.room_id, &state_file(&dir, ROOM_FILE)).unwrap();
        let pc = Pc::start(&dir).await;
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
    fn see(&self, pc: &Pc) {
        let seen = Seen {
            addr: pc.addr,
            at: Instant::now(),
        };
        self.app.engine.state().seen.insert(pc.pk.clone(), seen);
    }

    fn snapshot(&self) -> RoomSnapshot {
        snapshot(&self.app).unwrap().unwrap()
    }

    async fn wait(&self, what: &str, ok: impl Fn(&RoomSnapshot) -> bool) {
        for _ in 0..200 {
            if ok(&self.snapshot()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{what}: {:#?}", self.snapshot());
    }

    async fn wait_pcs(&self, what: &str, ok: impl Fn(&PcInfo) -> bool) {
        self.wait(what, |s| s.pcs.iter().all(&ok)).await;
    }

    /// Another teacher of the same organization.
    async fn colleague(&self, pc: &Pc) -> (Endpoint, RpcClient) {
        let key = KeyPair::generate().unwrap();
        let permit = PermitDoc {
            serial: Uuid::new_v4(),
            holder_pk: key.public(),
            holder_name: "Hamkasb".into(),
            roles: vec![Role::Teacher],
            rooms: vec!["*".into()],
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
async fn lesson_life() {
    let room = Room::new().await;
    let app = &room.app;
    let none = lesson::start(app, room.room_id).await.unwrap_err();
    assert_eq!(none.code, "no_agents");
    let pc1 = room.add("PC-01").await;
    let pc2 = room.add("PC-02").await;
    room.wait_pcs("connected", |p| {
        p.connected && p.user.as_deref() == Some("Student") && !p.clock_bad
    })
    .await;
    let early = lesson::lock_set(app, &ALL, true, String::new()).await;
    assert_eq!(early.unwrap_err().code, "no_lesson");

    lesson::start(app, room.room_id).await.unwrap();
    let info = room.snapshot().lesson.unwrap();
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
    let one = Targets::Some(vec![pc1.pk.clone()]);
    lesson::lock_set(app, &one, false, String::new())
        .await
        .unwrap();
    room.wait("one is open", |s| !s.pcs[0].locked && s.pcs[1].locked)
        .await;
    lesson::power_send(app, &one, PowerAction::Restart, 0)
        .await
        .unwrap();
    assert_eq!(*pc1.platform.0.lock().unwrap(), [PowerAction::Restart]);
    let long = lesson::msg_send(app, &ALL, "x".repeat(501), 0).await;
    assert_eq!(long.unwrap_err().code, "bad_request");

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

    let error = lesson::start(&room.app, room.room_id).await.unwrap_err();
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
    lesson::start(&room.app, room.room_id).await.unwrap();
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
    lesson::start(&room.app, room.room_id).await.unwrap();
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
