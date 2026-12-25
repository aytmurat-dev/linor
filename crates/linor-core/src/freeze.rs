//! Freezing (UWF): the state read from Windows, the commands and the decisions (3.4–3.8).
//! Everything here is pure, so it is tested without UWF.

use crate::consts::DISK_LOW_MB;
use crate::policy::base::{FreezePolicy, OverlayType};
use crate::proto::FreezeState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UwfStatus {
    pub feature_enabled: bool,
    pub current_enabled: bool,
    pub next_enabled: bool,
    /// Protection of C:.
    pub volume_current: bool,
    pub volume_next: bool,
    pub overlay_type: OverlayType,
    pub max_mb: u64,
    pub used_mb: u64,
    /// This session installs the updates of Windows.
    pub servicing: bool,
}

impl UwfStatus {
    /// The Windows feature is off.
    pub fn off() -> Self {
        Self {
            feature_enabled: false,
            current_enabled: false,
            next_enabled: false,
            volume_current: false,
            volume_next: false,
            overlay_type: OverlayType::Disk,
            max_mb: 0,
            used_mb: 0,
            servicing: false,
        }
    }

    fn state(&self, frozen: bool) -> FreezeState {
        match (self.feature_enabled, frozen) {
            (false, _) => FreezeState::Unavailable,
            (true, true) => FreezeState::Frozen,
            (true, false) => FreezeState::Thawed,
        }
    }

    pub fn current(&self) -> FreezeState {
        self.state(self.current_enabled && self.volume_current)
    }

    pub fn next(&self) -> FreezeState {
        self.state(self.next_enabled && self.volume_next)
    }
}

