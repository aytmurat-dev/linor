//! Messages of the RPC protocol (E.3–E.5), discovery (E.2) and local pipes (E.7).

use crate::consts::{AUDIO_CHANNELS, AUDIO_RATE, SITE_URL_MAX, THAW_BOOTS_MAX};
use crate::crypto::{verify, KeyPair, Pk};
use crate::doc::SignedDoc;
use crate::installs::InstallState;
use crate::policy::base::{GuardMode, OverlayType};
use crate::policy::{valid_exe, Action, Effective, Layer, Rule};
use crate::soft::{InstalledProgram, InstallerExt, JobState};
use crate::wallpaper::{Wallpaper, WallpaperStyle};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::net::IpAddr;
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Request {
    pub id: Uuid,
    pub op: String,
    #[serde(default)]
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Response {
    pub id: Uuid,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub err: Option<ErrBody>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ErrBody {
    pub code: ErrCode,
    pub msg: String,
    /// Extra fields such as `owner_name`, `until_ms` or `stored_serial`.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ErrCode {
    Unauthorized,
    Forbidden,
    LanOnly,
    NotOwner,
    Busy,
    BadRequest,
    NotFound,
    Conflict,
    NotPaired,
    TooLarge,
    Unsupported,
    #[serde(other)]
    Internal,
}

impl ErrCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::Forbidden => "forbidden",
            Self::LanOnly => "lan_only",
            Self::NotOwner => "not_owner",
            Self::Busy => "busy",
            Self::BadRequest => "bad_request",
            Self::NotFound => "not_found",
            Self::Conflict => "conflict",
            Self::NotPaired => "not_paired",
            Self::TooLarge => "too_large",
            Self::Unsupported => "unsupported",
            Self::Internal => "internal",
        }
    }
}

/// Agent state (D.5). The order matters: a later state accepts more commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    Unpaired,
    Pending,
    Active,
}

impl AgentState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unpaired => "unpaired",
            Self::Pending => "pending",
            Self::Active => "active",
        }
    }
}

