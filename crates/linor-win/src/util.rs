use crate::error::{Ctx, Result};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::PSID;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

/// UTF-16 with a terminating zero.
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

/// Text up to the first zero.
pub fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// `S-1-…`
pub fn sid_string(sid: PSID) -> Result<String> {
    let mut text = PWSTR::null();
    // SAFETY: the caller passes a valid SID; the text is freed after the copy.
    unsafe {
        ConvertSidToStringSidW(sid, &mut text).ctx("ConvertSidToStringSidW")?;
        let copy = String::from_utf16_lossy(text.as_wide());
        LocalFree(Some(HLOCAL(text.0.cast())));
        Ok(copy)
    }
}

/// Owned kernel handle, closed on drop.
#[derive(Debug)]
pub struct OwnedHandle(pub HANDLE);

// SAFETY: kernel handles are process-wide and may be used from any thread.
unsafe impl Send for OwnedHandle {}
// SAFETY: as above; the kernel synchronizes access to the object.
unsafe impl Sync for OwnedHandle {}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: this value owns the handle and it is closed only here.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// COM is ready on this thread while the value lives.
pub struct ComThread(bool);

impl ComThread {
    pub fn new() -> Self {
        // SAFETY: a plain call. It fails when the thread has another kind of COM, which is
        // good enough and must not be ended here.
        let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self(ready.is_ok())
    }
}

impl Drop for ComThread {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: matches the successful call in `new` on the same thread.
            unsafe { CoUninitialize() }
        }
    }
}
