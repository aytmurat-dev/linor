//! Ownership checks of directories.

use crate::error::{Ctx, Result};
use crate::pipe::SecurityDescriptor;
use crate::util::wide;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, ERROR_ALREADY_EXISTS, HLOCAL};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows::Win32::Security::{
    IsWellKnownSid, WinBuiltinAdministratorsSid, WinLocalSystemSid, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID,
};
use windows::Win32::Storage::FileSystem::{
    CreateDirectoryW, GetDiskFreeSpaceExW, MoveFileExW, FILE_ATTRIBUTE_REPARSE_POINT,
    MOVEFILE_DELAY_UNTIL_REBOOT,
};

/// Free bytes on the disk that holds the directory.
pub fn free_space(dir: &Path) -> Result<u64> {
    let dir = wide(dir);
    let mut free = 0u64;
    // SAFETY: `dir` is zero-terminated and `free` receives the result.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(dir.as_ptr()), Some(&mut free), None, None) }
        .ctx("GetDiskFreeSpaceExW")?;
    Ok(free)
}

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

/// Creates one directory that has the security of `sddl` from its first moment.
/// Returns false, changing nothing, when the path already exists: it may be foreign.
pub fn create_dir(path: &Path, sddl: &str) -> Result<bool> {
    let sd = SecurityDescriptor::from_sddl(sddl)?;
    let attributes = sd.attributes();
    let path = wide(path);
    // SAFETY: `path` is zero-terminated; `attributes` and `sd` live until the call returns.
    match unsafe { CreateDirectoryW(PCWSTR(path.as_ptr()), Some(&attributes)) } {
        Err(e) if e.code() == ERROR_ALREADY_EXISTS.to_hresult() => Ok(false),
        result => result.ctx("CreateDirectoryW").map(|()| true),
    }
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
    fn disk_has_free_space() {
        assert!(free_space(&std::env::temp_dir()).unwrap() > 0);
        assert!(free_space(Path::new(r"C:\no\such\directory")).is_err());
    }

    #[test]
    fn plain_dir_and_owner() {
        let dir = std::env::temp_dir();
        assert!(is_plain_dir(&dir).unwrap());
        assert!(!is_plain_dir(&std::env::current_exe().unwrap()).unwrap());
        dir_owner_is_admin(&dir).unwrap();
        assert!(dir_owner_is_admin(&dir.join("linor-missing")).is_err());
    }

    #[test]
    fn existing_directory_is_reported_and_kept() {
        let dir = std::env::temp_dir().join(format!("linor-dir-{}", std::process::id()));
        // No owner, so the test needs no administrator rights.
        let sddl = "D:P(A;OICI;FA;;;WD)";
        assert!(create_dir(&dir, sddl).unwrap());
        std::fs::write(dir.join("a"), "1").unwrap();
        assert!(!create_dir(&dir, sddl).unwrap());
        assert!(dir.join("a").exists());
        assert!(create_dir(&dir.join("x").join("y"), sddl).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
