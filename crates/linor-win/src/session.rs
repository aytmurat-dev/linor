//! The interactive session and processes started inside it from the service.

use crate::error::{Ctx, Result, WinError};
use crate::process::ChildProcess;
use crate::util::{from_wide, sid_string, wide, OwnedHandle};
use linor_core::restrict::ActiveUser;
use std::path::Path;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, IsWellKnownSid, SecurityImpersonation,
    SetTokenInformation, TokenGroups, TokenPrimary, TokenSessionId, TokenUser,
    WinBuiltinAdministratorsSid, TOKEN_ALL_ACCESS, TOKEN_GROUPS, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::RemoteDesktop::{
    WTSFreeMemory, WTSGetActiveConsoleSessionId, WTSLogoffSession, WTSQuerySessionInformationW,
    WTSQueryUserToken, WTSUserName,
};
use windows::Win32::System::Threading::{
    CreateProcessAsUserW, GetCurrentProcess, OpenProcessToken, CREATE_UNICODE_ENVIRONMENT,
    PROCESS_INFORMATION, STARTUPINFOW,
};

const NO_SESSION: u32 = 0xFFFF_FFFF;
/// Variables that would let a user replace the browser engine of the student UI.
const BLOCKED_VARS: [&str; 3] = [
    "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
    "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER",
    "WEBVIEW2_USER_DATA_FOLDER",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveSession {
    pub id: u32,
    pub user: String,
}

/// The console session, when a user is logged on to it.
pub fn active_session() -> Option<ActiveSession> {
    // SAFETY: no arguments.
    let id = unsafe { WTSGetActiveConsoleSessionId() };
    if id == NO_SESSION {
        return None;
    }
    let mut text = PWSTR::null();
    let mut bytes = 0u32;
    // SAFETY: both output pointers are valid; the buffer is freed below.
    unsafe { WTSQuerySessionInformationW(None, id, WTSUserName, &mut text, &mut bytes) }.ok()?;
    if text.is_null() {
        return None;
    }
    // SAFETY: the call returned `bytes` bytes of UTF-16 text at `text`, released only after
    // the copy.
    let user = unsafe {
        let user = from_wide(std::slice::from_raw_parts(text.0, bytes as usize / 2));
        WTSFreeMemory(text.0.cast());
        user
    };
    (!user.is_empty()).then_some(ActiveSession { id, user })
}

/// Registry name of the user of the active session. Only SYSTEM may ask.
pub fn active_user_sid() -> Result<Option<String>> {
    Ok(active_user()?.map(|user| user.sid))
}

/// The user of the active session. Only SYSTEM may ask.
pub fn active_user() -> Result<Option<ActiveUser>> {
    let Some(active) = active_session() else {
        return Ok(None);
    };
    let mut token = HANDLE::default();
    // SAFETY: `token` receives the handle, owned by the wrapper afterwards.
    unsafe { WTSQueryUserToken(active.id, &mut token) }.ctx("WTSQueryUserToken")?;
    let token = OwnedHandle(token);
    Ok(Some(ActiveUser {
        sid: user_of(&token)?,
        admin: is_admin(&token)?,
    }))
}

/// Looks through all the groups: in the token of an administrator with User Account Control the
/// group is there "for denying only", which `CheckTokenMembership` does not count.
fn is_admin(token: &OwnedHandle) -> Result<bool> {
    let mut len = 0u32;
    // SAFETY: only the size is asked for; the call fails then by design.
    let _ = unsafe { GetTokenInformation(token.0, TokenGroups, None, 0, &mut len) };
    // `u64` elements give the alignment that TOKEN_GROUPS needs.
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    let size = u32::try_from(buf.len() * 8).unwrap_or(0);
    // SAFETY: `buf` has `size` bytes. After a success it holds TOKEN_GROUPS with `GroupCount`
    // entries, whose SIDs are in the same buffer.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenGroups,
            Some(buf.as_mut_ptr().cast()),
            size,
            &mut len,
        )
        .ctx("GetTokenInformation")?;
        let groups = buf.as_ptr().cast::<TOKEN_GROUPS>();
        let first = (&raw const (*groups).Groups).cast();
        let list: &[windows::Win32::Security::SID_AND_ATTRIBUTES] =
            std::slice::from_raw_parts(first, (*groups).GroupCount as usize);
        Ok(list
            .iter()
            .any(|g| IsWellKnownSid(g.Sid, WinBuiltinAdministratorsSid).as_bool()))
    }
}

