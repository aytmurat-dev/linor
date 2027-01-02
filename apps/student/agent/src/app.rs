//! Shared state of the agent.

use crate::activity::Activity;
use crate::audio::Audio;
use crate::conn::ConnCtx;
use crate::demo::Demo;
use crate::desktop::Desktop;
use crate::dns::Dns;
use crate::events::Event;
use crate::files::Files;
use crate::freeze::Freeze;
use crate::input::Control;
use crate::installs::{self, InstallTimes, Installs};
use crate::lesson::{deadline, EndReason, Lesson};
use crate::login::Login;
use crate::net::{NetEndpoints, RelayEndpoints};
use crate::nmh::{Browser, Seen};
use crate::platform::Platform;
use crate::policy::{Guard, Revocations};
use crate::poll::Poll;
use crate::problems::{HelperState, Problems};
use crate::relay::Relay;
use crate::roster::Roster;
use crate::screen::Screen;
use crate::soft::{Soft, Times};
use crate::state::{agent_state, state_file, Loaded};
use crate::update::Update;
use linor_core::consts::{
    ACCESS_REQUEST_MAX, ACCESS_REQUEST_MS, APPLOCKER_OK, DEFAULT_LANG, DNS_PROXY_V4, DNS_PROXY_V6,
    INSTALL_CODE_MS, INSTALL_PAUSE_MS, INSTALL_REQUEST_MS, LANGS, LESSON_TTL_MS, LISTS_DIR,
    MAX_EVENT_STREAMS, MUTED_FILE, PAGE_LOG_MAX, PAGE_LOG_MS, PORT_DISCOVERY, PORT_LAN,
    RELEASE_PKS, REVOKED_CHECK_MS, SOFT_REMOVE_WAIT_MS, SOFT_RETRY_MS, SOFT_STEP_MS, STATE_DIR,
    UWF_OK,
};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::doc::{MembershipDoc, RoomDoc, SignedDoc};
use linor_core::net::url_host;
use linor_core::policy::base::LockPolicy;
use linor_core::proto::{
    AgentState, HelperMsg, Kept, LessonClaimArgs, LessonState, TrayState, UiConfig, UiMsg,
};
use linor_core::state::atomic_write;
use linor_core::time::{Clock, SystemClock};
use linor_net::discovery::HereInfo;
use linor_store::Db;
use serde_json::json;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, watch, Notify, Semaphore};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Events a slow reader may be behind before it loses some.
const EVENT_QUEUE: usize = 256;
const META_PC_NAME: &str = "pc_name";

/// Addresses and times that tests change.
#[derive(Clone)]
pub struct Config {
    pub data_dir: PathBuf,
    pub lan_addr: SocketAddrV4,
    pub discovery_addr: SocketAddrV4,
    pub dns_addrs: Vec<SocketAddr>,
    /// Between two attempts to open the DNS server.
    pub dns_retry: Duration,
    pub lesson_ttl: Duration,
    /// How often open connections are compared with the revoked permits (D.6).
    pub revoked_check: Duration,
    /// Key that signs the update packages.
    pub release_pks: Vec<String>,
    /// Makes the endpoint for the internet.
    pub net: Arc<dyn NetEndpoints>,
    /// More addresses where a distributor looks for computers (tests).
    pub peers: Vec<SocketAddr>,
    /// The agent manages the AppLocker policy of the computer.
    pub applocker: bool,
    /// The computer may be frozen.
    pub freeze: bool,
    pub soft: Times,
    pub installs: InstallTimes,
}

impl Config {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            lan_addr: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, PORT_LAN),
            discovery_addr: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, PORT_DISCOVERY),
            dns_addrs: [DNS_PROXY_V4, DNS_PROXY_V6]
                .iter()
                .filter_map(|addr| addr.parse().ok())
                .collect(),
            dns_retry: Duration::from_secs(10),
            lesson_ttl: Duration::from_millis(LESSON_TTL_MS),
            revoked_check: Duration::from_millis(REVOKED_CHECK_MS),
            release_pks: RELEASE_PKS.iter().map(ToString::to_string).collect(),
            net: Arc::new(RelayEndpoints),
            peers: Vec::new(),
            applocker: APPLOCKER_OK,
            freeze: UWF_OK,
            soft: Times {
                step: Duration::from_millis(SOFT_STEP_MS),
                remove_wait: Duration::from_millis(SOFT_REMOVE_WAIT_MS),
                retry: Duration::from_millis(SOFT_RETRY_MS),
            },
            installs: InstallTimes {
                request: Duration::from_millis(INSTALL_REQUEST_MS),
                code: Duration::from_millis(INSTALL_CODE_MS),
                pause: Duration::from_millis(INSTALL_PAUSE_MS),
            },
        }
    }
}

