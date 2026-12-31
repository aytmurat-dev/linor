//! The picture of the desktop. Runs in the name of the student: SYSTEM does not write to a
//! profile (A.5.7).

use crate::error::{Ctx, Result, WinError};
use crate::util::{from_wide, wide};
use crate::{registry, session};
use linor_core::wallpaper::{step, Step, WallpaperStyle};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, SystemParametersInfoW, HWND_BROADCAST, SMTO_ABORTIFHUNG, SPIF_SENDCHANGE,
    SPIF_UPDATEINIFILE, SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER, WM_SETTINGCHANGE,
};

const DESKTOP: &str = r"Control Panel\Desktop";
const STYLE: &str = "WallpaperStyle";
const TILE: &str = "TileWallpaper";
/// What Linor remembers in the registry of the student.
const OWN: &str = r"Software\Linor";
const LAST: &str = "Wallpaper";
const BEFORE: &str = "WallpaperBefore";
const STYLE_BEFORE: &str = "WallpaperStyleBefore";
/// The copy of the picture of the student: its file may be gone when it is needed.
const KEPT_FILE: &str = "wallpaper-before";
/// A window that hangs must not hold the others for long.
const TELL_MS: u32 = 1_000;

fn present() -> Result<String> {
    let mut buf = [0u16; 1024];
    // SAFETY: `buf` has as many characters as the call is told.
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            1024,
            Some(buf.as_mut_ptr().cast()),
            Default::default(),
        )
    }
    .ctx("SPI_GETDESKWALLPAPER")?;
    Ok(from_wide(&buf))
}

fn show(path: &str) -> Result<()> {
    let mut path = wide(path);
    // SAFETY: `path` is zero-terminated and lives until the call returns.
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(path.as_mut_ptr().cast()),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .ctx("SPI_SETDESKWALLPAPER")
}

fn kept_file() -> Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA");
    let local = local.ok_or_else(|| WinError::Other("LOCALAPPDATA".into()))?;
    Ok(Path::new(&local).join("Linor").join(KEPT_FILE))
}

/// Copies the picture of the student; returns the path of the copy, or nothing for a plain
/// colour.
fn keep(now: &str) -> Result<String> {
    if now.is_empty() {
        return Ok(String::new());
    }
    let copy = kept_file()?;
    if let Some(dir) = copy.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::copy(now, &copy)?;
    Ok(copy.to_string_lossy().into_owned())
}

/// Shows the picture of the room, or the own one of the student again when `path` is empty.
pub fn apply(path: &str, style: WallpaperStyle, locked: bool) -> Result<()> {
    let sid = session::own_sid()?;
    let get = |key, name| registry::user_string(&sid, key, name);
    let set = |key, name, value: &str| registry::set_user_string(&sid, key, name, value);
    let last = get(OWN, LAST)?;
    match step(last.as_deref(), &present()?, path, locked) {
        Step::Nothing => {}
        Step::Set { first } => {
            if first {
                let style = get(DESKTOP, STYLE)?.unwrap_or_default();
                let tile = get(DESKTOP, TILE)?.unwrap_or_default();
                let copy = keep(&present()?).unwrap_or_else(|e| {
                    tracing::warn!("the picture of the student: {e}");
                    let windows = std::env::var("SystemRoot").unwrap_or_default();
                    format!(r"{windows}\Web\Wallpaper\Windows\img0.jpg")
                });
                set(OWN, BEFORE, &copy)?;
                set(OWN, STYLE_BEFORE, &format!("{style},{tile}"))?;
            }
            set(OWN, LAST, path)?;
            set(DESKTOP, STYLE, style.desktop())?;
            set(DESKTOP, TILE, "0")?;
            show(path)?;
        }
        what @ (Step::Restore | Step::Forget) => {
            if what == Step::Restore {
                let both = get(OWN, STYLE_BEFORE)?.unwrap_or_default();
                let (style, tile) = both.split_once(',').unwrap_or(("10", "0"));
                set(DESKTOP, STYLE, style)?;
                set(DESKTOP, TILE, tile)?;
                show(&get(OWN, BEFORE)?.unwrap_or_default())?;
            }
            for name in [LAST, BEFORE, STYLE_BEFORE] {
                registry::delete_user_value(&sid, OWN, name)?;
            }
        }
    }
    Ok(())
}

/// Tells the open windows that the policies of Windows have changed.
pub fn tell_windows() {
    let what = wide("Policy");
    let text = LPARAM(what.as_ptr() as isize);
    // SAFETY: Windows copies the text for the other programs, and it lives until the call
    // returns. Nobody has to answer.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            text,
            SMTO_ABORTIFHUNG,
            TELL_MS,
            None,
        )
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_present_picture_is_read() {
        // Nothing is changed here: this may be the computer of a developer.
        super::present().unwrap();
    }
}
