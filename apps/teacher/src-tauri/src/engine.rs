//! Live state of the network: computers seen, connections and the lesson.
//!
//! The mutex is held only for short moments and never across an `await`.

use crate::app::App;
use crate::db::{AgentRow, ACTIVE};
use crate::demo::{DemoInfo, WantedDemo};
use crate::error::{AppError, Result};
use crate::exam::{self, ExamInfo};
use crate::internet::relay_of;
use crate::known;
use crate::layer::{Part, WantedLayer};
use crate::quiz::{self, QuizInfo};
use crate::screens::lock;
use crate::way::{Path, Sight, Way};
use linor_core::consts::{
    AGENT_OFFLINE_AFTER_MS, APPLOCKER_OK, DISK_LOW_END_MB, DISK_LOW_MB, LESSON_RENEW_MS,
    LESSON_TTL_MS, LOG_SYNC_INTERVAL_MS, OPEN_MAX, PROBLEMS, STATUS_POLL_MS,
};
use linor_core::crypto::Pk;
use linor_core::doc::SignedDoc;
use linor_core::freeze::Level;
use linor_core::logging::short_text;
use linor_core::policy::base::{ApplockerMode, CategoryLevel, FreezePolicy, MayAllow};
use linor_core::policy::decide::CategoryLists;
use linor_core::policy::{is_protected, normalize_rule, valid_exe, Engine as Rules, Layer, Rule};
use linor_core::proto::{
    ActiveApp, BlockedEvent, FreezeGetData, FreezeState, LessonState, LockSetArgs, OverlayEvent,
    StatusData, StudentRef,
};
use linor_core::time::now_ms;
use linor_core::wallpaper::Wallpaper;
use linor_net::iroh::Endpoint;
use linor_net::rpc::RpcClient;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{watch, Notify};
use tokio::task::AbortHandle;
use uuid::Uuid;

/// Refused hosts kept for the panel (2.8.7).
const BLOCKED_ROWS: usize = 100;
const BLOCKED_PER_PC: usize = 30;
/// Requests kept for one computer.
const REQUESTS_PER_PC: usize = 10;
/// Every computer has ended the lesson long ago: the teacher must want it again.
const LESSON_LOST_MS: i64 = LESSON_TTL_MS as i64 + 10 * 60_000;
/// A student that the computer does not know yet is told again after this time.
const SEAT_RETRY: Duration = Duration::from_secs(20);
/// A status sent before the layer was applied may come after it.
const STALE_STATUS: Duration = Duration::from_secs(2);
/// Code of the answer to an administration command for a computer on the internet.
pub const LAN_ONLY: &str = "lan_only";
/// `owner_name` of a computer that installs the updates of Windows (3.8.5).
pub const MAINTENANCE: &str = "maintenance";
/// Such a computer is asked again after this time.
const MAINTENANCE_RETRY: Duration = Duration::from_secs(60);
/// The time of the last start is computed from two clocks.
const BOOT_ERROR_MS: i64 = 30_000;

/// Periods; tests shorten them.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub status: Duration,
    pub renew: Duration,
    pub retry: Duration,
    pub logs: Duration,
    /// The local network has this time to answer before the internet is tried.
    pub net_wait: Duration,
    /// New computers of a demonstration wait this long for others (6.6).
    pub settle: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            status: Duration::from_millis(STATUS_POLL_MS),
            renew: Duration::from_millis(LESSON_RENEW_MS),
            retry: Duration::from_secs(3),
            logs: Duration::from_millis(LOG_SYNC_INTERVAL_MS),
            net_wait: Duration::from_secs(6),
            settle: Duration::from_secs(15),
        }
    }
}

/// Last discovery reply of a computer.
#[derive(Debug, Clone)]
pub struct Seen {
    pub addr: SocketAddr,
    pub at: Instant,
    /// The teacher of the lesson that runs there.
    pub lesson_of: Option<String>,
    /// A student there asks to install a program.
    pub asks_install: bool,
}

impl Seen {
    pub fn online(&self) -> bool {
        self.at.elapsed() < Duration::from_millis(AGENT_OFFLINE_AFTER_MS.unsigned_abs())
    }
}

