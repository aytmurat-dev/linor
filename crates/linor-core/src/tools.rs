//! Tools of the lesson: students, files, sites and programs, polls, remote control (Phase 7).

use crate::consts::{PIN_M_KIB, PIN_P, PIN_T, SALT_LEN};
use crate::crypto::{derive_key, random_bytes, Pk};
use crate::error::Result;
use crate::policy::valid_exe;
use crate::proto::ArgCheck;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use ts_rs::TS;
use uuid::Uuid;

pub const STUDENTS_MAX: usize = 2000;
pub const STUDENT_NAME_MAX: usize = 100;
pub const CLASS_MAX: usize = 20;
/// The largest file of `files.push`.
pub const PUSH_MAX_BYTES: u64 = 200 * 1024 * 1024;
/// Free space that `files.push` needs.
pub const PUSH_FREE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const COLLECT_MAX_FILES: usize = 200;
pub const COLLECT_MAX_BYTES: u64 = 500 * 1024 * 1024;
/// Size of one binary frame with the bytes of a file.
pub const FILE_CHUNK: usize = 1024 * 1024;
pub const FILE_NAME_MAX: usize = 120;
pub const URL_MAX: usize = 2000;
/// Remote control ends without an event for this time.
pub const INPUT_SILENCE_MS: u64 = 10_000;
/// Longest text of one input event.
pub const INPUT_TEXT_MAX: usize = 100;
/// Wrong PINs in a row before a pause, and the length of the pause.
pub const PIN_TRIES: u32 = 5;
pub const PIN_PAUSE_MS: i64 = 60_000;

/// Counts characters, not bytes.
fn length(text: &str, max: usize) -> bool {
    (1..=max).contains(&text.chars().count())
}

fn need(ok: bool, name: &'static str) -> ArgCheck {
    if ok {
        Ok(())
    } else {
        Err(name)
    }
}

// ---- Students (F.7) ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PinHash {
    pub salt: String,
    pub hash: String,
}

/// 4–6 digits.
pub fn valid_pin(pin: &str) -> bool {
    (4..=6).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

impl PinHash {
    pub fn new(pin: &str) -> Result<Self> {
        let salt = random_bytes::<SALT_LEN>()?;
        let hash = derive_key(pin.as_bytes(), &salt, PIN_M_KIB, PIN_T, PIN_P)?;
        Ok(Self {
            salt: hex::encode(salt),
            hash: hex::encode(hash),
        })
    }

    pub fn matches(&self, pin: &str) -> bool {
        let Ok(salt) = hex::decode(&self.salt) else {
            return false;
        };
        valid_pin(pin)
            && derive_key(pin.as_bytes(), &salt, PIN_M_KIB, PIN_T, PIN_P)
                .is_ok_and(|hash| hex::encode(hash) == self.hash)
    }

    fn is_valid(&self) -> bool {
        let bytes = |text: &str| hex::decode(text).map_or(0, |b| b.len());
        bytes(&self.salt) == SALT_LEN && bytes(&self.hash) == 32
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RosterStudent {
    #[ts(type = "string")]
    pub id: Uuid,
    pub name: String,
    pub class: String,
    pub pin: Option<PinHash>,
}

/// Payload of a `roster` document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RosterDoc {
    #[ts(type = "number")]
    pub serial: u64,
    #[ts(type = "number")]
    pub issued_ms: i64,
    pub students: Vec<RosterStudent>,
    /// Class → computer → student.
    #[serde(default)]
    #[ts(type = "Record<string, Record<string, string>>")]
    pub seats: BTreeMap<String, BTreeMap<Pk, Uuid>>,
}

impl RosterDoc {
    /// The number of students is checked by the caller: it has its own error code.
    pub fn check(&self) -> ArgCheck {
        let mut ids = HashSet::new();
        for student in &self.students {
            need(ids.insert(student.id), "id")?;
            need(length(&student.name, STUDENT_NAME_MAX), "name")?;
            need(length(&student.class, CLASS_MAX), "class")?;
            need(student.pin.as_ref().is_none_or(PinHash::is_valid), "pin")?;
        }
        Ok(())
    }

    pub fn student(&self, id: Uuid) -> Option<&RosterStudent> {
        self.students.iter().find(|s| s.id == id)
    }
}

/// The student who works at a computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StudentInfo {
    #[ts(type = "string")]
    pub id: Uuid,
    pub name: String,
    pub class: String,
}

/// A student in the login window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LoginStudent {
    #[ts(type = "string")]
    pub id: Uuid,
    pub name: String,
    pub class: String,
    pub has_pin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StudentArgs {
    #[ts(type = "string")]
    pub student_id: Uuid,
}

// ---- Files ----

/// Names that Windows gives to devices, with any extension.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|n| {
            matches!(n.chars().next(), Some('0'..='9' | '¹' | '²' | '³')) && n.chars().count() == 1
        })
    };
    matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}

