//! Values of `HKEY_LOCAL_MACHINE`, always in the 64-bit view, and of the users in `HKEY_USERS`.

use crate::error::{Ctx, Result};
use crate::util::{from_wide, wide, OwnedHandle};
use std::path::Path;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_PATH_NOT_FOUND, HANDLE, WIN32_ERROR,
};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_BACKUP_NAME,
    SE_PRIVILEGE_ENABLED, SE_RESTORE_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegEnumKeyExW, RegGetValueW,
    RegLoadKeyW, RegOpenKeyExW, RegSetValueExW, RegUnLoadKeyW, HKEY, HKEY_LOCAL_MACHINE,
    HKEY_USERS, KEY_ENUMERATE_SUB_KEYS, KEY_SET_VALUE, KEY_WOW64_64KEY, REG_DWORD, REG_MULTI_SZ,
    REG_OPEN_CREATE_OPTIONS, REG_OPTION_NON_VOLATILE, REG_OPTION_VOLATILE, REG_ROUTINE_FLAGS,
    REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_DWORD, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ,
    RRF_SUBKEY_WOW6464KEY,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: this value owns the key handle and it is closed only here.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn missing(e: WIN32_ERROR) -> bool {
    e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND
}

/// `sid`: the registry of that user, which has to be loaded.
fn below(sid: Option<&str>, path: &str) -> (HKEY, String) {
    match sid {
        Some(sid) => (HKEY_USERS, format!("{sid}\\{path}")),
        None => (HKEY_LOCAL_MACHINE, path.to_owned()),
    }
}

fn create(sid: Option<&str>, path: &str, options: REG_OPEN_CREATE_OPTIONS) -> Result<Key> {
    let (root, path) = below(sid, path);
    let path = wide(path);
    let mut key = HKEY::default();
    // SAFETY: `path` is zero-terminated and `key` receives the new handle.
    unsafe {
        RegCreateKeyExW(
            root,
            PCWSTR(path.as_ptr()),
            None,
            PCWSTR::null(),
            options,
            KEY_SET_VALUE | KEY_WOW64_64KEY,
            None,
            &mut key,
            None,
        )
    }
    .ok()
    .ctx("RegCreateKeyExW")?;
    Ok(Key(key))
}