/// What every computer of the lesson must look like (1.9.8, 2.8.2, 4.5.9).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesiredState {
    pub locked: bool,
    pub lock_text: String,
    /// Computers whose lock or sound the teacher changed after that of the room.
    pub own_lock: BTreeMap<Pk, LockSetArgs>,
    pub own_mute: BTreeMap<Pk, bool>,
    pub layer: WantedLayer,
    /// Grows with every change of `layer`.
    pub layer_rev: u64,
    #[serde(skip)]
    pub demo: Option<WantedDemo>,
    /// The microphone is on (6.7).
    #[serde(skip)]
    pub audio: Option<Uuid>,
    /// Only these hear it; `None`: all.
    #[serde(skip)]
    pub audio_to: Option<BTreeSet<Pk>>,
    /// The class of the lesson, when the teacher named one (7.2.4).
    pub class: Option<String>,
    pub muted: bool,
    /// Students that the computers have not been told yet (7.3.4).
    pub seats: BTreeMap<Pk, Uuid>,
}

impl DesiredState {
    pub fn lock_args(&self, pk: &Pk) -> LockSetArgs {
        let own = self.own_lock.get(pk).cloned();
        own.unwrap_or_else(|| LockSetArgs {
            on: self.locked,
            text: self.lock_text.clone(),
        })
    }

    /// The voice that this computer has to play.
    pub fn voice(&self, pk: &Pk) -> Option<Uuid> {
        let to = self.audio_to.as_ref();
        self.audio.filter(|_| to.is_none_or(|to| to.contains(pk)))
    }

    pub fn muted(&self, pk: &Pk) -> bool {
        self.own_mute.get(pk).copied().unwrap_or(self.muted)
    }
}

/// `saved` keeps it on the disk.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Lesson {
    pub lesson_id: Uuid,
    pub started_ms: i64,
    /// A computer confirmed the lesson then.
    pub alive_ms: i64,
    /// The application was away for a long time, or it was started again. Nothing is sent
    /// until the teacher says that the lesson goes on.
    #[serde(skip)]
    pub asks: bool,
    pub desired: DesiredState,
    /// Sites that the students ask for, newest first; they end with the lesson.
    #[serde(skip)]
    pub requests: VecDeque<Request>,
    /// Computers that were in the lesson.
    pub joined: HashSet<Pk>,
}

impl Lesson {
    /// Yesterday's lesson must not lock today's students when the computer wakes up.
    pub fn check_lost(&mut self) -> bool {
        if !self.asks && now_ms() - self.alive_ms > LESSON_LOST_MS {
            self.ask();
            return true;
        }
        false
    }

    /// The screen and the voice of the teacher do not come back by themselves.
    pub fn ask(&mut self) {
        self.asks = true;
        self.desired.demo = None;
        self.desired.audio = None;
    }
}

/// A student asks to open a site (E.5).
#[derive(Debug, Clone)]
pub struct Request {
    pub pk: Pk,
    pub ts_ms: i64,
    pub host: String,
}

/// What is known about the layer of one computer; the answer to the last attempt.
#[derive(Debug, Clone, Default)]
pub struct LinkLayer {
    /// `layer_rev` of the last attempt that got an answer.
    pub rev: Option<u64>,
    /// Base policy of the computer at that moment: another one means other rights.
    pub serial: Option<u64>,
    pub at: Option<Instant>,
    /// The computer says that a layer is in force.
    pub active: bool,
    pub error: Option<String>,
    pub partial: Vec<Part>,
}

pub struct Attempt {
    /// Becomes `Link::wake`: tells the attempt from its successor.
    pub wake: Arc<Notify>,
    pub task: AbortHandle,
}

