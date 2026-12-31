//! The picture of a room on the desktops of its students (11.6).

use crate::consts::{WALLPAPER_AHEAD_MS, WALLPAPER_MAX_BYTES, WALLPAPER_MAX_SIDE};
use crate::files::MAX_NAME;
use crate::soft::valid_sha256;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperStyle {
    /// Fills the screen; the edges may be cut.
    Fill,
    /// The whole picture is seen.
    Fit,
}

impl WallpaperStyle {
    /// Its number in the group policy.
    pub fn policy(self) -> &'static str {
        match self {
            Self::Fill => "4",
            Self::Fit => "3",
        }
    }

    /// Its number in the settings of a user.
    pub fn desktop(self) -> &'static str {
        match self {
            Self::Fill => "10",
            Self::Fit => "6",
        }
    }
}

/// What a teacher has set. The newest one holds in the whole room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Wallpaper {
    /// Empty: the picture was taken away, and everybody has the own one again.
    pub sha256: String,
    pub size: u32,
    #[ts(type = "number")]
    pub set_ms: i64,
    pub style: WallpaperStyle,
    /// The teacher who has set it.
    pub by: String,
}

impl Wallpaper {
    pub fn has_picture(&self) -> bool {
        !self.sha256.is_empty()
    }

    pub fn check(&self, now_ms: i64) -> Result<(), &'static str> {
        let picture = valid_sha256(&self.sha256) && (1..=WALLPAPER_MAX_BYTES).contains(&self.size);
        let nothing = self.sha256.is_empty() && self.size == 0;
        if !picture && !nothing {
            return Err("picture");
        }
        // The clock of that teacher is wrong: nobody could replace this picture until then.
        if self.set_ms > now_ms.saturating_add(WALLPAPER_AHEAD_MS) {
            return Err("clock");
        }
        if self.by.chars().count() > MAX_NAME || self.by.chars().any(char::is_control) {
            return Err("by");
        }
        Ok(())
    }
}

/// What to do with the desktop of a student.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// `first`: the picture of the student has to be kept.
    Set {
        first: bool,
    },
    /// Give the picture of the student back.
    Restore,
    /// The student has chosen another one since.
    Forget,
}

/// `last`: the picture of the room that was set here before. `now`: the present one. `wanted`:
/// empty when the room has none. `locked`: the student may not choose another.
pub fn step(last: Option<&str>, now: &str, wanted: &str, locked: bool) -> Step {
    let ours = |last: &str| now.eq_ignore_ascii_case(last);
    match last {
        None if wanted.is_empty() => Step::Nothing,
        None => Step::Set { first: true },
        // Windows may name its own copy of the picture instead.
        Some(last) if wanted.is_empty() => {
            if ours(last) || now.ends_with("\\TranscodedWallpaper") {
                Step::Restore
            } else {
                Step::Forget
            }
        }
        Some(last) if last == wanted && (!locked || ours(last)) => Step::Nothing,
        Some(_) => Step::Set { first: false },
    }
}

/// Width and height of a JPEG that Windows may be given.
pub fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut rest = bytes.strip_prefix(&[0xFF, 0xD8])?;
    loop {
        let [0xFF, kind, high, low, body @ ..] = rest else {
            return None;
        };
        // The headers of the picture itself; C4, C8 and CC are something else.
        if matches!(kind, 0xC0..=0xCF) && !matches!(kind, 0xC4 | 0xC8 | 0xCC) {
            let [_, h1, h2, w1, w2, ..] = body else {
                return None;
            };
            let side = |a: &u8, b: &u8| u32::from(u16::from_be_bytes([*a, *b]));
            let size = (side(w1, w2), side(h1, h2));
            let fits = |side: u32| (1..=WALLPAPER_MAX_SIDE).contains(&side);
            return (fits(size.0) && fits(size.1)).then_some(size);
        }
        // The length counts its own two bytes.
        let skip = usize::from(u16::from_be_bytes([*high, *low])).checked_sub(2)?;
        rest = body.get(skip..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(w: u16, h: u16) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, 0xC0, 0, 11, 8];
        bytes.extend(h.to_be_bytes());
        bytes.extend(w.to_be_bytes());
        bytes.extend([1, 1, 0x11, 0]);
        bytes
    }

    #[test]
    fn only_a_real_jpeg_of_a_sane_size() {
        assert_eq!(jpeg_size(&jpeg(1920, 1080)), Some((1920, 1080)));
        for bad in [jpeg(3841, 100), jpeg(100, 0), b"\x89PNG....".to_vec()] {
            assert_eq!(jpeg_size(&bad), None);
        }
        let whole = jpeg(10, 10);
        for end in 0..whole.len() - 4 {
            assert_eq!(jpeg_size(&whole[..end]), None, "{end}");
        }
        // A part that says it has no length must not hold the reader for ever.
        assert_eq!(jpeg_size(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0]), None);
    }

    #[test]
    fn a_free_student_keeps_the_own_choice() {
        let (room, next, own) = (r"C:\p\1.jpg", r"C:\p\2.jpg", r"C:\own.jpg");
        assert_eq!(step(None, own, "", false), Step::Nothing);
        assert_eq!(step(None, own, room, false), Step::Set { first: true });
        assert_eq!(step(Some(room), room, room, true), Step::Nothing);
        // Changed by the student: only a new picture or the lock takes it back.
        assert_eq!(step(Some(room), own, room, false), Step::Nothing);
        assert_eq!(
            step(Some(room), own, room, true),
            Step::Set { first: false }
        );
        assert_eq!(
            step(Some(room), own, next, false),
            Step::Set { first: false }
        );
        assert_eq!(step(Some(room), own, "", false), Step::Forget);
        assert_eq!(step(Some(room), room, "", true), Step::Restore);
        let copy = r"C:\Users\a\Themes\TranscodedWallpaper";
        assert_eq!(step(Some(room), copy, "", true), Step::Restore);
    }

    #[test]
    fn limits() {
        let good = Wallpaper {
            sha256: "a".repeat(64),
            size: 10,
            set_ms: 1_000,
            style: WallpaperStyle::Fill,
            by: "A".into(),
        };
        assert_eq!(good.check(1_000), Ok(()));
        let with = |change: fn(&mut Wallpaper)| {
            let mut one = good.clone();
            change(&mut one);
            one.check(1_000)
        };
        assert_eq!(with(|w| (w.sha256, w.size) = (String::new(), 0)), Ok(()));
        assert_eq!(with(|w| w.sha256.clear()), Err("picture"));
        assert_eq!(with(|w| w.sha256 = "../x".into()), Err("picture"));
        assert_eq!(with(|w| w.size = WALLPAPER_MAX_BYTES + 1), Err("picture"));
        assert_eq!(with(|w| w.set_ms += WALLPAPER_AHEAD_MS), Ok(()));
        assert_eq!(with(|w| w.set_ms += WALLPAPER_AHEAD_MS + 1), Err("clock"));
        assert_eq!(with(|w| w.by = "a\n".into()), Err("by"));
    }
}