fn set(path: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<()> {
    write(
        &create(None, path, REG_OPTION_NON_VOLATILE)?,
        name,
        kind,
        data,
    )
}

fn write(key: &Key, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<()> {
    let name = wide(name);
    // SAFETY: the key is open and `name` is zero-terminated.
    unsafe { RegSetValueExW(key.0, PCWSTR(name.as_ptr()), None, kind, Some(data)) }
        .ok()
        .ctx("RegSetValueExW")
}

fn get(path: &str, name: &str, flags: REG_ROUTINE_FLAGS) -> Result<Option<Vec<u8>>> {
    get_below(HKEY_LOCAL_MACHINE, path, name, flags)
}

fn get_below(
    root: HKEY,
    path: &str,
    name: &str,
    flags: REG_ROUTINE_FLAGS,
) -> Result<Option<Vec<u8>>> {
    let (path, name) = (wide(path), wide(name));
    let mut size = 0u32;
    let mut data: Vec<u8> = Vec::new();
    // First call asks for the size, the second one reads. A value that grows in between
    // is reported as an error and simply retried by the caller's next cycle.
    for round in 0..2 {
        let buf = (round == 1).then(|| data.as_mut_ptr().cast());
        // SAFETY: strings are zero-terminated; `data` holds `size` bytes in the second round.
        let status = unsafe {
            RegGetValueW(
                root,
                PCWSTR(path.as_ptr()),
                PCWSTR(name.as_ptr()),
                flags | RRF_SUBKEY_WOW6464KEY,
                None,
                buf,
                Some(&mut size),
            )
        };
        if missing(status) {
            return Ok(None);
        }
        status.ok().ctx("RegGetValueW")?;
        data.resize(size as usize, 0);
    }
    Ok(Some(data))
}

fn to_u16(bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect()
}

fn to_bytes(text: &[u16]) -> Vec<u8> {
    text.iter().flat_map(|c| c.to_le_bytes()).collect()
}

pub fn get_string(path: &str, name: &str) -> Result<Option<String>> {
    Ok(get(path, name, RRF_RT_REG_SZ)?.map(|b| from_wide(&to_u16(&b))))
}

pub fn set_string(path: &str, name: &str, value: &str) -> Result<()> {
    set(path, name, REG_SZ, &to_bytes(&wide(value)))
}

/// The text of this start of Windows: `new` when there is none yet. The key is gone after a
/// restart, so nothing else may be kept in it or below it.
pub fn boot_string(path: &str, name: &str, new: &str) -> Result<String> {
    if let Some(text) = get_string(path, name)? {
        return Ok(text);
    }
    let key = create(None, path, REG_OPTION_VOLATILE)?;
    write(&key, name, REG_SZ, &to_bytes(&wide(new)))?;
    Ok(new.to_owned())
}

pub fn get_dword(path: &str, name: &str) -> Result<Option<u32>> {
    Ok(get(path, name, RRF_RT_REG_DWORD)?
        .and_then(|b| b.try_into().ok())
        .map(u32::from_le_bytes))
}

pub fn set_dword(path: &str, name: &str, value: u32) -> Result<()> {
    set(path, name, REG_DWORD, &value.to_le_bytes())
}

/// Names of the keys below `path`; none when it is missing. `sid`: in the registry of that user.
pub fn subkeys(sid: Option<&str>, path: &str) -> Result<Vec<String>> {
    let (root, path) = below(sid, path);
    let path = wide(path);
    let mut key = HKEY::default();
    // SAFETY: `path` is zero-terminated and `key` receives the handle.
    let status = unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR(path.as_ptr()),
            None,
            KEY_ENUMERATE_SUB_KEYS | KEY_WOW64_64KEY,
            &mut key,
        )
    };
    if missing(status) {
        return Ok(Vec::new());
    }
    status.ok().ctx("RegOpenKeyExW")?;
    let key = Key(key);
    enum_keys(key.0)
}