/// Values changed by commands. Every change happens under one lock, so a lesson can never
/// end between the ownership check and the action.
#[derive(Default)]
pub struct Inner {
    /// Checked when it was read or accepted.
    pub membership: Option<SignedDoc>,
    pub pc_name: String,
    pub lesson: Option<Lesson>,
    pub locked: bool,
    /// A message of the teacher that came during the lock.
    pub(crate) late_msg: Option<UiMsg>,
    pub muted: bool,
    /// End of the lesson layer by a clock that nobody sets.
    pub(crate) layer_until: Option<Instant>,
    pub hand: bool,
    /// Last change of `hand` by the student.
    pub(crate) hand_ms: i64,
    /// The teacher uses the mouse and the keyboard.
    pub control: Option<Control>,
    /// The last question of the teacher.
    pub poll: Option<Poll>,
    /// Open streams that show the screen to the teacher.
    pub watchers: u32,
    pub login: Login,
    pub helper: HelperState,
    /// The Windows account of the present session has the rights of an administrator.
    pub user_admin: bool,
}

/// Connection to a local process: the newest accepted client wins.
pub struct Link<T>(Mutex<Option<mpsc::Sender<T>>>);

/// Messages that wait for a local program.
const LINK_QUEUE: usize = 256;

impl<T> Default for Link<T> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<T> Link<T> {
    pub fn attach(&self) -> mpsc::Receiver<T> {
        let (tx, rx) = mpsc::channel(LINK_QUEUE);
        *lock(&self.0) = Some(tx);
        rx
    }

    /// Returns false when no client is connected. A client that does not read is given up:
    /// its messages must not fill the memory.
    pub fn send(&self, msg: T) -> bool {
        let mut link = lock(&self.0);
        let sent = link.as_ref().is_some_and(|tx| tx.try_send(msg).is_ok());
        if !sent {
            *link = None;
        }
        sent
    }

    pub fn is_connected(&self) -> bool {
        lock(&self.0).as_ref().is_some_and(|tx| !tx.is_closed())
    }
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn relay_host(room: &RoomDoc) -> Option<String> {
    url_host(room.relay_url.as_deref()?)
}

pub struct App {
    pub cfg: Config,
    pub identity: KeyPair,
    room: watch::Sender<Option<Arc<RoomDoc>>>,
    /// Held while the room file changes.
    pub(crate) room_file: Mutex<()>,
    pub db: Db,
    pub platform: Arc<dyn Platform>,
    pub helper: Link<HelperMsg>,
    pub ui: Link<UiMsg>,
    pub files: Files,
    /// The internet endpoint is running (6.2.2).
    pub net_up: AtomicBool,
    /// Wanted state of the lock-time keyboard filter keys.
    pub focus_keys: watch::Sender<bool>,
    pub shutdown: watch::Sender<bool>,
    pub started: Instant,
    pub clock: Arc<dyn Clock>,
    /// Revoked permits (D.8). A change wakes the check of the open connections.
    pub revocations: watch::Sender<Arc<Revocations>>,
    /// Base policy and the rules built from it.
    pub guard: Guard,
    pub roster: Roster,
    pub dns: Dns,
    /// Held while a list is received.
    pub(crate) lists: tokio::sync::Mutex<()>,
    /// Asks for an early `ensure_state`.
    pub ensure: Notify,
    /// Asks for an empty DNS cache of Windows.
    pub flush: Notify,
    /// Starts of the student UI in a row that AppLocker has stopped.
    pub ui_blocked: AtomicU32,
    pub activity: Activity,
    pub events: broadcast::Sender<Event>,
    /// Free places for `events.sub`.
    pub streams: Arc<Semaphore>,
    /// Held while the stored templates change.
    pub templates: Mutex<()>,
    pub update: Update,
    pub soft: Soft,
    pub installs: Installs,
    pub freeze: Freeze,
    pub desktop: Desktop,
    pub screen: Screen,
    pub demo: Demo,
    pub audio: Audio,
    pub relay: Relay,
    pub problems: Problems,
    /// Browsers whose extension is connected.
    pub(crate) browsers: Mutex<Vec<Browser>>,
    /// Hosts that the student asked for.
    pub(crate) access: Mutex<Seen<String>>,
    /// Pages in the log; shared, so a new connection does not begin a new limit.
    pub(crate) pages: Mutex<Seen<(i64, String, String, bool)>>,
    inner: Mutex<Inner>,
}

impl App {
    pub fn new(cfg: Config, loaded: Loaded, db: Db, platform: Arc<dyn Platform>) -> Arc<Self> {
        Self::with_clock(cfg, loaded, db, platform, Arc::new(SystemClock))
    }