/// The name of one file or folder (rule 2 of 7.4).
pub fn valid_file_name(name: &str) -> bool {
    length(name, FILE_NAME_MAX)
        && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
        && !name.contains("..")
        && !name.chars().any(char::is_control)
        && !name.ends_with(['.', ' '])
        && !is_device(name)
}

/// Parts of a path inside the collected folder; `None` when it could lead out of it.
pub fn rel_parts(path: &str) -> Option<Vec<&str>> {
    let parts: Vec<_> = path.split('/').collect();
    parts
        .iter()
        .all(|part| valid_file_name(part))
        .then_some(parts)
}

/// `files.push`; the bytes of the file follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FilesPushArgs {
    pub name: String,
    #[ts(type = "number")]
    pub size: u64,
    pub sha256: String,
    pub folder: String,
}

impl FilesPushArgs {
    pub fn check(&self) -> ArgCheck {
        need(valid_file_name(&self.name), "name")?;
        need(valid_file_name(&self.folder), "folder")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FilesCollectArgs {
    pub folder: String,
}

impl FilesCollectArgs {
    pub fn check(&self) -> ArgCheck {
        need(valid_file_name(&self.folder), "folder")
    }
}

/// Frames of `files.collect`; binary frames with the bytes follow `file`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "ev", content = "data", rename_all = "snake_case")]
pub enum CollectEvent {
    File(CollectFile),
    Done(CollectDone),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CollectFile {
    /// Parts are divided by `/`.
    pub rel_path: String,
    #[ts(type = "number")]
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CollectDone {
    pub count: u32,
    /// Files that were left out: too many, too large, in use or links.
    pub skipped: u32,
}

/// Binary frames of a file of this size.
pub fn chunks(size: u64) -> u64 {
    size.div_ceil(FILE_CHUNK as u64)
}

// ---- Sites, programs, sound ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SiteOpenArgs {
    pub url: String,
}

impl SiteOpenArgs {
    pub fn check(&self) -> ArgCheck {
        let url = self.url.to_ascii_lowercase();
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"));
        let clean = !url.chars().any(|c| c.is_control() || c.is_whitespace());
        need(
            rest.is_some_and(|r| !r.is_empty()) && clean && length(&url, URL_MAX),
            "url",
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AppRunArgs {
    #[ts(type = "string")]
    pub launcher_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AppCloseArgs {
    pub exe: String,
}

impl AppCloseArgs {
    /// Refuses the programs that must keep running, too.
    pub fn check(&self) -> ArgCheck {
        need(valid_exe(&self.exe), "exe")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SoundMuteArgs {
    pub on: bool,
}

// ---- Polls ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Poll {
    #[ts(type = "string")]
    pub poll_id: Uuid,
    pub question: String,
    pub options: Vec<String>,
    pub duration_s: u32,
}

impl Poll {
    pub fn check(&self) -> ArgCheck {
        need(length(&self.question, 300), "question")?;
        let options = &self.options;
        need(
            (2..=6).contains(&options.len()) && options.iter().all(|o| length(o, 100)),
            "options",
        )?;
        need((10..=600).contains(&self.duration_s), "duration_s")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PollArgs {
    #[ts(type = "string")]
    pub poll_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PollAnswer {
    #[ts(type = "string")]
    pub poll_id: Uuid,
    /// Number of the option from 0.
    pub option: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HandEvent {
    pub on: bool,
}

// ---- Remote control ----

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    #[default]
    None,
    Shared,
    /// The mouse and the keyboard of the student are off.
    Exclusive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct InputStartArgs {
    pub mode: InputMode,
}

impl InputStartArgs {
    pub fn check(&self) -> ArgCheck {
        need(self.mode != InputMode::None, "mode")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// One frame of `input.events`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum InputEvent {
    /// 0–65535 across the screen.
    Move {
        x: u16,
        y: u16,
    },
    Down {
        b: Button,
    },
    Up {
        b: Button,
    },
    Wheel {
        dy: i32,
    },
    /// A virtual key code of Windows.
    Key {
        vk: u8,
        down: bool,
    },
    Text {
        s: String,
    },
}

impl InputEvent {
    pub fn check(&self) -> ArgCheck {
        match self {
            Self::Wheel { dy } => need(dy.unsigned_abs() <= 12_000, "dy"),
            Self::Text { s } => need(length(s, INPUT_TEXT_MAX), "s"),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn file_names() {
        for good in [
            "a",
            "Dars 1",
            "ish.docx",
            "Ўқувчи иши.txt",
            "a.b.c",
            "COM10.txt",
            "console.txt",
            &"ў".repeat(120),
        ] {
            assert!(valid_file_name(good), "{good}");
        }
        for bad in [
            "",
            ".",
            "..",
            "a..b",
            "a/b",
            "a\\b",
            "C:",
            "a:b",
            "a*",
            "a?",
            "a\"",
            "<a",
            "a>",
            "a|b",
            "a.",
            "a ",
            "a\n",
            "NUL",
            "con.txt",
            "COM1",
            "lpt9.doc",
            &"a".repeat(121),
        ] {
            assert!(!valid_file_name(bad), "{bad:?}");
        }
        assert_eq!(rel_parts("a/b.txt"), Some(vec!["a", "b.txt"]));
        for bad in [
            "", "/a", "a/", "a//b", "../a", "a/../b", "C:/a", "a\\b", "//srv/x",
        ] {
            assert_eq!(rel_parts(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn pins() {
        for (pin, good) in [
            ("1234", true),
            ("123456", true),
            ("123", false),
            ("1234567", false),
            ("12a4", false),
            ("", false),
        ] {
            assert_eq!(valid_pin(pin), good, "{pin}");
        }
        let hash = PinHash::new("1234").unwrap();
        assert!(hash.is_valid() && hash.matches("1234"));
        assert!(!hash.matches("1235") && !hash.matches(""));
        // Equal PINs do not look equal.
        assert_ne!(PinHash::new("1234").unwrap(), hash);
        let broken = PinHash {
            salt: "x".into(),
            ..hash
        };
        assert!(!broken.is_valid() && !broken.matches("1234"));
    }

    #[test]
    fn rosters() {
        let student = |id: u128, name: &str| RosterStudent {
            id: Uuid::from_u128(id),
            name: name.into(),
            class: "5-A".into(),
            pin: None,
        };
        let doc = |students| RosterDoc {
            serial: 1,
            students,
            ..RosterDoc::default()
        };
        assert_eq!(doc(vec![student(1, "A"), student(2, "A")]).check(), Ok(()));
        assert_eq!(
            doc(vec![student(1, "A"), student(1, "B")]).check(),
            Err("id")
        );
        assert_eq!(doc(vec![student(1, "")]).check(), Err("name"));
        let raw = json!({"serial": 4, "issued_ms": 1, "students": [
            {"id": Uuid::nil(), "name": "Aliyev Vali", "class": "5-A", "pin": null}],
            "seats": {"5-A": {"ab".repeat(32): Uuid::nil()}}});
        let read: RosterDoc = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(read.student(Uuid::nil()).unwrap().name, "Aliyev Vali");
        assert_eq!(serde_json::to_value(read).unwrap(), raw);
    }

    #[test]
    fn sites_and_programs() {
        let site = |url: &str| SiteOpenArgs { url: url.into() }.check();
        for good in ["http://a.uz", "https://a.uz/b?c=d#e", "HTTPS://A.uz"] {
            assert_eq!(site(good), Ok(()), "{good}");
        }
        let long = format!("https://a.uz/{}", "a".repeat(URL_MAX));
        for bad in [
            "",
            "a.uz",
            "https://",
            "file:///c:/a",
            "javascript:alert(1)",
            "https://a.uz/ b",
            &long,
        ] {
            assert_eq!(site(bad), Err("url"), "{bad}");
        }
        let close = |exe: &str| AppCloseArgs { exe: exe.into() }.check();
        assert_eq!(close("game.exe"), Ok(()));
        for bad in ["explorer.exe", "linor-agent.exe", "game", "a\\b.exe"] {
            assert_eq!(close(bad), Err("exe"), "{bad}");
        }
    }

    #[test]
    fn polls() {
        let poll = |question: &str, options: &[&str], duration_s| {
            let options = options.iter().map(|o| (*o).to_owned()).collect();
            Poll {
                poll_id: Uuid::nil(),
                question: question.into(),
                options,
                duration_s,
            }
            .check()
        };
        assert_eq!(poll("?", &["a", "b"], 10), Ok(()));
        assert_eq!(poll("", &["a", "b"], 10), Err("question"));
        assert_eq!(poll("?", &["a"], 10), Err("options"));
        assert_eq!(poll("?", &["a", ""], 10), Err("options"));
        assert_eq!(poll("?", &["a"; 7], 10), Err("options"));
        assert_eq!(poll("?", &["a", "b"], 9), Err("duration_s"));
        assert_eq!(poll("?", &["a", "b"], 601), Err("duration_s"));
    }

    #[test]
    fn input_events() {
        for (raw, event) in [
            (
                json!({"k": "move", "x": 0, "y": 65535}),
                InputEvent::Move { x: 0, y: 65535 },
            ),
            (
                json!({"k": "down", "b": "left"}),
                InputEvent::Down { b: Button::Left },
            ),
            (
                json!({"k": "wheel", "dy": -120}),
                InputEvent::Wheel { dy: -120 },
            ),
            (
                json!({"k": "key", "vk": 65, "down": true}),
                InputEvent::Key { vk: 65, down: true },
            ),
            (
                json!({"k": "text", "s": "ў"}),
                InputEvent::Text { s: "ў".into() },
            ),
        ] {
            assert_eq!(
                serde_json::from_value::<InputEvent>(raw.clone()).unwrap(),
                event
            );
            assert_eq!(serde_json::to_value(&event).unwrap(), raw);
            assert_eq!(event.check(), Ok(()));
        }
        assert!(
            serde_json::from_value::<InputEvent>(json!({"k": "move", "x": 65536, "y": 0})).is_err()
        );
        assert_eq!(InputEvent::Text { s: "a".repeat(101) }.check(), Err("s"));
    }
}