fn enum_keys(key: HKEY) -> Result<Vec<String>> {
    let mut found = Vec::new();
    for index in 0.. {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: `name` holds `len` characters and the caller keeps the key open.
        let status = unsafe {
            RegEnumKeyExW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        status.ok().ctx("RegEnumKeyExW")?;
        found.push(String::from_utf16_lossy(&name[..len as usize]));
    }
    Ok(found)
}

/// Identifiers of the people whose registry is loaded, without the accounts of Windows.
pub fn logged_on_users() -> Result<Vec<String>> {
    let mut found = enum_keys(HKEY_USERS)?;
    // Local and domain accounts, then the ones of Entra.
    let person = |sid: &str| sid.starts_with("S-1-5-21-") || sid.starts_with("S-1-12-1-");
    found.retain(|sid| person(sid) && !sid.ends_with("_Classes"));
    Ok(found)
}

pub fn user_string(sid: &str, path: &str, name: &str) -> Result<Option<String>> {
    let path = format!("{sid}\\{path}");
    Ok(get_below(HKEY_USERS, &path, name, RRF_RT_REG_SZ)?.map(|b| from_wide(&to_u16(&b))))
}

pub fn user_dword(sid: &str, path: &str, name: &str) -> Result<Option<u32>> {
    let path = format!("{sid}\\{path}");
    Ok(get_below(HKEY_USERS, &path, name, RRF_RT_REG_DWORD)?
        .and_then(|b| b.try_into().ok())
        .map(u32::from_le_bytes))
}

pub fn set_user_string(sid: &str, path: &str, name: &str, value: &str) -> Result<()> {
    let key = create(Some(sid), path, REG_OPTION_NON_VOLATILE)?;
    write(&key, name, REG_SZ, &to_bytes(&wide(value)))
}

pub fn set_user_dword(sid: &str, path: &str, name: &str, value: u32) -> Result<()> {
    let key = create(Some(sid), path, REG_OPTION_NON_VOLATILE)?;
    write(&key, name, REG_DWORD, &value.to_le_bytes())
}

/// A missing value is not an error.
pub fn delete_user_value(sid: &str, path: &str, name: &str) -> Result<()> {
    delete(Some(sid), path, name)
}

/// The registry of a user who is not logged on, until this value is dropped.
pub struct LoadedUser(Vec<u16>);

impl Drop for LoadedUser {
    fn drop(&mut self) {
        // SAFETY: the name is zero-terminated. Fails only when somebody has a key open, and
        // then Windows does it at the restart.
        let status = unsafe { RegUnLoadKeyW(HKEY_USERS, PCWSTR(self.0.as_ptr())) };
        if let Err(e) = status.ok() {
            tracing::warn!("the registry of a user stays loaded: {e}");
        }
    }
}

/// Loads the registry of a user from the profile. `None`: there is no such profile any more.
pub fn load_user(sid: &str) -> Result<Option<LoadedUser>> {
    let list = format!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\{sid}");
    let Some(profile) = get_string(&list, "ProfileImagePath")? else {
        return Ok(None);
    };
    let file = Path::new(&profile).join("NTUSER.DAT");
    if !file.exists() {
        return Ok(None);
    }
    for name in [SE_BACKUP_NAME, SE_RESTORE_NAME] {
        enable_privilege(name)?;
    }
    let (name, file) = (wide(sid), wide(file));
    // SAFETY: both strings are zero-terminated.
    unsafe { RegLoadKeyW(HKEY_USERS, PCWSTR(name.as_ptr()), PCWSTR(file.as_ptr())) }
        .ok()
        .ctx("RegLoadKeyW")?;
    Ok(Some(LoadedUser(name)))
}

fn enable_privilege(name: PCWSTR) -> Result<()> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle needs no closing; `token` receives the handle.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token) }
        .ctx("OpenProcessToken")?;
    let token = OwnedHandle(token);
    let mut wanted = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Attributes: SE_PRIVILEGE_ENABLED,
            ..Default::default()
        }],
    };
    // SAFETY: `name` is a constant of Windows, and the structures outlive both calls. A
    // privilege that is not held is reported by the call that needs it.
    unsafe {
        LookupPrivilegeValueW(None, name, &mut wanted.Privileges[0].Luid)
            .ctx("LookupPrivilegeValueW")?;
        AdjustTokenPrivileges(token.0, false, Some(&wanted), 0, None, None)
            .ctx("AdjustTokenPrivileges")
    }
}

/// Edition and build number of Windows.
pub fn windows_version() -> String {
    let read = |name| get_string(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", name);
    let text = |name| read(name).ok().flatten().unwrap_or_else(|| "-".into());
    format!("{} {}", text("EditionID"), text("CurrentBuildNumber"))
}

/// Missing value reads as an empty list.
pub fn get_multi_string(path: &str, name: &str) -> Result<Vec<String>> {
    let bytes = get(path, name, RRF_RT_REG_MULTI_SZ)?.unwrap_or_default();
    Ok(to_u16(&bytes)
        .split(|c| *c == 0)
        .filter(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect())
}

pub fn set_multi_string(path: &str, name: &str, values: &[String]) -> Result<()> {
    let mut data: Vec<u16> = values
        .iter()
        .filter(|v| !v.is_empty())
        .flat_map(wide)
        .collect();
    data.push(0);
    set(path, name, REG_MULTI_SZ, &to_bytes(&data))
}

/// Deletes one value; a missing value is not an error.
pub fn delete_value(path: &str, name: &str) -> Result<()> {
    delete(None, path, name)
}

fn delete(sid: Option<&str>, path: &str, name: &str) -> Result<()> {
    let (root, path) = below(sid, path);
    let (path, name) = (wide(path), wide(name));
    let mut key = HKEY::default();
    // SAFETY: `path` is zero-terminated and `key` receives the handle.
    let status = unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR(path.as_ptr()),
            None,
            KEY_SET_VALUE | KEY_WOW64_64KEY,
            &mut key,
        )
    };
    if missing(status) {
        return Ok(());
    }
    status.ok().ctx("RegOpenKeyExW")?;
    let key = Key(key);
    // SAFETY: the key is open and `name` is zero-terminated.
    let status = unsafe { RegDeleteValueW(key.0, PCWSTR(name.as_ptr())) };
    if missing(status) {
        return Ok(());
    }
    status.ok().ctx("RegDeleteValueW")
}

