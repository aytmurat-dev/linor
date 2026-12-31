//! Base policy of a room (F.1).

use super::rule::Rule;
use super::{ensure, valid_category, valid_exe, InvalidField};
use crate::consts::{
    DEFAULT_LANG, MAX_LAUNCHERS, MAX_UPSTREAMS, OVERLAY_MAX_MB, OVERLAY_MIN_MB, POLICY_MAX_RULES,
};
use crate::doc::SignedDoc;
use crate::lock_screen::parse_color;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::IpAddr;
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BasePolicy {
    #[ts(type = "number")]
    pub serial: u64,
    #[ts(type = "string")]
    pub room_id: Uuid,
    #[ts(type = "number")]
    pub issued_ms: i64,
    /// SHA-256 of the category lists by name: any teacher may carry these files.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lists: BTreeMap<String, String>,
    /// `POLICY_FORMAT` that a computer needs to follow every field; 0 in the first versions.
    #[serde(default)]
    pub format: u32,
    #[serde(flatten)]
    pub settings: PolicySettings,
}

/// Goes up by one with every new value or field that a version before must not pass over in
/// silence. Such a version answers `unsupported` and keeps the policy it has.
pub const POLICY_FORMAT: u32 = 2;

/// The least `POLICY_FORMAT` for these settings, so that a computer with an earlier version keeps
/// taking the policies that it understands.
pub fn needed_format(settings: &PolicySettings) -> u32 {
    if settings.windows == WindowsPolicy::default() {
        1
    } else {
        2
    }
}

/// A policy of a later version.
pub fn is_newer_policy(doc: &SignedDoc) -> bool {
    #[derive(Deserialize)]
    struct Head {
        #[serde(default)]
        format: u32,
    }
    doc.payload::<Head>()
        .is_ok_and(|head| head.format > POLICY_FORMAT)
}

/// Everything an administrator edits: the policy without serial, room and time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct PolicySettings {
    pub lang: String,
    pub guard: GuardPolicy,
    pub lesson: LessonPolicy,
    pub logs: LogsPolicy,
    pub freeze: FreezePolicy,
    pub browser: BrowserPolicy,
    pub apps: AppsPolicy,
    pub login: LoginPolicy,
    pub windows: WindowsPolicy,
    pub lock: LockPolicy,
}