/// Connection to one computer of the selected room.
#[derive(Default)]
pub struct Link {
    /// Works with the open connection.
    pub task: Option<AbortHandle>,
    /// Present while connected.
    pub rpc: Option<RpcClient>,
    pub way: Way,
    /// Opens a connection. The other one stays until this one is ready.
    pub attempt: Option<Attempt>,
    /// No attempt over the local network, or over the internet, before this time.
    pub lan_at: Option<Instant>,
    pub net_at: Option<Instant>,
    /// Attempts in a row that did not reach the computer.
    pub failed: u32,
    /// It has answered to the discovery since it was switched on.
    pub answers: bool,
    /// Older replies to the discovery prove nothing.
    pub lan_failed: Option<Instant>,
    /// Lesson that this computer accepted, and the time of the last renewal.
    pub claimed: Option<(Uuid, Instant)>,
    /// Lesson of another teacher.
    pub busy: Option<LessonState>,
    /// The computer refused the lesson then: it installs the updates of Windows.
    maintenance: Option<Instant>,
    pub user: Option<String>,
    pub locked: bool,
    pub active: Option<ActiveApp>,
    pub site: Option<String>,
    pub sites: Vec<String>,
    pub behind: Vec<String>,
    pub student: Option<StudentRef>,
    /// It refused the student of the lesson then.
    pub seat_refused: Option<Instant>,
    /// What the computer says about its sound; an older program does not tell.
    pub muted: Option<bool>,
    /// The hand is up since then.
    pub hand_ms: Option<i64>,
    /// Serial of the base policy; unknown before the first status.
    pub base_serial: Option<u64>,
    /// Serial of the list of the students there.
    pub roster_serial: u64,
    pub layer: LinkLayer,
    /// Gets the pictures of the demonstration.
    pub demo: bool,
    /// The demonstration that the computer itself says it shows.
    pub shows: Option<Uuid>,
    /// It tells also whether somebody is there to see it.
    pub tells: bool,
    pub clock_bad: bool,
    /// The computer can send pictures.
    pub screen: bool,
    /// It knows the restrictions of Windows and the picture of the room.
    pub restrict: bool,
    /// The picture of the room that it has.
    pub wallpaper: Option<Wallpaper>,
    pub frozen: bool,
    /// Marks of the `overlay` events (3.7.5). The computer sends every event once, so they
    /// stay after a lost connection. They end with a restart or a better `freeze.get`.
    pub overlay: Level,
    pub disk_low: bool,
    /// What does not work there.
    pub problems: Vec<String>,
    /// Last start of the computer, by the clock of this one.
    boot_ms: Option<i64>,
    /// Refused by the computer; stays until a `hello` succeeds.
    pub error: Option<String>,
    /// Start of the first attempt that did not reach the computer, and its error.
    pub unreachable: Option<(Instant, String)>,
    /// Held while the lock state is sent, so that the newest one always arrives last.
    pub lock_gate: Arc<tokio::sync::Mutex<()>>,
    /// Makes the connection task look at the state now.
    pub wake: Arc<Notify>,
}

impl Link {
    pub fn disconnect(&mut self) {
        if let Some(rpc) = self.rpc.take() {
            rpc.close();
        }
        self.claimed = None;
        self.busy = None;
        self.maintenance = None;
        self.frozen = false;
        self.user = None;
        self.locked = false;
        self.active = None;
        self.site = None;
        self.sites.clear();
        self.behind.clear();
        self.student = None;
        self.seat_refused = None;
        self.muted = None;
        self.hand_ms = None;
        self.base_serial = None;
        self.layer = LinkLayer::default();
        self.demo = false;
        self.shows = None;
        self.problems.clear();
        self.wallpaper = None;
    }

    /// The student may be told, or told again.
    pub fn seat_due(&self) -> bool {
        self.seat_refused
            .is_none_or(|at| at.elapsed() >= SEAT_RETRY)
    }

    /// The pictures of this demonstration are in front of somebody.
    pub fn sees(&self, demo_id: Uuid) -> bool {
        if self.tells {
            self.rpc.is_some() && self.shows == Some(demo_id)
        } else {
            self.demo
        }
    }

    pub fn hand(&mut self, on: bool) {
        self.hand_ms = on.then(|| self.hand_ms.unwrap_or_else(now_ms));
    }

    pub fn status(&mut self, mut status: StatusData, me: &Pk) {
        // These texts come from a student's computer and go to the page four times a second.
        let active = status.active.iter_mut();
        let texts = active.flat_map(|a| [&mut a.exe, &mut a.title]);
        let texts = texts.chain(&mut status.user).chain(&mut status.site);
        status.sites.truncate(OPEN_MAX);
        status.behind.truncate(OPEN_MAX);
        let texts = texts.chain(&mut status.sites).chain(&mut status.behind);
        let texts = texts.chain(status.student.as_mut().map(|s| &mut s.name));
        for text in texts.chain(status.lesson.as_mut().map(|l| &mut l.owner_name)) {
            *text = short_text(text);
        }
        self.user = status.user;
        self.locked = status.locked;
        self.shows = status.demo;
        self.muted = status.muted;
        self.tells = status.muted.is_some();
        // Only the codes that have a text here.
        self.problems = status.problems;
        self.problems.retain(|p| PROBLEMS.contains(&p.as_str()));
        self.problems.truncate(PROBLEMS.len());
        self.active = status.active;
        self.site = status.site;
        self.sites = status.sites;
        self.behind = status.behind;
        let now = now_ms();
        self.wallpaper = status.wallpaper.filter(|w| w.check(now).is_ok());
        self.student = status.student;
        // The status does not tell about the maintenance.
        let in_maintenance = |at: Instant| at.elapsed() < MAINTENANCE_RETRY;
        if status.lesson.is_some() || !self.maintenance.is_some_and(in_maintenance) {
            self.maintenance = None;
            self.busy = status.lesson.filter(|l| l.owner_pk != *me);
        }
        let boot_ms = now_ms() - status.uptime_ms;
        if self.boot_ms.is_some_and(|b| boot_ms > b + BOOT_ERROR_MS) {
            self.overlay = Level::Normal;
            self.disk_low = false;
        }
        self.boot_ms = Some(boot_ms);
        self.frozen = status.freeze.current == FreezeState::Frozen;
        if !self.frozen {
            self.overlay = Level::Normal;
        }
        let serial = Some(status.guard.base_serial);
        self.base_serial = serial;
        if self.roster_serial != status.roster_serial {
            // The new list may have the student.
            self.seat_refused = None;
        }
        self.roster_serial = status.roster_serial;
        if self.layer.serial.is_none() {
            self.layer.serial = serial;
        }
        let fresh = |at: Instant| at.elapsed() < STALE_STATUS;
        if status.guard.lesson_active || !self.layer.at.is_some_and(fresh) {
            self.layer.active = status.guard.lesson_active;
        }
    }