/// Registry name of the user of this process.
pub fn own_sid() -> Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle needs no closing; `token` receives the handle.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .ctx("OpenProcessToken")?;
    user_of(&OwnedHandle(token))
}

fn user_of(token: &OwnedHandle) -> Result<String> {
    // `u64` elements give the alignment that TOKEN_USER needs.
    let mut buf = [0u64; 32];
    let mut len = 0u32;
    // SAFETY: the buffer is larger than TOKEN_USER with the longest SID; the SID pointer inside
    // it stays valid while `buf` lives.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            256,
            &mut len,
        )
        .ctx("GetTokenInformation")?;
        sid_string((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

pub fn logoff(session: u32) -> Result<()> {
    // SAFETY: plain call with a session number.
    unsafe { WTSLogoffSession(None, session, false) }.ctx("WTSLogoffSession")
}

/// Quotes one argument by the rules of `CommandLineToArgvW`.
fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_owned();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        if c == '\\' {
            slashes += 1;
        } else {
            if c == '"' {
                // Double the backslashes before a quote and escape the quote itself.
                out.push_str(&"\\".repeat(slashes + 1));
            }
            slashes = 0;
        }
        out.push(c);
    }
    out.push_str(&"\\".repeat(slashes));
    out.push('"');
    out
}

fn command_line(exe: &Path, args: &[&str]) -> Vec<u16> {
    let mut line = quote_arg(&exe.display().to_string());
    for arg in args {
        line.push(' ');
        line.push_str(&quote_arg(arg));
    }
    wide(line)
}

fn primary_copy(token: &OwnedHandle) -> Result<OwnedHandle> {
    let mut copy = HANDLE::default();
    // SAFETY: `token` is open and `copy` receives the new handle.
    unsafe {
        DuplicateTokenEx(
            token.0,
            TOKEN_ALL_ACCESS,
            None,
            SecurityImpersonation,
            TokenPrimary,
            &mut copy,
        )
    }
    .ctx("DuplicateTokenEx")?;
    Ok(OwnedHandle(copy))
}