    pub fn with_clock(
        cfg: Config,
        loaded: Loaded,
        db: Db,
        platform: Arc<dyn Platform>,
        clock: Arc<dyn Clock>,
    ) -> Arc<Self> {
        let stored = db.meta_get(META_PC_NAME).unwrap_or_else(|e| {
            tracing::error!("pc_name: {e}");
            None
        });
        // A new database does not know the name; the approval does.
        let approved = || {
            let doc = loaded.membership.as_ref()?;
            Some(doc.payload::<MembershipDoc>().ok()?.pc_name)
        };
        let pc_name = stored
            .or_else(approved)
            .or_else(|| std::env::var("COMPUTERNAME").ok())
            .unwrap_or_else(|| "PC".into());
        let layer = loaded.layer.as_ref();
        let layer_until = layer.map(|l| Instant::now() + l.left(clock.now_ms()));
        let relay_host = loaded.room.as_ref().and_then(relay_host);
        let soft = Soft::load(&cfg.data_dir);
        let desktop = Desktop::load(&cfg.data_dir);
        let installs = Installs::load(&cfg.data_dir);
        let lists_dir = cfg.data_dir.join(STATE_DIR).join(LISTS_DIR);
        Arc::new(Self {
            cfg,
            identity: loaded.identity,
            room: watch::Sender::new(loaded.room.map(Arc::new)),
            room_file: Mutex::new(()),
            net_up: AtomicBool::new(false),
            db,
            platform,
            helper: Link::default(),
            ui: Link::default(),
            files: Files::default(),
            focus_keys: watch::Sender::new(false),
            shutdown: watch::Sender::new(false),
            started: Instant::now(),
            clock,
            revocations: watch::Sender::new(Arc::new(loaded.revocations)),
            guard: Guard::new(loaded.policy, loaded.layer, relay_host, lists_dir),
            roster: Roster::new(loaded.roster),
            lists: tokio::sync::Mutex::default(),
            dns: Dns::default(),
            ensure: Notify::new(),
            flush: Notify::new(),
            ui_blocked: AtomicU32::new(0),
            activity: Activity::default(),
            events: broadcast::Sender::new(EVENT_QUEUE),
            streams: Arc::new(Semaphore::new(MAX_EVENT_STREAMS)),
            templates: Mutex::new(()),
            update: Update::default(),
            soft,
            installs,
            freeze: Freeze::default(),
            desktop,
            screen: Screen::default(),
            demo: Demo::default(),
            audio: Audio::default(),
            relay: Relay::default(),
            problems: Problems::default(),
            browsers: Mutex::default(),
            access: Mutex::new(Seen::new(ACCESS_REQUEST_MS, ACCESS_REQUEST_MAX)),
            pages: Mutex::new(Seen::new(PAGE_LOG_MS, PAGE_LOG_MAX)),
            inner: Mutex::new(Inner {
                layer_until,
                membership: loaded.membership,
                pc_name,
                ..Inner::default()
            }),
        })
    }

    pub fn room(&self) -> Option<Arc<RoomDoc>> {
        self.room.borrow().clone()
    }

    pub fn rooms(&self) -> watch::Receiver<Option<Arc<RoomDoc>>> {
        self.room.subscribe()
    }

    /// Replaces the document of the same room, together with the rules that depend on it.
    pub(crate) fn set_room(&self, room: RoomDoc) {
        self.guard.set_relay(relay_host(&room));
        self.room.send_replace(Some(Arc::new(room)));
        self.ensure.notify_one();
    }

    pub fn inner(&self) -> MutexGuard<'_, Inner> {
        lock(&self.inner)
    }

    pub fn agent_pk(&self) -> Pk {
        self.identity.public()
    }

    pub fn state_of(&self, inner: &Inner) -> AgentState {
        agent_state(self.room.borrow().is_some(), inner.membership.is_some())
    }

    pub fn state(&self) -> AgentState {
        self.state_of(&self.inner())
    }