    /// The computer refused the lesson.
    pub fn refused_lesson(&mut self, mut foreign: LessonState) {
        foreign.owner_name = short_text(&foreign.owner_name);
        self.maintenance = (foreign.owner_name == MAINTENANCE).then(Instant::now);
        self.busy = Some(foreign);
    }

    pub fn overlay_event(&mut self, event: &OverlayEvent) {
        match event.level.as_str() {
            "warning" => self.overlay = Level::Warning,
            "critical" => self.overlay = Level::Critical,
            "disk_low" => self.disk_low = true,
            other => tracing::debug!("unknown overlay level: {other}"),
        }
    }

    /// Corrects the marks by an answer to `freeze.get`; the limits are those of the agent.
    pub fn measured(&mut self, data: &FreezeGetData, limits: &FreezePolicy) {
        let used = data.overlay.used_mb * 100;
        if let (FreezeState::Frozen, Some(pct)) =
            (data.current, used.checked_div(data.overlay.max_mb))
        {
            self.overlay = self.overlay.next(pct, limits.warn_pct, limits.crit_pct);
        }
        if data.disk_free_mb < DISK_LOW_MB {
            self.disk_low = true;
        } else if data.disk_free_mb > DISK_LOW_END_MB {
            self.disk_low = false;
        }
    }

    /// Stops everything, also a connection attempt.
    pub fn stop(&mut self) {
        self.stop_attempt();
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.disconnect();
    }

    pub fn stop_attempt(&mut self) {
        if let Some(attempt) = self.attempt.take() {
            attempt.task.abort();
        }
    }

    /// Network of the open connection.
    pub fn path(&self) -> Path {
        match self.rpc {
            Some(_) => self.way.on,
            None => Path::None,
        }
    }

    pub fn sight(&self, seen: Option<&Seen>) -> Sight {
        match seen.filter(|s| s.online()) {
            None => Sight::No,
            Some(s) if self.lan_failed.is_some_and(|failed| s.at <= failed) => Sight::Old,
            Some(_) => Sight::Fresh,
        }
    }

    /// An unreachable computer that is just switched off gives no replies either. Only a
    /// reply after the failed attempt shows that it runs and cannot be reached.
    fn shown_error(&self, seen: Option<&Seen>) -> Option<String> {
        let unreachable = || {
            let (since, code) = self.unreachable.as_ref()?;
            seen.is_some_and(|s| s.at > *since).then(|| code.clone())
        };
        self.error.clone().or_else(unreachable)
    }
}

/// What a teacher may change in this room, from the published policy (2.8.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rights {
    pub may_allow: MayAllow,
    pub may_allowlist: bool,
    /// Only categories that are blocked now: opening the others changes nothing.
    pub may_open_categories: Vec<String>,
    pub may_dev_mode: bool,
    /// AppLocker restricts the programs here; without it `dev_mode` changes nothing.
    pub applocker: bool,
}

/// Parts of the published policy that the room page needs.
struct RoomRules {
    room_id: Uuid,
    serial: u64,
    /// `None` until a policy is published.
    policy: Option<(Rights, Rules)>,
}

#[derive(Default)]
pub struct State {
    pub selected: Option<Uuid>,
    pub seen: HashMap<Pk, Seen>,
    pub links: HashMap<Pk, Link>,
    pub lesson: Option<Lesson>,
    /// Computers that have not confirmed the end of this lesson, and the time of the end.
    pub owed: HashMap<Pk, (Uuid, Instant)>,
    /// Connections must be opened again when the lesson ends.
    pub reopen: bool,
    /// Refused hosts of the selected room, newest first.
    pub blocked: VecDeque<(Pk, BlockedEvent)>,
    rules: Option<RoomRules>,
}

