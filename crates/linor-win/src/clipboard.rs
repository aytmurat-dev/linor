//! The clipboard of the signed-in user. Its contents are never read.

use crate::error::{Ctx, Result};
use crate::registry::{delete_value, get_dword, set_dword};
use linor_core::consts::{
    REG_CLIPBOARD_HISTORY, REG_CLIPBOARD_HISTORY_BEFORE, REG_KEY, REG_WINDOWS_SYSTEM,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, CountClipboardFormats, EmptyClipboard, OpenClipboard,
};

/// Empties the clipboard. An error means that another program uses it now.
pub fn clear() -> Result<()> {
    // SAFETY: the call has no arguments.
    if unsafe { CountClipboardFormats() } == 0 {
        return Ok(());
    }
    // SAFETY: the clipboard is opened and closed on this thread and no handle to its data is kept.
    unsafe {
        OpenClipboard(None).ctx("OpenClipboard")?;
        let emptied = EmptyClipboard().ctx("EmptyClipboard");
        let _ = CloseClipboard();
        emptied
    }
}

/// Marks in the registry that the policy did not exist.
const NO_POLICY: u32 = u32::MAX;

/// Turns the history of the clipboard (Win+V) off by policy, or gives the earlier setting back
/// (V04S-08). The setting is for the whole computer.
pub fn block_history(on: bool) -> Result<()> {
    let set = |value| set_dword(REG_WINDOWS_SYSTEM, REG_CLIPBOARD_HISTORY, value);
    let before = get_dword(REG_KEY, REG_CLIPBOARD_HISTORY_BEFORE)?;
    match before {
        None if on => {
            let now = get_dword(REG_WINDOWS_SYSTEM, REG_CLIPBOARD_HISTORY)?.unwrap_or(NO_POLICY);
            set_dword(REG_KEY, REG_CLIPBOARD_HISTORY_BEFORE, now)?;
            set(0)
        }
        Some(_) if on => set(0),
        None => Ok(()),
        Some(before) => {
            if before == NO_POLICY {
                delete_value(REG_WINDOWS_SYSTEM, REG_CLIPBOARD_HISTORY)?;
            } else {
                set(before)?;
            }
            delete_value(REG_KEY, REG_CLIPBOARD_HISTORY_BEFORE)
        }
    }
}