// ---- Phase 1 commands ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct HelloArgs {
    pub permit: SignedDoc,
    #[serde(default)]
    pub app_ver: String,
    #[serde(default)]
    pub lang: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LessonState {
    #[ts(type = "string")]
    pub lesson_id: Uuid,
    pub owner_pk: Pk,
    pub owner_name: String,
    #[ts(type = "number")]
    pub until_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct HelloData {
    pub agent_pk: Pk,
    pub pc_name: String,
    pub agent_ver: String,
    pub state: AgentState,
    #[ts(type = "string | null")]
    pub room_id: Option<Uuid>,
    #[ts(type = "number")]
    pub time_ms: i64,
    pub lesson: Option<LessonState>,
    #[serde(default)]
    pub caps: Vec<String>,
    /// Proof of the approval, signed by an administrator.
    #[serde(default)]
    pub membership: Option<SignedDoc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct GuardStatus {
    #[ts(type = "number")]
    pub base_serial: u64,
    pub lesson_active: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum FreezeState {
    Frozen,
    Thawed,
    #[default]
    Unavailable,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct FreezeStatus {
    pub current: FreezeState,
    pub next: FreezeState,
    pub thaw_boots_left: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct OverlayUse {
    pub r#type: OverlayType,
    #[ts(type = "number")]
    pub max_mb: u64,
    #[ts(type = "number")]
    pub used_mb: u64,
}

/// Reply of `freeze.get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FreezeGetData {
    pub current: FreezeState,
    pub next: FreezeState,
    pub thaw_boots_left: u32,
    pub overlay: OverlayUse,
    #[ts(type = "number")]
    pub disk_free_mb: u64,
}

/// Reply of `soft.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftListData {
    pub programs: Vec<InstalledProgram>,
    /// More than `SOFT_LIST_MAX`: the rest is not told.
    #[serde(default)]
    pub truncated: bool,
}

/// `soft.put`; the bytes follow unless the answer comes first: the file is there already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftPutArgs {
    pub sha256: String,
    pub size: u64,
    pub ext: InstallerExt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftJobInfo {
    pub job_id: Uuid,
    pub issued_ms: i64,
    /// `install` or `remove`, with the program of the last step.
    pub action: String,
    pub name: String,
    pub version: String,
    /// Steps that are over, and all of them.
    pub done: u32,
    pub steps: u32,
    #[serde(flatten)]
    pub state: JobState,
}

/// Reply of `soft.jobs` and `soft.run`: the newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftJobsData {
    pub jobs: Vec<SoftJobInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftCancelArgs {
    pub job_id: Uuid,
}

/// Reply of `diag.get`: texts for the support.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagData {
    pub summary: String,
    /// The last lines.
    pub log: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum FreezeMode {
    Frozen,
    Thawed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FreezeSetArgs {
    pub mode: FreezeMode,
    /// Starts of Windows without protection; 0: until the next `frozen`.
    #[serde(default)]
    pub thaw_boots: u32,
    #[serde(default)]
    pub reboot: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StudentRef {
    #[ts(type = "string")]
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ActiveApp {
    pub exe: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct StatusData {
    pub pc_name: String,
    pub agent_ver: String,
    #[ts(type = "number")]
    pub uptime_ms: i64,
    pub user: Option<String>,
    pub locked: bool,
    pub lesson: Option<LessonState>,
    #[serde(default)]
    pub guard: GuardStatus,
    #[serde(default)]
    pub freeze: FreezeStatus,
    #[serde(default)]
    pub student: Option<StudentRef>,
    #[serde(default)]
    pub active: Option<ActiveApp>,
    #[serde(default)]
    #[ts(type = "number")]
    pub revocations_serial: u64,
    #[serde(default)]
    #[ts(type = "number")]
    pub roster_serial: u64,
    /// Codes of what does not work there (`problem.<code>` in the locales).
    #[serde(default)]
    pub problems: Vec<String>,
    /// The demonstration that is on its screen.
    #[serde(default)]
    pub demo: Option<Uuid>,
    /// It passes on and checks the seals of tiles (V10S-03).
    #[serde(default)]
    pub sealed_demo: bool,
    /// The sound of the lesson is off. With this field `demo` is empty while nobody can see it.
    #[serde(default)]
    pub muted: Option<bool>,
    /// The site in the browser in front.
    #[serde(default)]
    pub site: Option<String>,
    /// Every site that is open in a browser, also `site`.
    #[serde(default)]
    pub sites: Vec<String>,
    /// Programs with a window behind the one in front.
    #[serde(default)]
    pub behind: Vec<String>,
    /// A program is being installed or removed.
    #[serde(default)]
    pub soft_busy: bool,
    /// What its room has as the picture of the desktop.
    #[serde(default)]
    pub wallpaper: Option<Wallpaper>,
    /// A student asks the administrator to install a program.
    #[serde(default)]
    pub install_waiting: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LessonClaimArgs {
    #[ts(type = "string")]
    pub lesson_id: Uuid,
    #[serde(default)]
    pub owner_name: String,
    #[serde(default)]
    pub force: bool,
    /// Permission of an administrator for `force`: a `TakeoverDoc`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub order: Option<SignedDoc>,
    /// The login window shows only its students.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub class: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LessonIdArgs {
    #[ts(type = "string")]
    pub lesson_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StudentAssignArgs {
    #[ts(type = "string")]
    pub student_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteOpenArgs {
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRunArgs {
    pub launcher_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppCloseArgs {
    pub exe: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundMuteArgs {
    pub on: bool,
}

/// A question for the class (7.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PollStartArgs {
    pub poll_id: Uuid,
    pub question: String,
    pub options: Vec<String>,
    pub duration_s: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollStopArgs {
    pub poll_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PollAnswer {
    pub poll_id: Uuid,
    /// Number of the option, from 0.
    pub option: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    #[default]
    None,
    Shared,
    /// The mouse and the keyboard of the student do nothing.
    Exclusive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputStartArgs {
    pub mode: InputMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Frames of `input.events` (7.8.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum InputEvent {
    /// Place on the screen: 0 to 65535 in both directions.
    Move {
        x: u16,
        y: u16,
    },
    Down {
        b: MouseButton,
    },
    Up {
        b: MouseButton,
    },
    /// 120 is one step up; 0 is only a sign of life.
    Wheel {
        dy: i32,
    },
    /// Virtual key of Windows.
    Key {
        vk: u16,
        down: bool,
    },
    Text {
        s: String,
    },
}

/// The bytes of the file follow in binary frames (7.4.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilesPushArgs {
    pub name: String,
    pub size: u64,
    pub sha256: String,
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilesCollectArgs {
    pub folder: String,
}

/// Frames of `files.collect`; the bytes of the file follow `file`. A stream that ends without
/// `done` has failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ev", content = "data", rename_all = "snake_case")]
pub enum CollectEvent {
    File {
        /// Parts are separated with `/`.
        rel_path: String,
        size: u64,
    },
    Done {
        /// Files that stayed on the computer: links, bad names and what is over the limits.
        skipped: u32,
        /// The first of them, by name. An older computer does not tell them.
        #[serde(default)]
        left: Vec<LeftFile>,
    },
}

/// Why a file stayed on the computer of the student.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum LeftWhy {
    /// It cannot be read now: mostly another program has it open.
    InUse,
    /// It does not fit into the bytes of one collection.
    TooLarge,
    TooMany,
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LeftFile {
    pub name: String,
    #[ts(type = "number")]
    pub size: u64,
    pub why: LeftWhy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LessonRenewData {
    #[ts(type = "number")]
    pub until_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LockSetArgs {
    pub on: bool,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MsgShowArgs {
    pub text: String,
    #[serde(default)]
    pub duration_s: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum PowerAction {
    Shutdown,
    Restart,
    Logoff,
}

impl PowerAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shutdown => "shutdown",
            Self::Restart => "restart",
            Self::Logoff => "logoff",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PowerArgs {
    pub action: PowerAction,
    #[serde(default)]
    pub delay_s: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct MembershipPutArgs {
    pub doc: SignedDoc,
}

/// The organization has another key: everything that the old one has signed is replaced.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrgTransferArgs {
    pub room: SignedDoc,
    /// `None`: the computer still waits for the approval.
    pub membership: Option<SignedDoc>,
    pub policy: Option<SignedDoc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AgentRenameArgs {
    pub pc_name: String,
}

// ---- Phase 2 commands ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct DocArgs {
    pub doc: SignedDoc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SerialData {
    #[ts(type = "number")]
    pub serial: u64,
}

/// `lists.put`; the bytes of the `.fst` file follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ListPutArgs {
    pub name: String,
    #[ts(type = "number")]
    pub size: u64,
    pub sha256: String,
    /// Number of domains.
    #[ts(type = "number")]
    pub count: u64,
}

/// `update.put`; the bytes of the package follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct UpdatePutArgs {
    pub manifest: SignedDoc,
    #[ts(type = "number")]
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct UpdatePutData {
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct PolicyGetData {
    pub doc: Option<SignedDoc>,
}

/// Answer to `roster.get`: no PINs, only the computers need them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterGetData {
    pub serial: u64,
    pub students: Vec<StudentState>,
    /// Class, then computer, then the student who sits there.
    pub seats: BTreeMap<String, BTreeMap<Pk, Uuid>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct RevocationsGetArgs {
    #[ts(type = "number")]
    pub have: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct RevocationsGetData {
    #[ts(type = "number")]
    pub serial: u64,
    /// Present only when it is newer than `have`.
    pub doc: Option<SignedDoc>,
}

/// Exactly one of `layer` and `template_id` is given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct LayerApplyArgs {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<Layer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(type = "string | null")]
    pub template_id: Option<Uuid>,
    /// Makes the time of the rules shorter, never longer: the rest of an exam.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(type = "number | null")]
    pub duration_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LayerApplyData {
    #[ts(type = "number")]
    pub until_ms: i64,
    pub effective: Effective,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TemplateInfo {
    #[ts(type = "string")]
    pub template_id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TemplateListData {
    pub templates: Vec<TemplateInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TemplateIdArgs {
    #[ts(type = "string")]
    pub template_id: Uuid,
}

/// The window in use, as `guard.now` shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ActiveNow {
    pub exe: String,
    pub title: String,
    #[ts(type = "number")]
    pub since_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RecentHost {
    #[ts(type = "number")]
    pub ts_ms: i64,
    pub host: String,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GuardNowData {
    pub active: Option<ActiveNow>,
    pub hosts: Vec<RecentHost>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LogPullArgs {
    #[ts(type = "number")]
    pub after_id: i64,
    pub limit: u32,
}

/// One row of the agent's `events` table (F.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct EventRow {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub ts_ms: i64,
    pub kind: String,
    pub host: Option<String>,
    /// JSON text.
    pub detail: Option<String>,
    pub student_id: Option<String>,
}

/// A page may hold fewer rows than asked; the log ends with an empty page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LogPullData {
    pub events: Vec<EventRow>,
    #[ts(type = "number")]
    pub last_id: i64,
    /// Name of the log and its newest row: a new database, or one from an old disk image,
    /// begins to count again.
    #[serde(default)]
    pub epoch: String,
    #[serde(default)]
    #[ts(type = "number")]
    pub newest_id: i64,
    /// The clock of the computer.
    #[serde(default)]
    #[ts(type = "number")]
    pub now_ms: i64,
}

/// `BlockedEvent::rule` of a program that the lesson closed; `host` is its file.
pub const RULE_APP: &str = "app";
/// The same, but the policy closed it, so no lesson can allow it.
pub const RULE_APP_BASE: &str = "app_base";

/// A refused host or a closed program, sent at the moment it is written to the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BlockedEvent {
    #[ts(type = "number")]
    pub ts_ms: i64,
    pub host: String,
    pub rule: String,
}

/// `level`: `warning`, `critical` or `disk_low`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct OverlayEvent {
    #[ts(type = "number")]
    pub used_mb: u64,
    #[ts(type = "number")]
    pub max_mb: u64,
    pub level: String,
}

/// Frames of `events.sub`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "ev", content = "data", rename_all = "snake_case")]
pub enum AgentEvent {
    Status(Box<StatusData>),
    Blocked(BlockedEvent),
    Overlay(OverlayEvent),
    AccessRequest(AccessRequest),
    PollAnswer(PollAnswer),
    Hand(HandEvent),
}

/// The student has raised or lowered the hand (7.7.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HandEvent {
    pub on: bool,
}

/// A student asks the teacher to open a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AccessRequest {
    pub host: String,
}

// ---- Screen (Phase 4) ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ThumbArgs {
    pub interval_ms: u32,
    pub max_w: u32,
    pub quality: u8,
}

/// Frames of `screen.thumb`; a binary frame with the JPEG follows `frame`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "ev", content = "data", rename_all = "snake_case")]
pub enum ThumbEvent {
    Frame(ThumbFrame),
    Same,
    Nouser,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ThumbFrame {
    pub w: u32,
    pub h: u32,
    #[ts(type = "number")]
    pub ts_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewArgs {
    pub max_w: u32,
    pub fps: u32,
    pub quality: u8,
}

/// Sent by the client of `screen.view`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum ViewCmd {
    Refresh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DemoMode {
    Full,
    Window,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DemoStartArgs {
    pub demo_id: Uuid,
    pub mode: DemoMode,
    pub w: u32,
    pub h: u32,
}

/// Arguments of `demo.frames` and `demo.stop`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DemoArgs {
    pub demo_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AudioStartArgs {
    pub audio_id: Uuid,
    pub sample_rate: u32,
    pub channels: u8,
}

impl AudioStartArgs {
    pub fn check(&self) -> ArgCheck {
        if self.sample_rate != AUDIO_RATE {
            return Err("sample_rate");
        }
        if self.channels != AUDIO_CHANNELS {
            return Err("channels");
        }
        Ok(())
    }
}

/// Arguments of `audio.frames` and `audio.stop`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AudioArgs {
    pub audio_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct RelayStartArgs {
    pub demo_id: Uuid,
    pub targets: Vec<Pk>,
    pub grant: SignedDoc,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RelayStartData {
    pub connected: Vec<Pk>,
    pub failed: Vec<Pk>,
}

/// Arguments of `hello` between two agents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct PeerHelloArgs {
    pub grant: SignedDoc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TilesEv {
    Tiles,
}

/// The JSON frame before the tiles (E.6.2). `cx` and `cy` are -1 without a cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TilesHeader {
    pub ev: TilesEv,
    #[ts(type = "number")]
    pub seq: u64,
    pub w: u32,
    pub h: u32,
    pub full: bool,
    pub n: u32,
    #[ts(type = "number")]
    pub ts_ms: i64,
    pub cx: i32,
    pub cy: i32,
    /// Every tile carries a seal of the teacher, because another computer passes it on.
    #[serde(default)]
    pub sealed: bool,
}

/// Argument limits of E.5. They return the reason used in a `bad_request` reply.
pub type ArgCheck = Result<(), &'static str>;

pub const LOCK_TEXT_MAX: usize = 200;
pub const MSG_TEXT_MAX: usize = 500;
pub const DURATION_MAX_S: u32 = 600;
pub const PC_NAME_MAX: usize = 32;

impl LockSetArgs {
    pub fn check(&self) -> ArgCheck {
        if self.text.chars().count() > LOCK_TEXT_MAX {
            return Err("text is too long");
        }
        Ok(())
    }
}

impl SiteOpenArgs {
    pub fn check(&self) -> ArgCheck {
        let web = ["http://", "https://"].iter().any(|p| {
            self.url
                .strip_prefix(p)
                .is_some_and(|rest| !rest.is_empty())
        });
        if !web
            || self
                .url
                .contains(|c: char| c.is_whitespace() || c.is_control())
        {
            return Err("url");
        }
        if self.url.chars().count() > SITE_URL_MAX {
            return Err("url is too long");
        }
        Ok(())
    }
}

impl InputStartArgs {
    pub fn check(&self) -> ArgCheck {
        if self.mode == InputMode::None {
            return Err("mode");
        }
        Ok(())
    }
}

impl InputEvent {
    pub fn check(&self) -> ArgCheck {
        match self {
            Self::Wheel { dy } => within(dy, -1200..=1200, "dy"),
            Self::Key { vk, .. } => within(vk, 1..=254, "vk"),
            Self::Text { s } => within(&s.chars().count(), 1..=100, "s"),
            _ => Ok(()),
        }
    }
}

impl PollStartArgs {
    pub fn check(&self) -> ArgCheck {
        let text = |text: &str, max: usize, name: &'static str| {
            let blank = text.trim().is_empty();
            within(&text.chars().count(), 1..=max, name).and(if blank { Err(name) } else { Ok(()) })
        };
        text(&self.question, 300, "question")?;
        within(&self.options.len(), 2..=6, "options")?;
        self.options
            .iter()
            .try_for_each(|o| text(o, 100, "option"))?;
        within(&self.duration_s, 10..=DURATION_MAX_S, "duration_s")
    }
}

impl AppCloseArgs {
    pub fn check(&self) -> ArgCheck {
        let exe = self.exe.to_lowercase();
        if valid_exe(&exe) {
            Ok(())
        } else {
            Err("exe")
        }
    }
}

impl FreezeSetArgs {
    pub fn check(&self) -> ArgCheck {
        if self.thaw_boots > THAW_BOOTS_MAX {
            return Err("thaw_boots");
        }
        Ok(())
    }
}

fn within<T: PartialOrd>(
    value: &T,
    limits: std::ops::RangeInclusive<T>,
    name: &'static str,
) -> ArgCheck {
    if limits.contains(value) {
        Ok(())
    } else {
        Err(name)
    }
}

impl ThumbArgs {
    /// What a caller on the internet gets at most (6.4.3).
    pub fn limit_for_net(&mut self) {
        self.interval_ms = self.interval_ms.max(2000);
        self.max_w = self.max_w.min(320);
    }

    pub fn check(&self) -> ArgCheck {
        within(&self.interval_ms, 500..=5000, "interval_ms")?;
        within(&self.max_w, 160..=640, "max_w")?;
        within(&self.quality, 30..=80, "quality")
    }
}

impl ViewArgs {
    /// What a caller on the internet gets at most (6.4.3).
    pub fn limit_for_net(&mut self) {
        self.max_w = self.max_w.min(1280);
        self.fps = self.fps.min(5);
    }

    pub fn check(&self) -> ArgCheck {
        within(&self.max_w, 640..=1920, "max_w")?;
        within(&self.fps, 1..=10, "fps")?;
        within(&self.quality, 30..=85, "quality")
    }
}

impl MsgShowArgs {
    pub fn check(&self) -> ArgCheck {
        if !(1..=MSG_TEXT_MAX).contains(&self.text.chars().count()) {
            return Err("text must be 1-500 characters");
        }
        if self.duration_s > DURATION_MAX_S {
            return Err("duration_s must be 0-600");
        }
        Ok(())
    }
}

impl PowerArgs {
    pub fn check(&self) -> ArgCheck {
        if self.delay_s > DURATION_MAX_S {
            return Err("delay_s must be 0-600");
        }
        Ok(())
    }
}

/// 1–32 characters: Latin letters, digits and dashes.
pub fn valid_pc_name(name: &str) -> bool {
    (1..=PC_NAME_MAX).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

// ---- Discovery (E.2) ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "t")]
#[expect(clippy::large_enum_variant, reason = "one datagram at a time")]
pub enum Discovery {
    #[serde(rename = "linor-probe")]
    Probe(Probe),
    #[serde(rename = "linor-here")]
    Here(Here),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Probe {
    pub v: u32,
    pub nonce: String,
    pub org: String,
}

/// Serials of the documents that the computer keeps; 0: none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Kept {
    #[ts(type = "number")]
    pub policy: u64,
    /// `SignedDoc::short_id` of the policy: two administrators may use the same serial.
    pub policy_id: String,
    #[ts(type = "number")]
    pub roster: u64,
    #[ts(type = "number")]
    pub revocations: u64,
    /// The first few category lists that the policy uses and the computer does not have.
    pub lists_missing: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Here {
    pub v: u32,
    pub nonce: String,
    pub agent_pk: Pk,
    pub lan_port: u16,
    pub state: AgentState,
    #[serde(default)]
    pub room_id: Option<Uuid>,
    pub pc_name: String,
    pub ver: String,
    #[serde(default)]
    pub kept: Kept,
    /// Address that the computer answers from: a copy sent by another device is refused.
    pub ip: IpAddr,
    /// Signature of the computer over everything above.
    #[serde(default)]
    pub sig: String,
    /// The teacher of the lesson that runs there; only shown in the list of the rooms. Not
    /// signed: an application of an earlier version would refuse the whole reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson_of: Option<String>,
    /// A student asks to install a program (12.1). Only a hint, so it is not signed either.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asks_install: bool,
}

impl Here {
    fn signed_bytes(&self) -> Vec<u8> {
        let fields = (
            (self.v, &self.nonce, &self.agent_pk, self.lan_port),
            (self.state, self.room_id, &self.pc_name, &self.ver),
            (&self.kept, self.ip),
        );
        let mut out = b"linor-here\n".to_vec();
        // Text and numbers always become JSON; an empty rest would only fail the check.
        out.extend(serde_json::to_vec(&fields).unwrap_or_default());
        out
    }

    pub fn sign(&mut self, key: &KeyPair) {
        self.sig = key.sign(&self.signed_bytes());
    }

    /// The computer with the key `agent_pk` has made this reply.
    pub fn verify(&self) -> bool {
        verify(&self.agent_pk, &self.signed_bytes(), &self.sig)
    }
}

// ---- Local pipes (E.7) ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "t")]
pub enum HelperMsg {
    #[serde(rename = "ready")]
    Ready { session_id: u32, user: String },
    #[serde(rename = "lock")]
    Lock {
        on: bool,
        #[serde(default)]
        title: String,
        #[serde(default)]
        text: String,
        /// Shown in small letters at the bottom of the lock screen (1.5.8).
        #[serde(default)]
        pc_name: String,
    },
    /// A line for the log of the agent: the helper opens no files.
    #[serde(rename = "log")]
    Log { text: String },
    /// What the student really sees; the helper sends every change.
    #[serde(rename = "lock.state")]
    LockState {
        shown: bool,
        #[serde(default)]
        error: String,
    },
    #[serde(rename = "active_window")]
    ActiveWindow {
        exe: String,
        title: String,
        pid: u32,
        #[ts(type = "number")]
        ts_ms: i64,
    },
    /// Programs that have a window; the helper sends every change.
    #[serde(rename = "programs")]
    Programs { exes: Vec<String> },
    #[serde(rename = "idle")]
    Idle {
        idle: bool,
        #[ts(type = "number")]
        ts_ms: i64,
    },
    /// What the pictures do not show; the helper sends every change.
    #[serde(rename = "unseen")]
    Unseen {
        /// The student was on a desktop of a program and was brought back.
        desktop: bool,
        /// Program that hides its window; empty without one.
        window: String,
        /// The clipboard cannot be emptied.
        clipboard: bool,
    },
    /// The answer is `re`, with a binary frame when it is `ok`.
    #[serde(rename = "cap.thumb")]
    CapThumb { rid: Uuid, max_w: u32, quality: u8 },
    #[serde(rename = "re")]
    Re {
        rid: Uuid,
        ok: bool,
        #[serde(default)]
        msg: String,
        #[serde(default)]
        w: u32,
        #[serde(default)]
        h: u32,
    },
    /// The helper sends frames of E.6 until `cap.view.stop`.
    #[serde(rename = "cap.view.start")]
    CapViewStart(ViewArgs),
    #[serde(rename = "cap.view.refresh")]
    CapViewRefresh,
    #[serde(rename = "cap.view.stop")]
    CapViewStop,
    #[serde(rename = "sound.mute")]
    SoundMute { on: bool },
    #[serde(rename = "clipboard.guard")]
    ClipboardGuard { on: bool },
    /// File name of the program in small letters.
    #[serde(rename = "app.close")]
    AppClose { exe: String },
    #[serde(rename = "input.mode")]
    InputMode { mode: InputMode },
    #[serde(rename = "input.ev")]
    InputEv(InputEvent),
    #[serde(other)]
    Unknown,
}

/// Messages of the browser extension (E.7). All of them come from an untrusted side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum NmhMsg {
    Hello {
        browser: String,
        ext_ver: String,
    },
    Rules {
        version: u32,
        mode: GuardMode,
        #[ts(type = "string[]")]
        block: Vec<Rule>,
        #[ts(type = "string[]")]
        allow: Vec<Rule>,
        lang: String,
        /// The agent understands `tabs`; an older one closes the connection over it.
        #[serde(default)]
        tabs: bool,
    },
    /// The sites of all open tabs, after every change.
    Tabs {
        /// In the tab in front; empty when that is not a site.
        front: String,
        hosts: Vec<String>,
    },
    Page {
        host: String,
        path: String,
        title: String,
        #[ts(type = "number")]
        tab_id: i64,
        #[ts(type = "number")]
        ts_ms: i64,
        active: bool,
    },
    /// The answer is `re`: `ok` when a teacher got it.
    RequestAccess {
        #[ts(type = "string")]
        rid: Uuid,
        host: String,
    },
    Check {
        rid: Uuid,
        host: String,
        path: String,
    },
    Re {
        rid: Uuid,
        ok: bool,
        action: Action,
        reason: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TrayState {
    Normal,
    Lesson,
    Viewing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct UiConfig {
    pub lang: String,
    pub pc_name: String,
    pub pc_code: String,
    pub pc_code_long: String,
    pub state: AgentState,
    /// How long the sites and programs are kept; 0: they are not written down.
    #[serde(default)]
    pub log_days: u16,
    /// Programs are installed only with the permission of the administrator, so the menu has a
    /// way to ask for it.
    #[serde(default)]
    pub installs: bool,
}

/// A student in the login window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LoginStudent {
    #[ts(type = "string")]
    pub id: Uuid,
    pub name: String,
    pub class: String,
}

/// The student who works now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StudentState {
    #[ts(type = "string")]
    pub id: Uuid,
    pub name: String,
    pub class: String,
}

/// One more place of works: a student who has left, or the common folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct WorksOf {
    pub student: Option<Uuid>,
    /// Folder of these files in the answer.
    pub dir: String,
}

/// Nobody can see or do it there: `msg` of `not_found`.
pub const NO_UI: &str = "student UI is not running";
pub const NO_USER: &str = "nobody is logged on";
/// The program of the policy is not on this computer.
pub const NO_PROGRAM: &str = "no such program";
/// The student sees only the lock: `msg` of `conflict`.
pub const LOCKED: &str = "the screen is locked";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "t")]
pub enum UiMsg {
    #[serde(rename = "ready")]
    Ready { session_id: u32 },
    #[serde(rename = "config")]
    Config(UiConfig),
    /// `teacher`: whose lesson it is; empty without one.
    #[serde(rename = "tray")]
    Tray {
        state: TrayState,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        #[ts(as = "Option<String>", optional)]
        teacher: String,
    },
    #[serde(rename = "msg")]
    Msg { text: String, duration_s: u32 },
    /// Texts `notice.<code>`; `seconds` in `params` is a countdown.
    #[serde(rename = "notice")]
    Notice {
        code: String,
        #[serde(default)]
        params: BTreeMap<String, String>,
    },
    /// Frames of E.6 follow until `demo.stop`.
    #[serde(rename = "demo.start")]
    DemoStart { mode: DemoMode, w: u32, h: u32 },
    #[serde(rename = "demo.stop")]
    DemoStop,
    #[serde(rename = "audio.start")]
    AudioStart { sample_rate: u32, channels: u8 },
    /// A binary frame with one Opus packet follows.
    #[serde(rename = "audio.chunk")]
    AudioChunk,
    #[serde(rename = "audio.stop")]
    AudioStop,
    /// Opens the login window (7.3.3).
    #[serde(rename = "login.show")]
    LoginShow {
        classes: Vec<String>,
        students: Vec<LoginStudent>,
    },
    /// The answer is `re`; `msg` is `need_pin`, `wrong_pin` or `locked`.
    #[serde(rename = "login.try")]
    LoginTry {
        rid: Uuid,
        student_id: Uuid,
        pin: String,
    },
    /// Asks "is it you?" (7.3.4).
    #[serde(rename = "login.assign")]
    LoginAssign { student_id: Uuid, name: String },
    /// `false`: it is somebody else, or the student leaves.
    #[serde(rename = "login.confirm")]
    LoginConfirm { ok: bool },
    /// Closes the login window and the question; `login.show` or `login.assign` may follow.
    #[serde(rename = "login.state")]
    LoginState { student: Option<StudentState> },
    /// Begins a file in the folder of the student (7.4.3); the answer is `re`.
    #[serde(rename = "file.save")]
    FileSave {
        rid: Uuid,
        folder: String,
        name: String,
        #[ts(type = "number")]
        size: u64,
        sha256: String,
    },
    /// One binary frame follows.
    #[serde(rename = "file.chunk")]
    FileChunk { rid: Uuid },
    /// `commit`: the bytes are right. The answer is `re`.
    #[serde(rename = "file.end")]
    FileEnd { rid: Uuid, commit: bool },
    /// The answers are `file.data` for every file and then `re`.
    #[serde(rename = "file.collect")]
    FileCollect {
        rid: Uuid,
        folder: String,
        /// Looked into after the folder of the present student.
        #[serde(default)]
        more: Vec<WorksOf>,
    },
    /// Bytes follow in `file.chunk` until there are `size` of them.
    #[serde(rename = "file.data")]
    FileData {
        rid: Uuid,
        rel_path: String,
        #[ts(type = "number")]
        size: u64,
    },
    /// A file that stays here, told before the `re` of the collection.
    #[serde(rename = "file.left")]
    FileLeft { rid: Uuid, file: LeftFile },
    /// The agent has passed on one `file.data` or `file.chunk`; the next may come. Without it
    /// the bytes would keep the other messages waiting.
    #[serde(rename = "file.next")]
    FileNext { rid: Uuid },
    /// A line for the log of the agent: this program has no file of its own.
    #[serde(rename = "log")]
    Log { text: String },
    /// An address for the default browser. The answer is `re`.
    #[serde(rename = "open")]
    Open { rid: Uuid, url: String },
    /// Opens the question; `duration_s` is what is left (7.6.1).
    #[serde(rename = "poll.show")]
    PollShow(PollStartArgs),
    #[serde(rename = "poll.stop")]
    PollStop { poll_id: Uuid },
    #[serde(rename = "poll.answer")]
    PollAnswer(PollAnswer),
    /// Goes both ways: a wish of the student, and what holds now.
    #[serde(rename = "hand")]
    Hand { on: bool },
    /// The settings of the desktop have changed. `path`: the picture of the room; empty: the
    /// student has the own one again. `locked`: the student may not choose another.
    #[serde(rename = "desktop")]
    Desktop {
        path: String,
        style: WallpaperStyle,
        locked: bool,
    },
    /// The student wants to install this file. The bytes go in `file.chunk`, one for every
    /// `file.next`; the answer is `re`, with seconds in `count` when it is too early.
    #[serde(rename = "install.ask")]
    InstallAsk {
        rid: Uuid,
        name: String,
        #[ts(type = "number")]
        size: u64,
    },
    #[serde(rename = "install.state")]
    InstallState(InstallState),
    /// The answer is `re`; `count` tells how many attempts are left.
    #[serde(rename = "install.code")]
    InstallCode { rid: Uuid, code: String },
    #[serde(rename = "install.cancel")]
    InstallCancel,
    /// A program of the policy. The answer is `re`; `msg` may be `NO_PROGRAM`.
    #[serde(rename = "run")]
    Run {
        rid: Uuid,
        path: String,
        args: String,
    },
    #[serde(rename = "re")]
    Re {
        rid: Uuid,
        ok: bool,
        #[serde(default)]
        msg: String,
        /// Files of `file.collect`: sent and left out.
        #[serde(default)]
        count: u32,
        #[serde(default)]
        skipped: u32,
    },
    #[serde(other)]
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn busy_error_shape() {
        let raw = json!({"id": Uuid::nil(), "ok": false,
            "err": {"code": "busy", "msg": "x", "owner_name": "A", "until_ms": 5}});
        let r: Response = serde_json::from_value(raw.clone()).unwrap();
        let err = r.err.clone().unwrap();
        assert_eq!(err.code, ErrCode::Busy);
        assert_eq!(err.extra["owner_name"], "A");
        assert_eq!(serde_json::to_value(r).unwrap(), raw);
    }

    #[test]
    fn unknown_error_code_reads_as_internal() {
        let e: ErrBody = serde_json::from_value(json!({"code": "new", "msg": ""})).unwrap();
        assert_eq!(e.code, ErrCode::Internal);
    }

    #[test]
    fn discovery_and_pipe_tags() {
        let p = Discovery::Probe(Probe {
            v: 1,
            nonce: "00".into(),
            org: "11".into(),
        });
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v, json!({"t":"linor-probe","v":1,"nonce":"00","org":"11"}));
        let m: UiMsg = serde_json::from_value(json!({"t":"later","x":1})).unwrap();
        assert_eq!(m, UiMsg::Unknown);
        let v = serde_json::to_value(UiMsg::Tray {
            state: TrayState::Lesson,
            teacher: String::new(),
        });
        assert_eq!(v.unwrap(), json!({"t":"tray","state":"lesson"}));
    }

    #[test]
    fn screen_shapes() {
        let frame = ThumbEvent::Frame(ThumbFrame {
            w: 1,
            h: 2,
            ts_ms: 3,
        });
        let v = serde_json::to_value(frame).unwrap();
        assert_eq!(
            v,
            json!({"ev": "frame", "data": {"w": 1, "h": 2, "ts_ms": 3}})
        );
        let v = serde_json::to_value(ThumbEvent::Same).unwrap();
        assert_eq!(v, json!({"ev": "same"}));
        let v = serde_json::to_value(ViewCmd::Refresh).unwrap();
        assert_eq!(v, json!({"cmd": "refresh"}));
        let view = ViewArgs {
            max_w: 960,
            fps: 5,
            quality: 50,
        };
        assert!(view.check().is_ok());
        let v = serde_json::to_value(HelperMsg::CapViewStart(view)).unwrap();
        assert_eq!(
            v,
            json!({"t": "cap.view.start", "max_w": 960, "fps": 5, "quality": 50})
        );
        let thumb = |interval_ms, max_w, quality| {
            ThumbArgs {
                interval_ms,
                max_w,
                quality,
            }
            .check()
        };
        assert!(thumb(500, 640, 30).is_ok());
        assert_eq!(thumb(499, 320, 60), Err("interval_ms"));
        assert_eq!(thumb(500, 641, 60), Err("max_w"));
        assert_eq!(thumb(500, 320, 81), Err("quality"));
    }

    #[test]
    fn sites_and_programs() {
        let site = |url: &str| SiteOpenArgs { url: url.into() }.check().is_ok();
        assert!(site("https://a.uz/x?y=1") && site("http://a.uz"));
        assert!(site(&format!("https://{}", "a".repeat(1992))));
        assert!(!site(&format!("https://{}", "a".repeat(1993))));
        for bad in [
            "",
            "a.uz",
            "https://",
            "file:///C:/a",
            "calc.exe",
            "https://a b",
            "javascript:1",
        ] {
            assert!(!site(bad), "{bad}");
        }
        let exe = |exe: &str| AppCloseArgs { exe: exe.into() }.check().is_ok();
        assert!(exe("WINWORD.EXE") && exe("unity hub.exe"));
        for bad in ["", "a", "con.exe", r"C:\a.exe", "../a.exe"] {
            assert!(!exe(bad), "{bad}");
        }
    }

    #[test]
    fn input_events() {
        let read = |v: serde_json::Value| serde_json::from_value::<InputEvent>(v);
        let good = |v| read(v).is_ok_and(|e| e.check().is_ok());
        for event in [
            json!({"k": "move", "x": 0, "y": 65535}),
            json!({"k": "down", "b": "left"}),
            json!({"k": "up", "b": "middle"}),
            json!({"k": "wheel", "dy": -120}),
            json!({"k": "key", "vk": 65, "down": true}),
            json!({"k": "text", "s": "ў"}),
        ] {
            let mut msg = event.clone();
            msg["t"] = json!("input.ev");
            let ev = HelperMsg::InputEv(read(event.clone()).unwrap());
            assert_eq!(serde_json::to_value(&ev).unwrap(), msg);
            assert_eq!(serde_json::from_value::<HelperMsg>(msg).unwrap(), ev);
            assert!(good(event));
        }
        for bad in [
            json!({"k": "move", "x": -1, "y": 0}),
            json!({"k": "move", "x": 0, "y": 65536}),
            json!({"k": "down", "b": "x"}),
            json!({"k": "wheel", "dy": 1201}),
            json!({"k": "key", "vk": 0, "down": true}),
            json!({"k": "key", "vk": 255, "down": true}),
            json!({"k": "text", "s": ""}),
            json!({"k": "other"}),
        ] {
            assert!(!good(bad.clone()), "{bad}");
        }
        let mode = |mode| InputStartArgs { mode }.check().is_ok();
        assert!(mode(InputMode::Shared) && !mode(InputMode::None));
    }

    #[test]
    fn questions() {
        let poll = |question: usize, options: &[usize], duration_s| {
            let args = PollStartArgs {
                poll_id: Uuid::nil(),
                question: "ў".repeat(question),
                options: options.iter().map(|n| "ў".repeat(*n)).collect(),
                duration_s,
            };
            args.check().is_ok()
        };
        assert!(poll(1, &[1, 1], 10) && poll(300, &[100; 6], 600));
        assert!(!poll(0, &[1, 1], 10) && !poll(301, &[1, 1], 10));
        assert!(!poll(1, &[1], 10) && !poll(1, &[1; 7], 10));
        assert!(!poll(1, &[1, 0], 10) && !poll(1, &[1, 101], 10));
        assert!(!poll(1, &[1, 1], 9) && !poll(1, &[1, 1], 601));
    }

    #[test]
    fn argument_limits() {
        assert!(valid_pc_name("PC-01"));
        for bad in ["", "PC 1", "PC_1", "Компьютер", &"a".repeat(33)] {
            assert!(!valid_pc_name(bad), "{bad}");
        }
        let msg = |n: usize, d| MsgShowArgs {
            text: "ў".repeat(n),
            duration_s: d,
        };
        assert!(msg(500, 600).check().is_ok());
        assert!(msg(501, 0).check().is_err());
        assert!(msg(0, 0).check().is_err());
        assert!(msg(1, 601).check().is_err());
    }
}
