//! Facts about the computer.

use crate::error::{Ctx, Result};
use windows::Win32::System::SystemInformation::{
    GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};

/// Milliseconds since the start of Windows.
pub fn uptime_ms() -> u64 {
    // SAFETY: the call has no arguments.
    unsafe { GetTickCount64() }
}

/// Installed memory in bytes.
pub fn total_memory() -> Result<u64> {
    let mut status = MEMORYSTATUSEX {
        dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: `status` carries its own size and receives the result.
    unsafe { GlobalMemoryStatusEx(&mut status) }.ctx("GlobalMemoryStatusEx")?;
    Ok(status.ullTotalPhys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computer_has_memory_and_runs() {
        assert!(total_memory().unwrap() > 256 << 20);
        assert!(uptime_ms() > 0);
    }
}