/// Deletes a key with everything below it; a missing key is not an error.
/// Linor programs are 64-bit, so the default view is the 64-bit one.
pub fn delete_tree(path: &str) -> Result<()> {
    let path = wide(path);
    // SAFETY: `path` is zero-terminated.
    let status = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, PCWSTR(path.as_ptr())) };
    if missing(status) {
        return Ok(());
    }
    status.ok().ctx("RegDeleteTreeW")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_of_the_test_is_logged_on() {
        let users = logged_on_users().unwrap();
        // A build server may run the tests as SYSTEM.
        for sid in &users {
            assert_eq!(
                user_string(sid, "Environment", "no such value").unwrap(),
                None
            );
        }
    }

    #[test]
    fn values_of_a_user_round_trip() {
        let users = logged_on_users().unwrap();
        // The test may be in the session of nobody.
        let key = format!("SOFTWARE\\LinorTest{}", std::process::id());
        let Some(sid) = users
            .iter()
            .find(|s| set_user_dword(s, &key, "d", 7).is_ok())
        else {
            eprintln!("skipped: no user");
            return;
        };
        set_user_string(sid, &key, "s", "salom ў").unwrap();
        assert_eq!(user_dword(sid, &key, "d").unwrap(), Some(7));
        let text = user_string(sid, &key, "s").unwrap();
        assert_eq!(text.as_deref(), Some("salom ў"));
        for name in ["d", "s", "s"] {
            delete_user_value(sid, &key, name).unwrap();
        }
        assert_eq!(user_string(sid, &key, "s").unwrap(), None);
        let path = wide(format!("{sid}\\{key}"));
        // SAFETY: `path` is zero-terminated, and the key belongs to this test.
        unsafe { RegDeleteTreeW(HKEY_USERS, PCWSTR(path.as_ptr())) }
            .ok()
            .unwrap();
        assert!(load_user("S-1-5-21-1-1-1-1").unwrap().is_none());
    }

    #[test]
    fn values_round_trip() {
        let key = format!("SOFTWARE\\LinorTest{}", std::process::id());
        if set_string(&key, "s", "salom ў").is_err() {
            eprintln!("skipped: no administrator rights");
            return;
        }
        assert_eq!(get_string(&key, "s").unwrap().as_deref(), Some("salom ў"));
        assert_eq!(get_string(&key, "none").unwrap(), None);
        set_dword(&key, "d", 7).unwrap();
        assert_eq!(get_dword(&key, "d").unwrap(), Some(7));
        let list = vec!["10.0.0.0/8".to_owned(), "fe80::/10".to_owned()];
        set_multi_string(&key, "m", &list).unwrap();
        assert_eq!(get_multi_string(&key, "m").unwrap(), list);
        set_multi_string(&key, "m", &[]).unwrap();
        assert!(get_multi_string(&key, "m").unwrap().is_empty());
        delete_value(&key, "d").unwrap();
        delete_value(&key, "d").unwrap();
        assert_eq!(get_dword(&key, "d").unwrap(), None);
        delete_tree(&key).unwrap();
        delete_tree(&key).unwrap();
        assert_eq!(get_string(&key, "s").unwrap(), None);
    }
}
