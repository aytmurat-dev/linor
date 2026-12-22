//! Ownership checks of directories.

use crate::error::{Ctx, Result};
use crate::util::wide;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows::Win32::Security::{
    IsWellKnownSid, WinBuiltinAdministratorsSid, WinLocalSystemSid, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID,
};
use windows::Win32::Storage::FileSystem::{
    MoveFileExW, FILE_ATTRIBUTE_REPARSE_POINT, MOVEFILE_DELAY_UNTIL_REBOOT,
};

/// The owner is SYSTEM or the Administrators group.
pub fn dir_owner_is_admin(path: &Path) -> Result<bool> {
    let path = wide(path);
    let mut owner = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `path` is zero-terminated. `owner` points into `sd`, which is freed only after
    // the last use.
    unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(path.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            &mut sd,
        )
        .ok()
        .ctx("GetNamedSecurityInfoW")?;
        let admin = IsWellKnownSid(owner, WinLocalSystemSid).as_bool()
            || IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool();
        LocalFree(Some(HLOCAL(sd.0)));
        Ok(admin)
    }
}

/// An ordinary directory: not a file, junction or symbolic link.
pub fn is_plain_dir(path: &Path) -> std::io::Result<bool> {
    let meta = std::fs::symlink_metadata(path)?;
    Ok(meta.is_dir() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0)
}

/// The file is deleted during the next start of Windows.
pub fn delete_on_reboot(path: &Path) -> Result<()> {
    let path = wide(path);
    // SAFETY: `path` is zero-terminated; a null target means deletion.
    unsafe {
        MoveFileExW(
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            MOVEFILE_DELAY_UNTIL_REBOOT,
        )
    }
    .ctx("MoveFileExW")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_dir_and_owner() {
        let dir = std::env::temp_dir();
        assert!(is_plain_dir(&dir).unwrap());
        assert!(!is_plain_dir(&std::env::current_exe().unwrap()).unwrap());
        dir_owner_is_admin(&dir).unwrap();
        assert!(dir_owner_is_admin(&dir.join("linor-missing")).is_err());
    }
}
