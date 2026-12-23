//! Ownership checks of directories.

use crate::error::{Ctx, Result, WinError};
use crate::pipe::SecurityDescriptor;
use crate::util::wide;
use std::fs::File;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, ERROR_ALREADY_EXISTS, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows::Win32::Security::{
    IsWellKnownSid, SetKernelObjectSecurity, WinBuiltinAdministratorsSid, WinLocalSystemSid,
    DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
};
use windows::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, GetDiskFreeSpaceExW, GetFileInformationByHandle, MoveFileExW,
    RemoveDirectoryW, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    MOVEFILE_DELAY_UNTIL_REBOOT, OPEN_EXISTING, READ_CONTROL, WRITE_DAC, WRITE_OWNER,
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

/// Makes `path` an ordinary directory with exactly the owner and rights of `sddl`. Everything
/// is done through one handle, so nobody can exchange the directory between the check and the
/// change. The content of an existing directory is not touched.
pub fn ensure_root_dir(path: &Path, sddl: &str) -> Result<()> {
    const ATTEMPTS: u32 = 3;
    let sd = SecurityDescriptor::from_sddl(sddl)?;
    let name = wide(path);
    for _ in 0..ATTEMPTS {
        if create_dir(path, sddl)? {
            return Ok(());
        }
        let access = READ_CONTROL | WRITE_DAC | WRITE_OWNER | FILE_READ_ATTRIBUTES;
        // SAFETY: `name` is zero-terminated. The new handle is owned by `File`, which closes it.
        let file = unsafe {
            let handle = CreateFileW(
                PCWSTR(name.as_ptr()),
                access.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                None,
            )
            .ctx("CreateFileW")?;
            File::from_raw_handle(handle.0)
        };
        let handle = HANDLE(file.as_raw_handle());
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open and `info` receives the result.
        unsafe { GetFileInformationByHandle(handle, &mut info) }
            .ctx("GetFileInformationByHandle")?;
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            drop(file);
            // SAFETY: `name` is zero-terminated. This deletes the link and not its target.
            unsafe { RemoveDirectoryW(PCWSTR(name.as_ptr())) }.ctx("RemoveDirectoryW")?;
            continue;
        }
        if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0 {
            return Err(WinError::Other(format!("{} is a file", path.display())));
        }
        // SAFETY: the handle is open with the needed rights and `sd` lives until the end.
        return unsafe {
            SetKernelObjectSecurity(
                handle,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                sd.raw(),
            )
        }
        .ctx("SetKernelObjectSecurity");
    }
    Err(WinError::Other(format!(
        "{} keeps changing",
        path.display()
    )))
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
    use crate::proc::{run_hidden, system_exe};
    use linor_core::consts::LINOR_DATA_SDDL;
    use std::time::Duration;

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
    #[test]
    fn root_directory_is_repaired() {
        if system_exe("wineboot.exe").exists() {
            eprintln!("skipped: Wine has no complete file security");
            return;
        }
        let base = std::env::temp_dir().join(format!("linor-root-{}", std::process::id()));
        std::fs::create_dir(&base).unwrap();
        let (dir, target) = (base.join("root"), base.join("target"));
        if ensure_root_dir(&dir, LINOR_DATA_SDDL).is_err() {
            eprintln!("skipped: no administrator rights");
            std::fs::remove_dir_all(&base).unwrap();
            return;
        }
        assert!(dir_owner_is_admin(&dir).unwrap());

        // A foreign directory keeps its content and gets the rights.
        std::fs::remove_dir(&dir).unwrap();
        assert!(create_dir(&dir, "D:P(A;OICI;FA;;;WD)").unwrap());
        std::fs::write(dir.join("a"), "1").unwrap();
        ensure_root_dir(&dir, LINOR_DATA_SDDL).unwrap();
        assert!(dir_owner_is_admin(&dir).unwrap() && dir.join("a").exists());
        let rights = |dir: &Path| {
            let name = dir.display().to_string();
            let out = run_hidden(&system_exe("icacls.exe"), &[&name], Duration::from_secs(30));
            out.unwrap().stdout
        };
        assert_eq!(rights(&dir).matches("BUILTIN\\Users").count(), 2);

        // A junction is removed and its target stays as it is.
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("b"), "2").unwrap();
        let before = rights(&target);
        let (link, to) = (dir.display().to_string(), target.display().to_string());
        let args = ["/c", "mklink", "/J", &link, &to];
        let made = run_hidden(&system_exe("cmd.exe"), &args, Duration::from_secs(30));
        assert_eq!(made.unwrap().code, 0);
        ensure_root_dir(&dir, LINOR_DATA_SDDL).unwrap();
        assert!(is_plain_dir(&dir).unwrap() && !dir.join("b").exists());
        assert!(target.join("b").exists());
        assert_eq!(rights(&target), before);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
