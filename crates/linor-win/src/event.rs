//! Named manual-reset events.

use crate::error::{Ctx, Result};
use crate::pipe::SecurityDescriptor;
use crate::util::{wide, OwnedHandle};
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    GetLastError, LocalFree, ERROR_ALREADY_EXISTS, HLOCAL, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
use windows::Win32::Security::{
    IsWellKnownSid, WinLocalSystemSid, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
};
use windows::Win32::System::Threading::{
    CreateEventW, OpenEventW, ResetEvent, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE, SYNCHRONIZATION_SYNCHRONIZE,
};

/// Owned by SYSTEM and closed to everybody else. The owner is named here because the default
/// owner of objects made by services is the Administrators group.
pub const SYSTEM_ONLY: &str = "O:SYD:P(A;;GA;;;SY)";

#[derive(Debug)]
pub struct NamedEvent {
    handle: OwnedHandle,
    existed: bool,
}

impl NamedEvent {
    /// Creates the event in the non-signaled state, or opens the existing one,
    /// which keeps its own rights: check `existed` and `owner_is_system`.
    pub fn create(name: &str, sddl: &str) -> Result<Self> {
        let name = wide(name);
        let sd = SecurityDescriptor::from_sddl(sddl)?;
        let attributes = sd.attributes();
        // SAFETY: `name` is zero-terminated; it and `attributes` outlive the call.
        let handle = unsafe { CreateEventW(Some(&attributes), true, false, PCWSTR(name.as_ptr())) };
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

    /// Any user may create a global event, so an existing one can be a trap.
    pub fn owner_is_system(&self) -> Result<bool> {
        let mut owner = PSID::default();
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the handle is valid while `self` lives. `owner` points into `sd`, which is
        // freed only after the last use.
        unsafe {
            GetSecurityInfo(
                self.handle.0,
                SE_KERNEL_OBJECT,
                OWNER_SECURITY_INFORMATION,
                Some(&mut owner),
                None,
                None,
                None,
                Some(&mut sd),
            )
            .ok()
            .ctx("GetSecurityInfo")?;
            let system = IsWellKnownSid(owner, WinLocalSystemSid).as_bool();
            LocalFree(Some(HLOCAL(sd.0)));
            Ok(system)
        }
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
    use crate::process::process_is_system;

    /// The account of the test must be able to open its own events.
    const OPEN: &str = "D:P(A;;GA;;;WD)";

    #[test]
    fn create_open_signal() {
        let name = format!("Local\\linor-test-{}", std::process::id());
        let a = NamedEvent::create(&name, OPEN).unwrap();
        assert!(!a.existed());
        let b = NamedEvent::open(&name).unwrap();
        assert!(NamedEvent::create(&name, OPEN).unwrap().existed());
        let short = Some(Duration::from_millis(20));
        assert!(!b.wait(short));
        a.set().unwrap();
        assert!(b.wait(short) && b.wait(None));
        b.reset().unwrap();
        assert!(!a.wait(short));
    }

    #[test]
    fn event_of_another_account_is_recognized() {
        if process_is_system(std::process::id()).unwrap() {
            eprintln!("skipped: the test itself is SYSTEM");
            return;
        }
        let name = format!("Local\\linor-test-owner-{}", std::process::id());
        let _squatter = NamedEvent::create(&name, OPEN).unwrap();
        let event = NamedEvent::create(&name, OPEN).unwrap();
        assert!(event.existed() && !event.owner_is_system().unwrap());
    }

    /// Both the owner and the rights are what the launcher relies on.
    #[test]
    fn system_only_text_is_valid() {
        SecurityDescriptor::from_sddl(SYSTEM_ONLY).unwrap();
    }
}
