//! Information about other processes, and handles of started ones.

use crate::error::{Ctx, Result};
use crate::net::port_holders;
use crate::paths::data_dir;
use crate::proc::system_dir;
use crate::util::{from_wide, OwnedHandle};
use linor_core::policy::is_protected;
use std::path::{Path, PathBuf};
use windows::core::PWSTR;
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::Security::{
    GetTokenInformation, IsWellKnownSid, TokenElevation, TokenUser, WinLocalSystemSid,
    TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{
    SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, TerminateProcess,
    WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};

/// A process started by this program. The open handle keeps the PID from being reused.
#[derive(Debug)]
pub struct ChildProcess {
    pub(crate) handle: OwnedHandle,
    pub(crate) pid: u32,
}

impl ChildProcess {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn is_running(&self) -> bool {
        // SAFETY: the handle is owned by `self`.
        unsafe { WaitForSingleObject(self.handle.0, 0) != WAIT_OBJECT_0 }
    }

    pub fn kill(&self) -> Result<()> {
        if !self.is_running() {
            return Ok(());
        }
        // SAFETY: the handle is owned by `self`.
        unsafe { TerminateProcess(self.handle.0, 1) }.ctx("TerminateProcess")
    }
}

fn open_process(
    pid: u32,
    access: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS,
) -> Result<OwnedHandle> {
    // SAFETY: plain call; the returned handle is owned by the wrapper.
    let handle = unsafe { OpenProcess(access, false, pid) }.ctx("OpenProcess")?;
    Ok(OwnedHandle(handle))
}

pub fn process_exe_path(pid: u32) -> Result<PathBuf> {
    let process = open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut buf = vec![0u16; 32_768];
    let mut len = 32_768u32;
    // SAFETY: `buf` has room for `len` characters.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .ctx("QueryFullProcessImageNameW")?;
    Ok(PathBuf::from(String::from_utf16_lossy(
        &buf[..len as usize],
    )))
}

fn open_token(process: HANDLE) -> Result<OwnedHandle> {
    let mut token = HANDLE::default();
    // SAFETY: `token` receives the new handle, owned by the wrapper afterwards.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ctx("OpenProcessToken")?;
    Ok(OwnedHandle(token))
}

/// The process runs as LocalSystem.
pub fn process_is_system(pid: u32) -> Result<bool> {
    let process = open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let token = open_token(process.0)?;
    // `u64` elements give the alignment that TOKEN_USER needs.
    let mut buf = [0u64; 32];
    let mut len = 0u32;
    // SAFETY: the buffer is larger than TOKEN_USER with the longest SID (68 bytes); the SID
    // pointer inside it stays valid while `buf` lives.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            256,
            &mut len,
        )
        .ctx("GetTokenInformation")?;
        let user = &*buf.as_ptr().cast::<TOKEN_USER>();
        Ok(IsWellKnownSid(user.User.Sid, WinLocalSystemSid).as_bool())
    }
}

/// This process has administrator rights.
pub fn is_elevated() -> Result<bool> {
    // SAFETY: the pseudo handle needs no closing.
    let token = open_token(unsafe { GetCurrentProcess() })?;
    let mut elevation = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    // SAFETY: the buffer is exactly one TOKEN_ELEVATION.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            u32::try_from(size_of::<TOKEN_ELEVATION>()).unwrap_or(4),
            &mut len,
        )
    }
    .ctx("GetTokenInformation")?;
    Ok(elevation.TokenIsElevated != 0)
}

pub fn session_of(pid: u32) -> Result<u32> {
    let mut session = 0;
    // SAFETY: `session` receives the result.
    unsafe { ProcessIdToSessionId(pid, &mut session) }.ctx("ProcessIdToSessionId")?;
    Ok(session)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// File name of the program.
    pub name: String,
}

pub fn list_processes() -> Result<Vec<Process>> {
    // SAFETY: plain call; the snapshot handle is owned by the wrapper.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .ctx("CreateToolhelp32Snapshot")?;
    let snapshot = OwnedHandle(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0),
        ..Default::default()
    };
    let mut out = Vec::new();
    // SAFETY: `entry.dwSize` is set and the snapshot is open.
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while more {
        out.push(Process {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            name: from_wide(&entry.szExeFile),
        });
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    Ok(out)
}

/// The browser that started a native messaging host: `edge` or `chrome`. Some versions start
/// it through the command interpreter. `None`: something else has started it.
pub fn browser_of(pid: u32) -> Option<&'static str> {
    let list = list_processes().unwrap_or_default();
    let mut current = pid;
    for _ in 0..3 {
        let parent = list
            .iter()
            .find(|p| p.pid == current)
            .and_then(|own| list.iter().find(|p| p.pid == own.parent));
        match parent {
            Some(p) if p.name.eq_ignore_ascii_case("cmd.exe") => current = p.pid,
            Some(p) if p.name.eq_ignore_ascii_case("msedge.exe") => return Some("edge"),
            Some(p) if p.name.eq_ignore_ascii_case("chrome.exe") => return Some("chrome"),
            _ => break,
        }
    }
    None
}

