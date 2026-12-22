//! Named manual-reset events.

use crate::error::{Ctx, Result};
use crate::util::{wide, OwnedHandle};
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, OpenEventW, ResetEvent, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE, SYNCHRONIZATION_SYNCHRONIZE,
};

#[derive(Debug)]
pub struct NamedEvent {
    handle: OwnedHandle,
    existed: bool,
}

impl NamedEvent {
    /// Creates the event in the non-signaled state, or opens the existing one.
    pub fn create(name: &str) -> Result<Self> {
        let name = wide(name);
        // SAFETY: `name` is a zero-terminated string that outlives the call.
        let handle = unsafe { CreateEventW(None, true, false, PCWSTR(name.as_ptr())) };
        // SAFETY: reads the thread's last error set by the call above.
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let handle = OwnedHandle(handle.ctx("CreateEventW")?);
        Ok(Self { handle, existed })
    }

    pub fn open(name: &str) -> Result<Self> {
        let name = wide(name);
        let access = EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE;
        // SAFETY: `name` is a zero-terminated string that outlives the call.
        let handle = unsafe { OpenEventW(access, false, PCWSTR(name.as_ptr())) };
        Ok(Self {
            handle: OwnedHandle(handle.ctx("OpenEventW")?),
            existed: true,
        })
    }

    /// Another process already had this event when it was created here.
    pub fn existed(&self) -> bool {
        self.existed
    }

    pub fn set(&self) -> Result<()> {
        // SAFETY: the handle is valid while `self` lives.
        unsafe { SetEvent(self.handle.0) }.ctx("SetEvent")
    }

    pub fn reset(&self) -> Result<()> {
        // SAFETY: the handle is valid while `self` lives.
        unsafe { ResetEvent(self.handle.0) }.ctx("ResetEvent")
    }

    /// Returns true when the event is signaled. `None` waits without a limit.
    pub fn wait(&self, timeout: Option<Duration>) -> bool {
        let ms = timeout.map_or(INFINITE, |t| {
            u32::try_from(t.as_millis()).unwrap_or(INFINITE - 1)
        });
        // SAFETY: the handle is valid while `self` lives.
        unsafe { WaitForSingleObject(self.handle.0, ms) == WAIT_OBJECT_0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_open_signal() {
        let name = format!("Local\\linor-test-{}", std::process::id());
        let a = NamedEvent::create(&name).unwrap();
        assert!(!a.existed());
        let b = NamedEvent::open(&name).unwrap();
        assert!(NamedEvent::create(&name).unwrap().existed());
        let short = Some(Duration::from_millis(20));
        assert!(!b.wait(short));
        a.set().unwrap();
        assert!(b.wait(short) && b.wait(None));
        b.reset().unwrap();
        assert!(!a.wait(short));
    }
}