/// Answer of the script in `linor-win::uwf`: instances of the `UWF_*` classes.
#[derive(Debug, Deserialize)]
pub struct UwfRaw {
    filter: Option<RawFilter>,
    #[serde(default)]
    volumes: Vec<RawVolume>,
    overlay: Option<RawOverlay>,
    #[serde(default)]
    configs: Vec<RawConfig>,
    #[serde(default)]
    servicing: Vec<RawServicing>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawFilter {
    current_enabled: bool,
    next_enabled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawVolume {
    current_session: bool,
    drive_letter: Option<String>,
    protected: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawOverlay {
    overlay_consumption: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawConfig {
    current_session: bool,
    /// 0: RAM, 1: disk.
    r#type: u32,
    maximum_size: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawServicing {
    current_session: bool,
    servicing_enabled: bool,
}

impl From<UwfRaw> for UwfStatus {
    fn from(raw: UwfRaw) -> Self {
        let Some(filter) = raw.filter else {
            return Self::off();
        };
        let protected = |current: bool| {
            raw.volumes.iter().any(|v| {
                let letter = v.drive_letter.as_deref().unwrap_or_default();
                v.current_session == current && letter.eq_ignore_ascii_case("C:") && v.protected
            })
        };
        let config = raw.configs.iter().find(|c| c.current_session);
        let ram = config.is_some_and(|c| c.r#type == 0);
        Self {
            feature_enabled: true,
            current_enabled: filter.current_enabled,
            next_enabled: filter.next_enabled,
            volume_current: protected(true),
            volume_next: protected(false),
            overlay_type: if ram {
                OverlayType::Ram
            } else {
                OverlayType::Disk
            },
            max_mb: config.map_or(0, |c| c.maximum_size),
            used_mb: raw.overlay.map_or(0, |o| o.overlay_consumption),
            servicing: raw
                .servicing
                .iter()
                .any(|s| s.current_session && s.servicing_enabled),
        }
    }
}

/// One change made with `uwfmgr.exe`. Everything except `RegistryCommit` works from the next
/// start of Windows on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UwfCmd {
    FilterEnable,
    FilterDisable,
    ProtectVolume,
    FileExclusion(String),
    RegistryExclusion(String),
    Overlay { kind: OverlayType, size_mb: u64 },
    Thresholds { warn_mb: u64, crit_mb: u64 },
    ServicingEnable,
    RegistryCommit { key: String, value: String },
}

impl UwfCmd {
    /// Arguments of every start of `uwfmgr.exe`, in this order.
    pub fn args(&self) -> Vec<Vec<String>> {
        let line = |args: &[&str]| args.iter().map(|a| (*a).to_owned()).collect();
        match self {
            Self::FilterEnable => vec![line(&["filter", "enable"])],
            Self::FilterDisable => vec![line(&["filter", "disable"])],
            Self::ProtectVolume => vec![line(&["volume", "protect", "C:"])],
            Self::FileExclusion(path) => vec![line(&["file", "add-exclusion", path])],
            Self::RegistryExclusion(key) => vec![line(&["registry", "add-exclusion", key])],
            Self::Overlay { kind, size_mb } => {
                let kind = match kind {
                    OverlayType::Disk => "Disk",
                    OverlayType::Ram => "RAM",
                };
                vec![
                    line(&["overlay", "set-type", kind]),
                    line(&["overlay", "set-size", &size_mb.to_string()]),
                ]
            }
            Self::Thresholds { warn_mb, crit_mb } => vec![
                line(&["overlay", "set-criticalthreshold", &crit_mb.to_string()]),
                line(&["overlay", "set-warningthreshold", &warn_mb.to_string()]),
            ],
            Self::ServicingEnable => vec![line(&["servicing", "enable"])],
            Self::RegistryCommit { key, value } => vec![line(&["registry", "commit", key, value])],
        }
    }
}

/// Size of the overlay (3.5.1).
pub fn overlay_mb(policy: &FreezePolicy, free_mb: u64, memory_mb: u64) -> u64 {
    match (policy.overlay_mb, policy.overlay_type) {
        (0, OverlayType::Disk) => (free_mb / 2).clamp(4096, 20_480),
        (0, OverlayType::Ram) => (memory_mb / 4).clamp(1024, 4096),
        (mb, _) => mb.into(),
    }
}

/// A larger overlay than there is room for fills the disk or the memory (V06C-11).
pub fn overlay_fits(kind: OverlayType, size_mb: u64, free_mb: u64, memory_mb: u64) -> bool {
    match kind {
        OverlayType::Disk => size_mb + DISK_LOW_MB <= free_mb,
        OverlayType::Ram => size_mb <= memory_mb / 2,
    }
}

/// Counts a start of Windows in the thawed state (3.5.5). Returns the starts that are left
/// and whether the computer freezes again with the next one.
pub fn count_boot(left: u32) -> (u32, bool) {
    (left.saturating_sub(1), left == 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileAction {
    /// Windows Update must work in the maintenance session.
    AllowUpdates,
    Apply,
    Revert,
    Nothing,
}

/// What happens to the automatic updates (3.5.6).
pub fn profile_action(servicing: bool, current: FreezeState, next: FreezeState) -> ProfileAction {
    use FreezeState::{Frozen, Thawed};
    match (servicing, current, next) {
        (true, ..) => ProfileAction::AllowUpdates,
        (_, _, Frozen) => ProfileAction::Apply,
        (_, Thawed, Thawed) => ProfileAction::Revert,
        _ => ProfileAction::Nothing,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    #[default]
    Normal,
    Warning,
    Critical,
}

impl Level {
    /// The next level for a use in percent (3.6.2). A lower level needs 5 points less than
    /// the threshold.
    pub fn next(self, pct: u64, warn: u8, crit: u8) -> Self {
        const BACK: u64 = 5;
        let (warn, crit) = (u64::from(warn), u64::from(crit));
        let reached = |pct: u64| match pct {
            p if p >= crit => Self::Critical,
            p if p >= warn => Self::Warning,
            _ => Self::Normal,
        };
        let up = reached(pct);
        // Seen from above, every threshold lies five points lower.
        if up >= self {
            up
        } else {
            reached(pct + BACK - 1).min(self)
        }
    }
}

/// Why a maintenance window does not begin (3.8.3).
pub fn maintenance_refusal(
    current: FreezeState,
    lesson: bool,
    running: bool,
) -> Option<&'static str> {
    match (current, lesson, running) {
        (FreezeState::Thawed | FreezeState::Unavailable, ..) => Some("the computer is not frozen"),
        (_, true, _) => Some("a lesson is running"),
        (.., true) => Some("maintenance is running already"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use FreezeState::{Frozen, Thawed, Unavailable};

    fn status(raw: Value) -> UwfStatus {
        serde_json::from_value::<UwfRaw>(raw).unwrap().into()
    }

    fn sample(current: bool, next: bool) -> Value {
        json!({
            "filter": {"CurrentEnabled": current, "NextEnabled": next, "Id": "UWF_Filter"},
            "volumes": [
                {"CurrentSession": true, "DriveLetter": null, "Protected": true},
                {"CurrentSession": true, "DriveLetter": "C:", "Protected": current},
                {"CurrentSession": false, "DriveLetter": "C:", "Protected": true}
            ],
            "overlay": {"OverlayConsumption": 512, "AvailableSpace": 7680},
            "configs": [
                {"CurrentSession": true, "Type": 1, "MaximumSize": 8192},
                {"CurrentSession": false, "Type": 0, "MaximumSize": 1024}
            ],
            "servicing": [
                {"CurrentSession": true, "ServicingEnabled": false},
                {"CurrentSession": false, "ServicingEnabled": true}
            ]
        })
    }

    #[test]
    fn status_from_windows() {
        let s = status(sample(true, true));
        assert_eq!((s.current(), s.next()), (Frozen, Frozen));
        assert_eq!((s.max_mb, s.used_mb, s.servicing), (8192, 512, false));
        assert_eq!(s.overlay_type, OverlayType::Disk);
        let s = status(sample(false, true));
        assert_eq!((s.current(), s.next()), (Thawed, Frozen));
        let mut raw = sample(true, false);
        raw["volumes"][1]["Protected"] = json!(false);
        let s = status(raw);
        assert_eq!((s.current(), s.next()), (Thawed, Thawed));
        let s = status(json!({"filter": null, "overlay": null}));
        assert_eq!(s, UwfStatus::off());
        assert_eq!((s.current(), s.next()), (Unavailable, Unavailable));
    }

    #[test]
    fn automatic_size() {
        let policy = |overlay_type, overlay_mb| FreezePolicy {
            overlay_type,
            overlay_mb,
            ..FreezePolicy::default()
        };
        let disk = |free| overlay_mb(&policy(OverlayType::Disk, 0), free, 0);
        assert_eq!([1000, 20_000, 90_000].map(disk), [4096, 10_000, 20_480]);
        let ram = |memory| overlay_mb(&policy(OverlayType::Ram, 0), 0, memory);
        assert_eq!([2048, 8192, 65_536].map(ram), [1024, 2048, 4096]);
        assert_eq!(overlay_mb(&policy(OverlayType::Ram, 3000), 1, 1), 3000);
        let fits = |kind, size| overlay_fits(kind, size, 25_600, 8192);
        assert!(fits(OverlayType::Disk, 20_480) && !fits(OverlayType::Disk, 20_481));
        assert!(fits(OverlayType::Ram, 4096) && !fits(OverlayType::Ram, 4097));
    }

    #[test]
    fn counted_boots() {
        assert_eq!(
            [0, 1, 3].map(count_boot),
            [(0, false), (0, true), (2, false)]
        );
    }

    #[test]
    fn profile_for_every_state() {
        use ProfileAction::{AllowUpdates, Apply, Nothing, Revert};
        for current in [Frozen, Thawed, Unavailable] {
            for next in [Frozen, Thawed, Unavailable] {
                assert_eq!(profile_action(true, current, next), AllowUpdates);
                let want = match (current, next) {
                    (_, Frozen) => Apply,
                    (Thawed, Thawed) => Revert,
                    _ => Nothing,
                };
                assert_eq!(profile_action(false, current, next), want);
            }
        }
    }

    #[test]
    fn levels_go_down_late() {
        use Level::{Critical, Normal, Warning};
        let run = |pcts: &[u64]| {
            let mut level = Normal;
            pcts.iter()
                .map(|p| {
                    level = level.next(*p, 70, 90);
                    level
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(run(&[69, 70, 66, 65]), [Normal, Warning, Warning, Normal]);
        assert_eq!(
            run(&[95, 86, 85, 66, 65]),
            [Critical, Critical, Warning, Warning, Normal]
        );
        assert_eq!(run(&[95, 10]), [Critical, Normal]);
    }

    #[test]
    fn maintenance_conditions() {
        assert_eq!(maintenance_refusal(Frozen, false, false), None);
        for (current, lesson, running) in [
            (Thawed, false, false),
            (Unavailable, false, false),
            (Frozen, true, false),
            (Frozen, false, true),
        ] {
            assert!(maintenance_refusal(current, lesson, running).is_some());
        }
    }

    #[test]
    fn command_lines() {
        let overlay = UwfCmd::Overlay {
            kind: OverlayType::Ram,
            size_mb: 2048,
        };
        assert_eq!(
            overlay.args(),
            [
                ["overlay", "set-type", "RAM"],
                ["overlay", "set-size", "2048"]
            ]
        );
        let commit = UwfCmd::RegistryCommit {
            key: r"HKLM\SOFTWARE\A B".into(),
            value: "x".into(),
        };
        assert_eq!(
            commit.args(),
            [["registry", "commit", r"HKLM\SOFTWARE\A B", "x"]]
        );
    }
}