fn kill_pid(pid: u32) -> Result<()> {
    let process = open_process(pid, PROCESS_TERMINATE)?;
    // SAFETY: the handle was opened with terminate rights.
    unsafe { TerminateProcess(process.0, 1) }.ctx("TerminateProcess")
}

/// Windows or Linor needs this program: its name is protected and an ordinary user cannot
/// have put the file there.
fn is_needed(name: &str, path: &Path) -> bool {
    let below = |root: PathBuf| {
        let root = root.to_string_lossy().to_lowercase() + "\\";
        root.len() > 1 && path.to_string_lossy().to_lowercase().starts_with(&root)
    };
    let programs = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"];
    is_protected(&name.to_lowercase())
        && (system_dir().parent().is_some_and(|dir| below(dir.into()))
            || below(data_dir())
            || programs
                .iter()
                .filter_map(std::env::var_os)
                .any(|dir| below(dir.into())))
}

/// Programs of one session with their file names, without the ones that must not be ended.
pub fn session_programs(session: u32) -> Result<Vec<Process>> {
    let mut list = list_processes()?;
    list.retain(|p| {
        // Only a protected name needs the slower look at the file. A process without a path
        // belongs to Windows.
        session_of(p.pid).is_ok_and(|s| s == session)
            && (!is_protected(&p.name.to_lowercase())
                || process_exe_path(p.pid).is_ok_and(|path| !is_needed(&p.name, &path)))
    });
    Ok(list)
}

/// Terminates the process if its file still has this name: the number may already belong to
/// another process. Returns whether it was ended.
pub fn kill_named(pid: u32, name: &str) -> Result<bool> {
    let process = open_process(pid, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION)?;
    // The open handle keeps the number from being used again.
    let path = process_exe_path(pid)?;
    let same = path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name));
    if !same || is_needed(name, &path) {
        return Ok(false);
    }
    // SAFETY: the handle was opened with terminate rights.
    unsafe { TerminateProcess(process.0, 1) }.ctx("TerminateProcess")?;
    Ok(true)
}

/// Ends the programs of the logged-on users that hold `port`. Services and Windows itself are left
/// alone. Returns the names.
pub fn free_port(port: u16) -> Result<Vec<String>> {
    let holders = port_holders(port)?;
    let mut ended = Vec::new();
    for Process { pid, name, .. } in list_processes()? {
        // Services have the session 0.
        let of_a_user = holders.contains(&pid) && session_of(pid).is_ok_and(|s| s != 0);
        if of_a_user && pid != std::process::id() && kill_named(pid, &name)? {
            ended.push(name);
        }
    }
    Ok(ended)
}

/// Terminates the programs called `names` whose files are inside `dir`. Returns their count.
pub fn stop_programs_in(dir: &Path, names: &[&str]) -> Result<usize> {
    let prefix = dir.to_string_lossy().to_lowercase() + "\\";
    let mut stopped = 0;
    for Process { pid, name, .. } in list_processes()? {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            continue;
        }
        // A process that ended meanwhile has no path.
        let Ok(path) = process_exe_path(pid) else {
            continue;
        };
        if path.to_string_lossy().to_lowercase().starts_with(&prefix) {
            tracing::info!(pid, name, "stopping an old process");
            match kill_pid(pid) {
                Ok(()) => stopped += 1,
                Err(e) => tracing::error!(pid, "cannot stop: {e}"),
            }
        }
    }
    Ok(stopped)
}

/// DLLs are loaded only from System32 from now on.
pub fn restrict_dll_search() -> Result<()> {
    // SAFETY: plain call that changes a process-wide setting.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .ctx("SetDefaultDllDirectories")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_process() {
        let pid = std::process::id();
        let exe = std::env::current_exe().unwrap();
        let path = process_exe_path(pid).unwrap();
        assert_eq!(path.file_name(), exe.file_name());
        let name = exe.file_name().unwrap().to_string_lossy().into_owned();
        let listed = list_processes().unwrap();
        assert!(listed.iter().any(|p| p.pid == pid && p.name == name));
        assert_eq!(browser_of(pid), None);
        process_is_system(pid).unwrap();
        is_elevated().unwrap();
        session_of(pid).unwrap();
        assert!(process_exe_path(0xFFFF_FFF0).is_err());
        let system = system_dir();
        for (name, path, needed) in [
            ("svchost.exe", system.join("svchost.exe"), true),
            (
                "SearchHost.exe",
                system.with_file_name("SystemApps").join("SearchHost.exe"),
                true,
            ),
            ("svchost.exe", r"C:\Users\Student\svchost.exe".into(), false),
            ("notepad.exe", system.join("notepad.exe"), false),
            (
                "linor-agent.exe",
                data_dir().join("bin").join("linor-agent.exe"),
                true,
            ),
            ("linor-game.exe", r"D:\linor-game.exe".into(), false),
        ] {
            assert_eq!(is_needed(name, &path), needed, "{path:?}");
        }
        let session = session_programs(session_of(pid).unwrap()).unwrap();
        assert!(session.iter().any(|p| p.pid == pid));
        // Another name: this test goes on.
        assert!(!kill_named(pid, "other.exe").unwrap());
    }
}