    pub fn lang(&self) -> &'static str {
        let policy = self.guard.policy();
        let wanted = policy.as_ref().map(|p| p.base.settings.lang.as_str());
        LANGS
            .iter()
            .copied()
            .find(|lang| Some(*lang) == wanted)
            .unwrap_or(DEFAULT_LANG)
    }

    /// Serials of revoked permits.
    pub fn revoked(&self) -> Arc<Revocations> {
        self.revocations.borrow().clone()
    }

    pub fn here(&self, lan_port: u16) -> HereInfo {
        let room = self.room();
        let inner = self.inner();
        HereInfo {
            key: self.identity.clone(),
            lan_port,
            state: self.state_of(&inner),
            room_id: room.as_ref().map(|r| r.room_id),
            pc_name: inner.pc_name.clone(),
            ver: VERSION.into(),
            kept: Kept {
                policy: self.guard.serial().unwrap_or(0),
                policy_id: self.guard.policy_id(),
                roster: self.roster.get().map_or(0, |r| r.serial),
                revocations: self.revoked().serial,
                lists_missing: self.guard.lists_missing(),
            },
            org_pk: room.as_ref().map(|r| r.org_pk.clone()),
            lesson_of: inner
                .lesson
                .as_ref()
                .filter(|l| !l.expired(Instant::now()))
                .map(|l| l.owner_name.clone()),
            asks_install: self.installs.is_waiting(),
        }
    }

    pub fn set_pc_name(&self, name: &str) -> linor_store::Result<()> {
        self.db.meta_set(META_PC_NAME, name)?;
        self.inner().pc_name = name.to_owned();
        self.changed();
        self.resend_ui_state();
        Ok(())
    }

    // ---- lesson ----

    /// The running lesson; an expired one is ended first.
    pub fn current_lesson<'a>(&self, inner: &'a mut Inner) -> Option<&'a mut Lesson> {
        if inner
            .lesson
            .as_ref()
            .is_some_and(|l| l.expired(Instant::now()))
        {
            self.end_lesson(inner, EndReason::Expired);
        }
        inner.lesson.as_mut()
    }

    pub fn lesson_state(&self, inner: &mut Inner) -> Option<LessonState> {
        let now_ms = self.clock.now_ms();
        self.current_lesson(inner)
            .map(|l| l.to_state(Instant::now(), now_ms))
    }

    pub fn start_lesson(&self, inner: &mut Inner, args: &LessonClaimArgs, ctx: &ConnCtx) {
        let (lesson_id, owner_pk, name) = (args.lesson_id, &ctx.peer_pk, &ctx.holder_name);
        self.login_before_lesson(inner, lesson_id);
        inner.lesson = Some(Lesson {
            lesson_id,
            owner_pk: owner_pk.clone(),
            owner_name: name.clone(),
            until: self.new_deadline(),
            class: args.class.clone(),
        });
        inner.login.new_lesson();
        self.remember(inner);
        let detail = json!({"lesson_id": lesson_id, "owner_pk": owner_pk, "owner_name": name});
        self.db.log_event("lesson_start", None, Some(&detail));
        self.send_tray(inner);
        self.changed();
    }

    pub fn new_deadline(&self) -> Instant {
        deadline(Instant::now(), self.cfg.lesson_ttl)
    }

    /// The only place where a lesson ends. Later phases add their steps here.
    pub fn end_lesson(&self, inner: &mut Inner, reason: EndReason) {
        let Some(lesson) = inner.lesson.take() else {
            return;
        };
        self.set_lock(inner, false, &lesson.owner_name);
        self.set_mute(inner, false);
        self.stop_input(inner);
        self.poll_after_lesson(inner);
        self.hand_after_lesson(inner);
        self.layer_after_lesson(inner, &lesson.owner_name);
        self.screen.lesson_over();
        self.stop_demo(inner);
        self.audio.stop();
        self.relay.stop(None);
        self.login_after_lesson(inner, lesson.lesson_id, reason);
        self.send_tray(inner);
        let detail = json!({"lesson_id": lesson.lesson_id, "reason": reason.as_str()});
        self.db.log_event("lesson_end", None, Some(&detail));
        self.update.wake.notify_one();
        self.soft.wake.notify_one();
        self.changed();
    }

    /// Called once a second.
    pub fn tick(&self) {
        let mut inner = self.inner();
        self.current_lesson(&mut inner);
        self.expire_layer(&mut inner);
        self.expire_demo(&inner);
        self.audio.expire();
        self.tick_login(&mut inner);
        self.tick_poll(&mut inner);
        self.tick_input(&mut inner);
        self.check_problems(&mut inner);
        drop(inner);
        installs::tick(self);
        self.log_window();
        self.log_open();
    }

    // ---- lock ----

    pub fn set_lock(&self, inner: &mut Inner, on: bool, by: &str) {
        let changed = inner.locked != on;
        if !changed && !on {
            return;
        }
        inner.locked = on;
        self.send_lock(inner);
        self.apply_focus_keys(inner);
        if changed {
            let kind = if on { "lock" } else { "unlock" };
            self.db.log_event(kind, None, Some(&json!({"by": by})));
            if let Some(msg) = inner.late_msg.take() {
                self.ui.send(msg);
            }
            self.changed();
        }
    }

    /// The keys are blocked during a lock, a full-screen demonstration and a login.
    pub(crate) fn apply_focus_keys(&self, inner: &Inner) {
        let on = inner.locked || self.demo.is_full() || inner.login.window();
        self.focus_keys
            .send_if_modified(|old| std::mem::replace(old, on) != on);
    }

    pub fn set_mute(&self, inner: &mut Inner, on: bool) {
        if std::mem::replace(&mut inner.muted, on) != on {
            let mark = self.muted_file();
            if on {
                if let Err(e) = atomic_write(&mark, b"") {
                    tracing::error!("{}: {e}", mark.display());
                }
            }
            if self.helper.send(HelperMsg::SoundMute { on }) && !on {
                let _ = std::fs::remove_file(mark);
            }
            self.changed();
        }
    }

    fn muted_file(&self) -> PathBuf {
        state_file(&self.cfg.data_dir, MUTED_FILE)
    }

    pub(crate) fn send_lock(&self, inner: &Inner) {
        let policy = self.guard.policy();
        let sent = self.helper.send(HelperMsg::Lock {
            on: inner.locked,
            look: policy.map_or_else(LockPolicy::default, |p| p.base.settings.lock.clone()),
        });
        if !sent && inner.locked {
            tracing::warn!("helper is not connected, the lock waits for it");
        }
    }

    /// A helper connected. It may be the old one, still locked after a broken pipe, so it is
    /// told the current state whatever it is.
    pub fn helper_ready(&self) {
        self.screen_lost();
        let mut inner = self.inner();
        // The mouse and the keyboard were given back with the old connection.
        if inner.control.take().is_some() {
            self.send_tray(&inner);
            self.db.log_event("input_off", None, None);
        }
        inner.helper.lock_shown = false;
        self.send_lock(&inner);
        // Also `false`: the helper may remember the state of an agent that was restarted.
        // The sound of the last lesson may still be off, and a helper gives back only what it took
        // itself (V04C-01).
        let mark = self.muted_file();
        let left = !inner.muted && mark.exists();
        if left {
            self.helper.send(HelperMsg::SoundMute { on: true });
        }
        if self.helper.send(HelperMsg::SoundMute { on: inner.muted }) && left {
            let _ = std::fs::remove_file(mark);
        }
        // The guard of the clipboard ends with its connection.
        if self.guard.layer().is_some_and(|l| l.layer.sticky) {
            self.helper.send(HelperMsg::ClipboardGuard { on: true });
        }
    }

    // ---- student UI ----

    pub(crate) fn send_tray(&self, inner: &Inner) {
        let state = if inner.lesson.is_some() && inner.control.is_some() {
            TrayState::Control
        } else if inner.lesson.is_some() && inner.watchers > 0 {
            TrayState::Viewing
        } else if inner.lesson.is_some() {
            TrayState::Lesson
        } else {
            TrayState::Normal
        };
        let teacher = inner.lesson.as_ref();
        self.ui.send(UiMsg::Tray {
            state,
            teacher: teacher.map_or_else(String::new, |l| l.owner_name.clone()),
        });
    }

    /// Sends the complete current state to the UI. A running demonstration comes from
    /// `pipes::serve_ui`, which begins it again for every connection, and the login from
    /// `login_ready`: only a new UI needs them again.
    pub fn resend_ui_state(&self) {
        let inner = self.inner();
        let pk = self.agent_pk();
        let logs = self.guard.policy().map(|p| p.base.settings.logs.clone());
        let logs = logs.filter(|l| l.sites || l.apps);
        self.ui.send(UiMsg::Config(UiConfig {
            log_days: logs.map_or(0, |l| l.retention_days),
            lang: self.lang().into(),
            pc_name: inner.pc_name.clone(),
            pc_code: pk.pc_code(),
            pc_code_long: pk.pc_code_long(),
            state: self.state_of(&inner),
            installs: installs::is_on(self),
        }));
        self.send_tray(&inner);
        self.ui.send(UiMsg::Hand { on: inner.hand });
        self.resend_poll(&inner);
    }
}
