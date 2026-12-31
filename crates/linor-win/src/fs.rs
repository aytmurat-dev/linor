//! Ownership checks of directories.

use crate::error::{Ctx, Result, WinError};
use crate::pipe::SecurityDescriptor;
use crate::util::{sid_string, wide};
use std::fs::File;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, ERROR_ALREADY_EXISTS, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows::Win32::Security::{
    GetAce, IsWellKnownSid, SetKernelObjectSecurity, WinBuiltinAdministratorsSid,
    WinLocalSystemSid, ACCESS_ALLOWED_ACE, DACL_SECURITY_INFORMATION, INHERIT_ONLY_ACE,
    OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
};
use windows::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, GetDiskFreeSpaceExW, GetFileInformationByHandle, MoveFileExW,
    RemoveDirectoryW, BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ACCESS_RIGHTS, FILE_APPEND_DATA,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DELETE_CHILD,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_DATA,
    MOVEFILE_DELAY_UNTIL_REBOOT, OPEN_EXISTING, READ_CONTROL, WRITE_DAC, WRITE_OWNER,
};
use windows::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
use windows::Win32::System::SystemServices::IO_REPARSE_TAG_MOUNT_POINT;
use windows::Win32::System::IO::DeviceIoControl;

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

const TRUSTED_INSTALLER: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

fn is_admin_sid(sid: PSID) -> bool {
    // SAFETY: the caller passes a SID of a descriptor that is still in memory.
    let known = unsafe {
        IsWellKnownSid(sid, WinLocalSystemSid).as_bool()
            || IsWellKnownSid(sid, WinBuiltinAdministratorsSid).as_bool()
    };
    known || sid_string(sid).is_ok_and(|s| s == TRUSTED_INSTALLER)
}

/// Nobody but SYSTEM, the administrators and Windows itself owns the file or has one of the
/// `rights` to it.
fn only_admins_have(path: &Path, rights: FILE_ACCESS_RIGHTS) -> Result<bool> {
    let path = wide(path);
    let (mut owner, mut acl) = (PSID::default(), std::ptr::null_mut());
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `path` is zero-terminated. `owner` and `acl` point into `sd`.
    unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(path.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut acl),
            None,
            &mut sd,
        )
    }
    .ok()
    .ctx("GetNamedSecurityInfoW")?;
    // SAFETY: `acl` is null or a valid list of `sd`; every entry begins with its header, and an
    // entry of the kinds 0, 1, 9 and 10 has the shape of ACCESS_ALLOWED_ACE. `sd` is freed after
    // the last use.
    unsafe {
        // Without a list everybody has every right.
        let mut good = is_admin_sid(owner) && !acl.is_null();
        for index in 0..if good { u32::from((*acl).AceCount) } else { 0 } {
            let mut entry = std::ptr::null_mut();
            if GetAce(acl, index, &mut entry).is_err() {
                good = false;
                break;
            }
            let ace = &*entry.cast::<ACCESS_ALLOWED_ACE>();
            let only_below = u32::from(ace.Header.AceFlags) & INHERIT_ONLY_ACE.0 != 0;
            let sid = PSID((&raw const ace.SidStart).cast_mut().cast());
            good = match ace.Header.AceType {
                _ if only_below => true,
                // Allowed, also with a condition.
                0 | 9 => ace.Mask & rights.0 == 0 || is_admin_sid(sid),
                // Denied.
                1 | 10 => true,
                _ => false,
            };
            if !good {
                break;
            }
        }
        LocalFree(Some(HLOCAL(sd.0)));
        Ok(good)
    }
}