fn spawn(
    token: &OwnedHandle,
    exe: &Path,
    args: &[&str],
    env: Option<&[u16]>,
) -> Result<ChildProcess> {
    let app = wide(exe);
    let mut line = command_line(exe, args);
    let dir = wide(crate::proc::system_dir());
    let mut desktop = wide("winsta0\\default");
    let startup = STARTUPINFOW {
        cb: u32::try_from(size_of::<STARTUPINFOW>()).unwrap_or(0),
        lpDesktop: PWSTR(desktop.as_mut_ptr()),
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();
    // SAFETY: every string is zero-terminated and outlives the call; the environment block
    // ends with two zeros; no handles are inherited.
    unsafe {
        CreateProcessAsUserW(
            Some(token.0),
            PCWSTR(app.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_UNICODE_ENVIRONMENT,
            env.map(|e| e.as_ptr().cast()),
            PCWSTR(dir.as_ptr()),
            &startup,
            &mut info,
        )
    }
    .ctx("CreateProcessAsUserW")?;
    drop(OwnedHandle(info.hThread));
    Ok(ChildProcess {
        handle: OwnedHandle(info.hProcess),
        pid: info.dwProcessId,
    })
}

/// Starts a program as LocalSystem inside a user session. The environment is the caller's.
pub fn spawn_as_system_in_session(exe: &Path, args: &[&str], session: u32) -> Result<ChildProcess> {
    let mut own = HANDLE::default();
    // SAFETY: the pseudo handle needs no closing; `own` receives the token.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut own) }
        .ctx("OpenProcessToken")?;
    let token = primary_copy(&OwnedHandle(own))?;
    // SAFETY: TokenSessionId takes one u32.
    unsafe { SetTokenInformation(token.0, TokenSessionId, (&raw const session).cast(), 4) }
        .ctx("SetTokenInformation")?;
    spawn(&token, exe, args, None)
}

/// Starts a program as the user logged on to the session.
pub fn spawn_as_user(exe: &Path, args: &[&str], session: u32) -> Result<ChildProcess> {
    let mut user = HANDLE::default();
    // SAFETY: `user` receives the token.
    unsafe { WTSQueryUserToken(session, &mut user) }.ctx("WTSQueryUserToken")?;
    let token = primary_copy(&OwnedHandle(user))?;
    let env = user_environment(&token)?;
    spawn(&token, exe, args, Some(&env))
}

fn user_environment(token: &OwnedHandle) -> Result<Vec<u16>> {
    let mut block = std::ptr::null_mut();
    // SAFETY: `block` receives the environment, released below.
    unsafe { CreateEnvironmentBlock(&mut block, Some(token.0), false) }
        .ctx("CreateEnvironmentBlock")?;
    if block.is_null() {
        return Err(WinError::Other("empty environment block".into()));
    }
    let start = block.cast::<u16>().cast_const();
    let mut len = 0;
    // SAFETY: the block is a list of zero-terminated strings closed by an empty string, so
    // reading stops at the first pair of zeros.
    let copy = unsafe {
        while *start.add(len) != 0 || *start.add(len + 1) != 0 {
            len += 1;
        }
        let copy = std::slice::from_raw_parts(start, len + 2).to_vec();
        let _ = DestroyEnvironmentBlock(block);
        copy
    };
    Ok(filter_environment(&copy))
}

fn filter_environment(block: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(block.len());
    for entry in block.split(|c| *c == 0).filter(|e| !e.is_empty()) {
        let text = String::from_utf16_lossy(entry);
        let name = text.split('=').next().unwrap_or_default();
        if BLOCKED_VARS.iter().any(|v| v.eq_ignore_ascii_case(name)) {
            continue;
        }
        out.extend_from_slice(entry);
        out.push(0);
    }
    if out.is_empty() {
        out.push(0);
    }
    out.push(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_of_a_token_are_read() {
        let mut own = HANDLE::default();
        // SAFETY: the pseudo handle needs no closing; `own` receives the token.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut own) }.unwrap();
        let own = OwnedHandle(own);
        let admin = is_admin(&own).unwrap();
        let groups = crate::proc::run_hidden(
            &crate::proc::system_exe("whoami.exe"),
            &["/groups"],
            std::time::Duration::from_secs(30),
        );
        assert_eq!(admin, groups.unwrap().stdout.contains("S-1-5-32-544"));
    }

    #[test]
    fn argument_quoting() {
        assert_eq!(quote_arg("a"), "a");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg("a b"), "\"a b\"");
        assert_eq!(quote_arg("a\"b"), "\"a\\\"b\"");
        assert_eq!(quote_arg("a b\\"), "\"a b\\\\\"");
        assert_eq!(quote_arg("a\\\" b"), "\"a\\\\\\\" b\"");
    }

    #[test]
    fn webview_variables_are_removed() {
        let block: Vec<u16> = "=C:=C:\\\0A=1\0webview2_user_data_folder=x\0B=2\0\0"
            .encode_utf16()
            .collect();
        let got = String::from_utf16(&filter_environment(&block)).unwrap();
        assert_eq!(got, "=C:=C:\\\0A=1\0B=2\0\0");
        assert_eq!(filter_environment(&[0, 0]), [0, 0]);
    }
}