impl State {
    /// Closes every connection; `manage` opens the needed ones again.
    pub fn drop_links(&mut self) {
        for link in self.links.values_mut() {
            link.stop();
        }
        self.links.clear();
        self.reopen = false;
    }

    /// The computer has accepted this lesson.
    pub fn owns(&self, pk: &Pk, lesson_id: Uuid) -> bool {
        let claimed = self.links.get(pk).and_then(|l| l.claimed);
        claimed.is_some_and(|(id, _)| id == lesson_id)
    }

    /// The published policy is read again.
    pub fn forget_rules(&mut self) {
        self.rules = None;
    }

    /// Only for the own lesson: without one there is nothing to allow.
    pub fn add_request(&mut self, pk: &Pk, host: &str) {
        let claimed = self.links.get(pk).and_then(|l| l.claimed);
        let Some(lesson) = self.lesson.as_mut() else {
            return;
        };
        if claimed.is_none_or(|(id, _)| id != lesson.lesson_id) {
            return;
        }
        // The text comes from a student's computer.
        let Ok(Rule::Domain(host)) = normalize_rule(host) else {
            return;
        };
        let requests = &mut lesson.requests;
        requests.retain(|r| r.pk != *pk || r.host != host);
        requests.push_front(Request {
            pk: pk.clone(),
            ts_ms: now_ms(),
            host,
        });
        // One computer cannot push out the requests of the others.
        let mut own = 0;
        requests.retain(|r| {
            own += usize::from(r.pk == *pk);
            r.pk != *pk || own <= REQUESTS_PER_PC
        });
    }

    /// The teacher says no: the request leaves the list.
    pub fn refuse_request(&mut self, pk: &Pk, host: &str) {
        if let Some(lesson) = &mut self.lesson {
            lesson.requests.retain(|r| r.pk != *pk || r.host != host);
        }
    }

    pub fn add_blocked(&mut self, pk: &Pk, mut event: BlockedEvent) {
        event.host = short_text(&event.host);
        event.rule = short_text(&event.rule);
        self.blocked.push_front((pk.clone(), event));
        // One computer cannot push out the rows of the others.
        let mut own = 0;
        self.blocked.retain(|(of, _)| {
            own += usize::from(of == pk);
            of != pk || own <= BLOCKED_PER_PC
        });
        self.blocked.truncate(BLOCKED_ROWS);
    }
}

#[derive(Default)]
pub struct Engine {
    state: Mutex<State>,
    pub endpoint: OnceLock<Endpoint>,
    pub timing: Timing,
    /// Start and end of a lesson never overlap.
    pub lesson_gate: tokio::sync::Mutex<()>,
    /// Two publications never take the same serial.
    pub publish_gate: Mutex<()>,
    /// Held while one computer tells the policy or the students.
    pub learning: tokio::sync::Mutex<()>,
    /// Policies of other administrators that stopped a publication.
    pub elsewhere: Mutex<HashMap<Uuid, SignedDoc>>,
    /// The administrator who has just taken the room; the page tells about it once (8.3.2).
    pub taken_over: Mutex<Option<String>>,
    /// The lesson, its computers or the wanted pictures have changed.
    pub changed: watch::Sender<()>,
}

impl Engine {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn endpoint(&self) -> Result<&Endpoint> {
        self.endpoint.get().ok_or_else(|| AppError::new("offline"))
    }

    pub fn lesson_active(&self) -> bool {
        self.state().lesson.is_some()
    }

    /// Returns when `done` is true; looks at it after every change.
    pub async fn until(&self, done: impl Fn() -> bool) {
        let mut changed = self.changed.subscribe();
        while !done() {
            // The sender lives as long as `self`.
            let _ = changed.changed().await;
        }
    }

    /// Address of a computer that answered lately.
    pub fn address(&self, pk: &Pk) -> Result<SocketAddr> {
        let state = self.state();
        if let Some(seen) = state.seen.get(pk).filter(|s| s.online()) {
            return Ok(seen.addr);
        }
        let over_internet = state.links.get(pk).is_some_and(|l| l.path() == Path::Net);
        // It is there, but the administration works only on the local network (6.3.7).
        let code = if over_internet { LAN_ONLY } else { "offline" };
        Err(AppError::new(code))
    }