/// An ordinary user cannot change the program, put a library beside it or move one of its
/// folders away. SYSTEM may start only such files.
pub fn only_admins_change(file: &Path) -> Result<bool> {
    const GENERIC: u32 = 0x1000_0000;
    let folder =
        FILE_ACCESS_RIGHTS(DELETE.0 | FILE_DELETE_CHILD.0 | WRITE_DAC.0 | WRITE_OWNER.0 | GENERIC);
    let content = folder | FILE_WRITE_DATA | FILE_APPEND_DATA;
    for (n, path) in file.ancestors().enumerate() {
        // Everybody may add a file to `ProgramData`; that changes nothing below it.
        let rights = if n < 2 { content } else { folder };
        if !path.as_os_str().is_empty() && !only_admins_have(path, rights)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// An ordinary directory: not a file, junction or symbolic link.
pub fn is_plain_dir(path: &Path) -> std::io::Result<bool> {
    let meta = std::fs::symlink_metadata(path)?;
    Ok(meta.is_dir() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0)
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0)
}

/// Makes `link` a junction to the full path `target`. An old link is replaced; anything else
/// with this name gets another name, because it may hold somebody's files.
pub fn set_junction(link: &Path, target: &Path) -> Result<()> {
    remove_junction(link)?;
    if std::fs::symlink_metadata(link).is_ok() {
        let aside = (2..).map(|n| {
            let mut name = link.as_os_str().to_owned();
            name.push(format!(" ({n})"));
            PathBuf::from(name)
        });
        let free = |path: &PathBuf| std::fs::symlink_metadata(path).is_err();
        if let Some(aside) = aside.take(1000).find(free) {
            std::fs::rename(link, aside)?;
        }
    }
    std::fs::create_dir(link)?;
    let made = point_to(link, target);
    if made.is_err() {
        let _ = std::fs::remove_dir(link);
    }
    made
}

/// Removes the link and not its target. An ordinary directory stays.
pub fn remove_junction(link: &Path) -> Result<()> {
    if is_link(link) {
        std::fs::remove_dir(link)?;
    }
    Ok(())
}

/// Turns the empty directory into a mount point (`REPARSE_DATA_BUFFER`).
fn point_to(dir: &Path, target: &Path) -> Result<()> {
    let units = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let shown = target.display().to_string();
    let (real, shown) = (units(&format!(r"\??\{shown}")), units(&shown));
    let size = |units: &[u16]| {
        u16::try_from(units.len() * 2).map_err(|_| WinError::Other("path is too long".into()))
    };
    let (real_size, shown_size) = (size(&real)?, size(&shown)?);
    let paths = real_size
        .checked_add(shown_size)
        .and_then(|n| n.checked_add(8));
    let paths = paths.ok_or_else(|| WinError::Other("path is too long".into()))?;
    let mut data = IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes().to_vec();
    // Length of the rest, reserved, then offset and length (without the zero) of both names.
    let head = [paths, 0, 0, real_size - 2, real_size, shown_size - 2];
    for unit in head.iter().chain(&real).chain(&shown) {
        data.extend(unit.to_le_bytes());
    }
    let file = std::fs::OpenOptions::new()
        .write(true)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(dir)?;
    let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
    let mut returned = 0;
    // SAFETY: the handle is open and `data` is a buffer of `length` bytes. Nothing is read back.
    unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            FSCTL_SET_REPARSE_POINT,
            Some(data.as_ptr().cast()),
            length,
            None,
            0,
            Some(&mut returned),
            None,
        )
    }
    .ctx("FSCTL_SET_REPARSE_POINT")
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
    fn who_can_change_a_program() {
        let system = system_exe("cmd.exe");
        if system_exe("wineboot.exe").exists() {
            eprintln!("skipped: Wine has no complete file security");
            return;
        }
        assert!(only_admins_change(&system).unwrap());
        // Everybody may write to this folder.
        let own = std::env::temp_dir().join(format!("linor-own-{}", std::process::id()));
        std::fs::write(&own, "1").unwrap();
        assert!(!only_admins_change(&own).unwrap());
        std::fs::remove_file(&own).unwrap();
        assert!(only_admins_change(&own).is_err());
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
    fn junction_moves_between_directories() {
        let base = std::env::temp_dir().join(format!("linor-link-{}", std::process::id()));
        let (link, a, b) = (base.join("Mening papkam"), base.join("a"), base.join("b"));
        for (dir, text) in [(&a, "A"), (&b, "B")] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("f"), text).unwrap();
        }
        remove_junction(&link).unwrap();
        // Something else has the name already: it is kept beside the link.
        std::fs::create_dir(&link).unwrap();
        std::fs::write(link.join("own"), "1").unwrap();
        for (dir, text) in [(&a, "A"), (&b, "B")] {
            set_junction(&link, dir).unwrap();
            assert!(!is_plain_dir(&link).unwrap());
            assert_eq!(std::fs::read_to_string(link.join("f")).unwrap(), text);
        }
        assert!(base.join("Mening papkam (2)").join("own").exists());
        assert!(!base.join("Mening papkam (3)").exists());
        remove_junction(&link).unwrap();
        assert!(!link.exists() && a.join("f").exists() && b.join("f").exists());
        std::fs::create_dir(&link).unwrap();
        remove_junction(&link).unwrap();
        assert!(link.exists());
        std::fs::remove_dir_all(&base).unwrap();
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
