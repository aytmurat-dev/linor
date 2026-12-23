//! The clipboard of the session (7.9.4).

use crate::error::{Ctx, Result};
use windows::Win32::System::DataExchange::{
    CloseClipboard, CountClipboardFormats, EmptyClipboard, OpenClipboard,
};

/// Fails while another program has it open; the caller tries again.
pub fn clear() -> Result<()> {
    // SAFETY: a clipboard that was opened is closed again on this thread.
    unsafe {
        // An empty one is left alone: every change wakes the programs that watch it.
        if CountClipboardFormats() == 0 {
            return Ok(());
        }
        OpenClipboard(None).ctx("OpenClipboard")?;
        let result = EmptyClipboard().ctx("EmptyClipboard");
        let _ = CloseClipboard();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{RegisterClipboardFormatW, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GMEM_MOVEABLE};

    #[test]
    fn nothing_is_left() {
        // SAFETY: the memory belongs to the clipboard after a successful call.
        unsafe {
            OpenClipboard(None).unwrap();
            EmptyClipboard().unwrap();
            let format = RegisterClipboardFormatW(windows::core::w!("linor-test"));
            let memory = GlobalAlloc(GMEM_MOVEABLE, 4).unwrap();
            SetClipboardData(format, Some(HANDLE(memory.0))).unwrap();
            CloseClipboard().unwrap();
            assert!(CountClipboardFormats() > 0);
        }
        clear().unwrap();
        // SAFETY: plain call.
        assert_eq!(unsafe { CountClipboardFormats() }, 0);
    }
}