    pub fn over_internet(&self, pk: &Pk) -> bool {
        let state = self.state();
        state.links.get(pk).is_some_and(|l| l.path() == Path::Net)
    }
}

// ---- snapshot for the pages (1.9.5) ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LessonInfo {
    pub lesson_id: Uuid,
    pub mine: bool,
    pub owner_name: Option<String>,
    /// Unknown for the lesson of another teacher.
    pub started_ms: Option<i64>,
    pub class: Option<String>,
    /// The teacher must say whether it goes on.
    pub asks: Option<Interrupted>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Interrupted {
    /// A computer confirmed the lesson for the last time.
    pub at_ms: i64,
    /// Computers whose screens were locked then.
    pub locked: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[expect(clippy::struct_excessive_bools)]
pub struct PcInfo {
    pub agent_pk: Pk,
    pub pc_name: String,
    pub state: String,
    pub online: bool,
    pub connected: bool,
    /// Network of the connection.
    pub path: Option<Path>,
    /// In the lesson of this application.
    pub in_lesson: bool,
    pub user: Option<String>,
    pub locked: bool,
    /// The sound is off there.
    pub muted: bool,
    /// Program in use and its window title.
    pub active: Option<ActiveApp>,
    /// The site in the browser in front, and all the open ones.
    pub site: Option<String>,
    pub sites: Vec<String>,
    /// Open programs behind the one in front.
    pub behind: Vec<String>,
    /// The student there hears the teacher.
    pub hears: bool,
    /// The student there sees the screen of the teacher.
    pub watches: bool,
    /// Why the rules of the lesson are not in force here.
    pub layer_error: Option<String>,
    /// Parts of these rules that the base policy does not let through.
    pub partial: Vec<Part>,
    pub agent_ver: Option<String>,
    pub busy_owner: Option<String>,
    pub clock_bad: bool,
    pub error: Option<String>,
    pub frozen: bool,
    /// Use of the overlay.
    pub overlay: Level,
    pub disk_low: bool,
    /// Codes of what does not work there (`problem.<code>`).
    pub problems: Vec<String>,
    /// No news of the screen for some time (4.2.8).
    pub picture_old: bool,
    /// The student who works there.
    pub student: Option<StudentRef>,
    /// The student calls the teacher since then.
    pub hand_ms: Option<i64>,
    /// Place in the layout of the room.
    pub seat: Option<(i64, i64)>,
}

/// The wanted rules of the lesson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayerInfo {
    pub layer: Layer,
    pub template_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockedInfo {
    pub ts_ms: i64,
    pub pc_name: String,
    pub host: String,
    pub rule: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RequestInfo {
    pub agent_pk: Pk,
    pub ts_ms: i64,
    pub pc_name: String,
    pub host: String,
    /// The rule that a lesson cannot lift.
    pub hard: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoomSnapshot {
    pub room_id: Uuid,
    pub lesson: Option<LessonInfo>,
    pub pcs: Vec<PcInfo>,
    pub layer: Option<LayerInfo>,
    /// `None` until a policy is published here.
    pub rights: Option<Rights>,
    pub blocked: Vec<BlockedInfo>,
    pub requests: Vec<RequestInfo>,
    /// Programs in use now that a lesson may block.
    pub programs: Vec<String>,
    pub demo: Option<DemoInfo>,
    /// The students hear the teacher.
    pub audio: bool,
    /// The question or the test, also when it is over (7.6).
    pub quiz: Option<QuizInfo>,
    /// The exam, also when it is over (7.9).
    pub exam: Option<ExamInfo>,
    /// Speed of all pictures (4.6.2).
    pub kbps: u64,
    /// The relay of the room answers; `None` while the internet is off here.
    pub relay: Option<bool>,
}

/// `PC-2` comes before `PC-10`; letter case does not matter.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let (Some(x), Some(y)) = (a.peek().copied(), b.peek().copied()) else {
            return a.peek().is_some().cmp(&b.peek().is_some());
        };
        let order = if x.is_ascii_digit() && y.is_ascii_digit() {
            let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                let mut digits = String::new();
                while let Some(d) = it.next_if(char::is_ascii_digit) {
                    digits.push(d);
                }
                digits.trim_start_matches('0').to_owned()
            };
            let (x, y) = (number(&mut a), number(&mut b));
            x.len().cmp(&y.len()).then_with(|| x.cmp(&y))
        } else {
            a.next();
            b.next();
            x.to_lowercase().cmp(y.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

pub fn by_name(a: &AgentRow, b: &AgentRow) -> Ordering {
    natural_cmp(&a.pc_name, &b.pc_name).then_with(|| a.agent_pk.as_str().cmp(b.agent_pk.as_str()))
}

/// Active computers of a room in display order.
pub fn active_rows(app: &App, room_id: Uuid) -> Result<Vec<AgentRow>> {
    let mut rows = app.db.agents()?;
    rows.retain(|r| r.room_id == room_id && r.state == ACTIVE);
    rows.sort_by(by_name);
    Ok(rows)
}

/// Rights of the room. The policy is large, so it is read only after a publication.
pub fn rights(app: &App, room_id: Uuid) -> Result<Option<Rights>> {
    let serial = known::policy_serial(app, room_id)?;
    let known = |rules: &RoomRules| (rules.room_id, rules.serial) == (room_id, serial);
    if let Some(rules) = app.engine.state().rules.as_ref().filter(|r| known(r)) {
        return Ok(rules.policy.as_ref().map(|(rights, _)| rights.clone()));
    }
    let policy = known::policy(app, room_id)?.map(|p| {
        let categories = &p.settings.guard.categories;
        let of_level = |level| {
            let all = categories.iter();
            all.filter_map(move |(name, l)| (*l == level).then_some(name))
        };
        // Only the hard lists decide something here.
        let lists: CategoryLists = of_level(CategoryLevel::Hard)
            .filter_map(|name| Some((name.clone(), app.lists.category(name)?)))
            .collect();
        let lesson = &p.settings.lesson;
        let rights = Rights {
            may_allow: lesson.may_allow,
            may_allowlist: lesson.may_allowlist,
            may_open_categories: of_level(CategoryLevel::Block)
                .filter(|name| lesson.may_open_categories.contains(name))
                .cloned()
                .collect(),
            may_dev_mode: lesson.may_dev_mode,
            applocker: APPLOCKER_OK && p.settings.apps.applocker == ApplockerMode::Enforce,
        };
        (rights, Rules::with_categories(&p, None, None, &lists))
    });
    let rights = policy.as_ref().map(|(rights, _)| rights.clone());
    app.engine.state().rules = Some(RoomRules {
        room_id,
        serial,
        policy,
    });
    Ok(rights)
}

/// Requests that are not answered yet.
fn requests(state: &State, lesson: &Lesson, names: &HashMap<Pk, String>) -> Vec<RequestInfo> {
    let rules = state.rules.as_ref().and_then(|r| r.policy.as_ref());
    let layer = lesson.desired.layer.layer();
    let allowed = |host: &str| {
        let rule = |r: &Rule| matches!(r, Rule::Domain(d) if d == host);
        layer.is_some_and(|l| l.allow.iter().any(rule))
    };
    let waiting = lesson.requests.iter().filter(|r| !allowed(&r.host));
    waiting
        .filter_map(|r| {
            let reason = rules.and_then(|(_, rules)| rules.decide(&r.host).reason);
            Some(RequestInfo {
                agent_pk: r.pk.clone(),
                ts_ms: r.ts_ms,
                pc_name: names.get(&r.pk)?.clone(),
                host: r.host.clone(),
                hard: reason
                    .filter(|reason| reason.starts_with("hard"))
                    .map(Cow::into_owned),
            })
        })
        .collect()
}

/// State of the selected room; `None` when no room is selected.
pub fn snapshot(app: &App) -> Result<Option<RoomSnapshot>> {
    let Some(room_id) = app.engine.state().selected else {
        return Ok(None);
    };
    let rows = active_rows(app, room_id)?;
    let rights = rights(app, room_id)?;
    let relay = relay_of(app, room_id)?.map(|url| app.internet.is_online(&url));
    let names: HashMap<Pk, String> = rows
        .iter()
        .map(|r| (r.agent_pk.clone(), r.pc_name.clone()))
        .collect();
    let state = app.engine.state();
    let none = Link::default();
    let mut foreign = None;
    let pcs: Vec<PcInfo> = rows
        .into_iter()
        .map(|row| {
            let link = state.links.get(&row.agent_pk).unwrap_or(&none);
            let connected = link.rpc.is_some();
            let seen = state.seen.get(&row.agent_pk);
            if foreign.is_none() {
                // A computer in maintenance is not a lesson of another teacher.
                let lesson = link.busy.as_ref();
                foreign = lesson.filter(|_| link.maintenance.is_none());
            }
            PcInfo {
                online: connected || seen.is_some_and(Seen::online),
                connected,
                path: Some(link.path()).filter(|p| *p != Path::None),
                in_lesson: link.claimed.is_some(),
                muted: link.muted == Some(true),
                user: link.user.clone(),
                locked: link.locked,
                busy_owner: link.busy.as_ref().map(|l| l.owner_name.clone()),
                clock_bad: link.clock_bad,
                error: link.shown_error(seen),
                active: link.active.clone(),
                site: link.site.clone(),
                sites: link.sites.clone(),
                behind: link.behind.clone(),
                hears: link.claimed.is_some()
                    && (state.lesson.as_ref())
                        .is_some_and(|l| l.desired.voice(&row.agent_pk).is_some()),
                watches: link.claimed.is_some() && link.demo,
                layer_error: link.layer.error.clone(),
                partial: link.layer.partial.clone(),
                frozen: link.frozen,
                overlay: if connected {
                    link.overlay
                } else {
                    Level::Normal
                },
                disk_low: connected && link.disk_low,
                problems: {
                    let mut problems = link.problems.clone();
                    if link.seat_refused.is_some() {
                        problems.push("no_student".into());
                    }
                    problems
                },
                picture_old: app.screens.is_old(&row.agent_pk),
                student: link.student.clone(),
                hand_ms: link.hand_ms.filter(|_| link.claimed.is_some()),
                seat: row.seat,
                agent_pk: row.agent_pk,
                pc_name: row.pc_name,
                state: row.state,
                agent_ver: row.agent_ver,
            }
        })
        .collect();
    let lesson = match (&state.lesson, foreign) {
        (Some(l), _) => Some(LessonInfo {
            lesson_id: l.lesson_id,
            mine: true,
            owner_name: None,
            started_ms: Some(l.started_ms),
            class: l.desired.class.clone(),
            asks: l.asks.then(|| Interrupted {
                at_ms: l.alive_ms,
                locked: l
                    .joined
                    .iter()
                    .filter(|pk| l.desired.lock_args(pk).on)
                    .count(),
            }),
        }),
        (None, Some(l)) => Some(LessonInfo {
            lesson_id: l.lesson_id,
            mine: false,
            owner_name: Some(l.owner_name.clone()),
            started_ms: None,
            class: None,
            asks: None,
        }),
        (None, None) => None,
    };
    let layer = state.lesson.as_ref().and_then(|l| {
        let want = &l.desired.layer;
        Some(LayerInfo {
            layer: want.layer()?.clone(),
            template_id: want.template_id(),
        })
    });
    let wanted = state.lesson.as_ref().map(|l| &l.desired);
    let demo = wanted.and_then(|d| d.demo.as_ref()).map(|demo| {
        let (level, kbps) = app.demo.speed();
        let share = lock(&app.demo.share);
        DemoInfo {
            mode: demo.mode,
            shown: state
                .links
                .iter()
                .filter(|(pk, l)| l.sees(demo.demo_id) || share.shows(pk, l.shows))
                .count(),
            targets: pcs.iter().filter(|p| demo.is_for(&p.agent_pk)).count(),
            level,
            kbps,
        }
    });
    let blocked = state
        .blocked
        .iter()
        .filter_map(|(pk, e)| {
            Some(BlockedInfo {
                ts_ms: e.ts_ms,
                pc_name: names.get(pk)?.clone(),
                host: e.host.clone(),
                rule: e.rule.clone(),
            })
        })
        .collect();
    let requests = state.lesson.as_ref().map(|l| requests(&state, l, &names));
    let programs: BTreeSet<String> = pcs
        .iter()
        .filter_map(|p| Some(p.active.as_ref()?.exe.to_lowercase()))
        .filter(|exe| valid_exe(exe) && !is_protected(exe))
        .collect();
    let requests = requests.unwrap_or_default();
    let programs = programs.into_iter().collect();
    Ok(Some(RoomSnapshot {
        room_id,
        lesson,
        pcs,
        layer,
        rights,
        blocked,
        requests,
        programs,
        demo,
        audio: wanted.is_some_and(|d| d.audio.is_some()),
        quiz: quiz::info(app),
        exam: exam::info(app),
        kbps: app.traffic.shown_kbps(),
        relay,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut names = [
            "PC-10", "pc-2", "PC-1", "A", "PC", "PC-02a", "PC-100", "PC-9",
        ];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            ["A", "PC", "PC-1", "pc-2", "PC-02a", "PC-9", "PC-10", "PC-100"]
        );
        assert_eq!(natural_cmp("PC-007", "PC-7"), Ordering::Equal);
        assert_eq!(
            natural_cmp("1", "99999999999999999999999999999999"),
            Ordering::Less
        );
    }
}