impl Default for PolicySettings {
    fn default() -> Self {
        Self {
            lang: DEFAULT_LANG.into(),
            guard: GuardPolicy::default(),
            lesson: LessonPolicy::default(),
            logs: LogsPolicy::default(),
            freeze: FreezePolicy::default(),
            browser: BrowserPolicy::default(),
            apps: AppsPolicy::default(),
            login: LoginPolicy::default(),
            windows: WindowsPolicy::default(),
            lock: LockPolicy::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum GuardMode {
    #[default]
    Blocklist,
    Allowlist,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum YoutubeMode {
    #[default]
    Off,
    Moderate,
    Strict,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum FailMode {
    #[default]
    Closed,
    Open,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum CategoryLevel {
    #[default]
    Off,
    Block,
    Hard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct GuardPolicy {
    pub mode: GuardMode,
    #[ts(type = "Array<string>")]
    pub block: Vec<Rule>,
    #[ts(type = "Array<string>")]
    pub hard: Vec<Rule>,
    #[ts(type = "Array<string>")]
    pub allow: Vec<Rule>,
    pub safe_search: bool,
    pub youtube: YoutubeMode,
    pub upstream: Vec<String>,
    pub fail_mode: FailMode,
    pub categories: BTreeMap<String, CategoryLevel>,
}

impl Default for GuardPolicy {
    fn default() -> Self {
        Self {
            mode: GuardMode::default(),
            block: Vec::new(),
            hard: Vec::new(),
            allow: Vec::new(),
            safe_search: true,
            youtube: YoutubeMode::default(),
            upstream: Vec::new(),
            fail_mode: FailMode::default(),
            categories: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum MayAllow {
    #[default]
    Soft,
    None,
}

/// What a teacher may change during a lesson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct LessonPolicy {
    pub may_allow: MayAllow,
    pub may_allowlist: bool,
    pub may_open_categories: Vec<String>,
    pub may_dev_mode: bool,
}

impl Default for LessonPolicy {
    fn default() -> Self {
        Self {
            may_allow: MayAllow::default(),
            may_allowlist: true,
            may_open_categories: Vec::new(),
            may_dev_mode: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct LogsPolicy {
    pub sites: bool,
    pub apps: bool,
    pub titles: bool,
    pub retention_days: u16,
}

impl Default for LogsPolicy {
    fn default() -> Self {
        Self {
            sites: true,
            apps: true,
            titles: true,
            retention_days: 30,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum OverlayType {
    #[default]
    Disk,
    Ram,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct FreezePolicy {
    pub overlay_type: OverlayType,
    /// 0 means automatic.
    pub overlay_mb: u32,
    pub warn_pct: u8,
    pub crit_pct: u8,
    pub maintenance: Maintenance,
}

impl Default for FreezePolicy {
    fn default() -> Self {
        Self {
            overlay_type: OverlayType::default(),
            overlay_mb: 0,
            warn_pct: 70,
            crit_pct: 90,
            maintenance: Maintenance::default(),
        }
    }
}

/// Weekly maintenance window, local time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Maintenance {
    pub enabled: bool,
    /// 1 (Monday) to 7 (Sunday).
    pub weekday: u8,
    pub hour: u8,
}

impl Default for Maintenance {
    fn default() -> Self {
        Self {
            enabled: false,
            weekday: 6,
            hour: 22,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct BrowserPolicy {
    pub force_extension: bool,
    pub incognito: bool,
    pub devtools: bool,
}

impl Default for BrowserPolicy {
    fn default() -> Self {
        Self {
            force_extension: true,
            incognito: false,
            devtools: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ApplockerMode {
    #[default]
    Off,
    Audit,
    Enforce,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct AppsPolicy {
    pub applocker: ApplockerMode,
    pub allow_paths: Vec<String>,
    pub deny_exe: Vec<String>,
    pub launchers: Vec<Launcher>,
}

/// A program that a teacher may start remotely.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Launcher {
    #[ts(type = "string")]
    pub id: Uuid,
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub args: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum LoginMode {
    #[default]
    Off,
    Seat,
    Pin,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct LoginPolicy {
    pub mode: LoginMode,
    /// 0 means off.
    pub auto_logout_min: u16,
}

/// Restrictions of Windows itself, for students who are ordinary users (11.1). Since format 2.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct WindowsPolicy {
    /// The wallpaper and the theme.
    pub wallpaper_locked: bool,
    /// Only `SETTINGS_PAGES` of the Settings application.
    pub settings_limited: bool,
    pub password_locked: bool,
    pub store_off: bool,
    /// No question for the password of an administrator; students ask through Linor (12).
    pub installs_locked: bool,
}

/// What a student sees on a locked screen under the large lock (1.5.8). An earlier version shows
/// its own yellow one, so no new format is needed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct LockPolicy {
    /// `#RRGGBB`.
    pub color: String,
    /// So many percent of the desktop shine through the colour.
    pub transparency: u8,
    /// JPEG in base64, in place of the colour; empty when there is none.
    pub picture: String,
}

impl Default for LockPolicy {
    fn default() -> Self {
        Self {
            color: "#FFC21A".into(),
            transparency: 0,
            picture: String::new(),
        }
    }
}

/// `C:\...` without wildcards, forward slashes and steps out of the directory.
fn full_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.chars().count() <= 260
        && bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && &bytes[1..3] == b":\\"
        && !path[3..].contains([':', '*', '?', '/', '"', '<', '>', '|'])
        && !path.chars().any(char::is_control)
        && !path.split('\\').any(|part| matches!(part, "." | ".."))
}

/// A student can write there, so AppLocker would allow everything (V02S-08).
fn everybody_writes(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    path.len() == 3
        || path == r"c:\programdata\"
        || path.starts_with(r"c:\users\")
        || path.starts_with(r"c:\linordata\")
}

impl BasePolicy {
    pub fn validate(&self) -> Result<(), InvalidField> {
        self.settings.validate()
    }
}

impl PolicySettings {
    /// Checks the rules and value ranges of F.1 and names the first field that breaks one.
    pub fn validate(&self) -> Result<(), InvalidField> {
        let guard = &self.guard;
        ensure(guard.block.len() <= POLICY_MAX_RULES, "guard.block")?;
        ensure(guard.hard.len() <= POLICY_MAX_RULES, "guard.hard")?;
        ensure(
            guard.allow.len() <= POLICY_MAX_RULES && !guard.allow.iter().any(Rule::is_path),
            "guard.allow",
        )?;
        ensure(
            guard.categories.keys().all(|name| valid_category(name)),
            "guard.categories",
        )?;
        ensure(
            self.lesson
                .may_open_categories
                .iter()
                .all(|name| valid_category(name)),
            "lesson.may_open_categories",
        )?;
        ensure(
            self.apps.deny_exe.iter().all(|name| valid_exe(name)),
            "apps.deny_exe",
        )?;
        ensure(
            self.apps
                .allow_paths
                .iter()
                .all(|path| full_path(path) && path.ends_with('\\') && !everybody_writes(path)),
            "apps.allow_paths",
        )?;
        ensure(
            guard.upstream.len() <= MAX_UPSTREAMS
                && guard.upstream.iter().all(|ip| ip.parse::<IpAddr>().is_ok()),
            "guard.upstream",
        )?;
        let freeze = &self.freeze;
        ensure(
            freeze.warn_pct >= 1 && freeze.warn_pct < freeze.crit_pct,
            "freeze.warn_pct",
        )?;
        ensure(freeze.crit_pct <= 99, "freeze.crit_pct")?;
        ensure(
            freeze.overlay_mb == 0
                || (OVERLAY_MIN_MB..=OVERLAY_MAX_MB).contains(&freeze.overlay_mb),
            "freeze.overlay_mb",
        )?;
        ensure(
            self.apps.launchers.len() <= MAX_LAUNCHERS
                && self.apps.launchers.iter().all(|l| {
                    (1..=40).contains(&l.name.chars().count())
                        && full_path(&l.path)
                        && l.path.to_ascii_lowercase().ends_with(".exe")
                }),
            "apps.launchers",
        )?;
        ensure(
            (1..=365).contains(&self.logs.retention_days),
            "logs.retention_days",
        )?;
        ensure(
            (1..=7).contains(&freeze.maintenance.weekday) && freeze.maintenance.hour <= 23,
            "freeze.maintenance",
        )?;
        ensure(self.login.auto_logout_min <= 240, "login.auto_logout_min")?;
        ensure(parse_color(&self.lock.color).is_some(), "lock.color")?;
        ensure(self.lock.transparency_ok(), "lock.transparency")?;
        ensure(self.lock.picture_ok(), "lock.picture")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn parse(mut value: Value) -> Result<BasePolicy, serde_json::Error> {
        value["serial"] = json!(1);
        value["room_id"] = json!(Uuid::nil());
        value["issued_ms"] = json!(5);
        serde_json::from_value(value)
    }

    #[test]
    fn defaults_follow_the_table() {
        let policy = parse(json!({})).unwrap();
        assert_eq!(policy.settings, PolicySettings::default());
        assert_eq!(policy.validate(), Ok(()));
        assert_eq!(
            serde_json::to_value(&policy.settings).unwrap(),
            json!({
                "lang": "uz-Latn",
                "guard": {
                    "mode": "blocklist", "block": [], "hard": [], "allow": [],
                    "safe_search": true, "youtube": "off", "upstream": [],
                    "fail_mode": "closed", "categories": {}
                },
                "lesson": {
                    "may_allow": "soft", "may_allowlist": true,
                    "may_open_categories": [], "may_dev_mode": true
                },
                "logs": {"sites": true, "apps": true, "titles": true, "retention_days": 30},
                "freeze": {
                    "overlay_type": "disk", "overlay_mb": 0, "warn_pct": 70, "crit_pct": 90,
                    "maintenance": {"enabled": false, "weekday": 6, "hour": 22}
                },
                "browser": {"force_extension": true, "incognito": false, "devtools": false},
                "apps": {"applocker": "off", "allow_paths": [], "deny_exe": [], "launchers": []},
                "login": {"mode": "off", "auto_logout_min": 0},
                "windows": {
                    "wallpaper_locked": false, "settings_limited": false,
                    "password_locked": false, "store_off": false, "installs_locked": false
                },
                "lock": {"color": "#FFC21A", "transparency": 0, "picture": ""}
            })
        );
    }

    #[test]
    fn only_restrictions_need_the_second_format() {
        let mut settings = PolicySettings::default();
        assert_eq!(needed_format(&settings), 1);
        settings.windows.store_off = true;
        assert_eq!(needed_format(&settings), POLICY_FORMAT);
    }

    #[test]
    fn one_given_field_keeps_the_other_defaults() {
        let policy = parse(json!({"guard": {"block": ["example.com"]}, "future": 1})).unwrap();
        assert_eq!(policy.settings.guard.block.len(), 1);
        assert!(policy.settings.guard.safe_search);
        assert!(serde_json::from_value::<BasePolicy>(json!({"serial": 1})).is_err());
        assert!(parse(json!({"guard": {"block": ["Example.com"]}})).is_err());
    }

    #[test]
    fn validation_names_the_field() {
        let many = |n: usize| (0..n).map(|i| format!("d{i}.com")).collect::<Vec<_>>();
        let launcher = |name: &str, path: &str| json!({"apps": {"launchers": [{"id": Uuid::nil(), "name": name, "path": path}]}});
        let ok = [
            json!({"guard": {"block": many(5000), "hard": ["youtube.com/shorts"]}}),
            json!({"guard": {"categories": {"games_1": "hard"}, "upstream": ["1.1.1.1", "2606:4700::1111"]}}),
            json!({"apps": {"deny_exe": ["opera-1.exe"], "allow_paths": ["C:\\Dasturlar\\", "D:\\Darslar\\"]}}),
            launcher("Paint", "C:\\Windows\\System32\\mspaint.EXE"),
            json!({"lock": {"color": "#2438c4", "transparency": 80}}),
            json!({"lock": {"picture": "/9j/wAALCAAKAAoBAREA"}}),
        ];
        for value in ok {
            assert_eq!(parse(value.clone()).unwrap().validate(), Ok(()), "{value}");
        }
        let bad = [
            (json!({"guard": {"block": many(5001)}}), "guard.block"),
            (json!({"guard": {"hard": many(5001)}}), "guard.hard"),
            (json!({"guard": {"allow": many(5001)}}), "guard.allow"),
            (json!({"guard": {"allow": ["a.com/b"]}}), "guard.allow"),
            (
                json!({"guard": {"categories": {"Games": "block"}}}),
                "guard.categories",
            ),
            (
                json!({"lesson": {"may_open_categories": [""]}}),
                "lesson.may_open_categories",
            ),
            (
                json!({"apps": {"deny_exe": ["Opera.exe"]}}),
                "apps.deny_exe",
            ),
            (json!({"apps": {"deny_exe": [".exe"]}}), "apps.deny_exe"),
            (json!({"apps": {"deny_exe": ["svchost"]}}), "apps.deny_exe"),
            (
                json!({"apps": {"deny_exe": ["bin/a.exe"]}}),
                "apps.deny_exe",
            ),
            (
                json!({"apps": {"allow_paths": ["D:\\"]}}),
                "apps.allow_paths",
            ),
            (
                json!({"apps": {"allow_paths": ["C:\\Users\\Student\\"]}}),
                "apps.allow_paths",
            ),
            (
                json!({"apps": {"allow_paths": ["C:\\Dasturlar"]}}),
                "apps.allow_paths",
            ),
            (
                json!({"apps": {"allow_paths": ["C:\\a*\\"]}}),
                "apps.allow_paths",
            ),
            (
                json!({"apps": {"allow_paths": ["C:\\a\\..\\"]}}),
                "apps.allow_paths",
            ),
            (
                json!({"apps": {"allow_paths": ["\\\\server\\x\\"]}}),
                "apps.allow_paths",
            ),
            (
                json!({"apps": {"allow_paths": [format!("C:\\{}\\", "a".repeat(257))]}}),
                "apps.allow_paths",
            ),
            (json!({"guard": {"upstream": ["1.1.1"]}}), "guard.upstream"),
            (
                json!({"guard": {"upstream": ["1.1.1.1", "1.1.1.2", "1.1.1.3", "1.1.1.4", "1.1.1.5"]}}),
                "guard.upstream",
            ),
            (json!({"freeze": {"warn_pct": 90}}), "freeze.warn_pct"),
            (json!({"freeze": {"warn_pct": 0}}), "freeze.warn_pct"),
            (json!({"freeze": {"crit_pct": 100}}), "freeze.crit_pct"),
            (launcher("", "C:\\a.exe"), "apps.launchers"),
            (launcher(&"n".repeat(41), "C:\\a.exe"), "apps.launchers"),
            (launcher("a", "a.exe"), "apps.launchers"),
            (launcher("a", "C:\\a.cmd"), "apps.launchers"),
            (
                json!({"logs": {"retention_days": 0}}),
                "logs.retention_days",
            ),
            (
                json!({"logs": {"retention_days": 366}}),
                "logs.retention_days",
            ),
            (
                json!({"freeze": {"maintenance": {"weekday": 0}}}),
                "freeze.maintenance",
            ),
            (
                json!({"login": {"auto_logout_min": 241}}),
                "login.auto_logout_min",
            ),
            (json!({"lock": {"color": "yellow"}}), "lock.color"),
            (json!({"lock": {"transparency": 81}}), "lock.transparency"),
            (json!({"lock": {"picture": "bm8="}}), "lock.picture"),
            (json!({"lock": {"picture": "?"}}), "lock.picture"),
        ];
        for (value, field) in bad {
            assert_eq!(parse(value).unwrap().validate(), Err(InvalidField(field)));
        }
    }
}
