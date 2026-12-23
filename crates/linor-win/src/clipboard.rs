//! The clipboard of the signed-in user. Its contents are never read.

use crate::error::{Ctx, Result};
use windows::Win32::System::DataExchange::{
    CloseClipboard, CountClipboardFormats, EmptyClipboard, OpenClipboard,
};

/// Empties the clipboard. An error means that another program uses it now.
// shortcut: the history of Windows (Win+V) keeps older texts; empty it too if exams need that.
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
