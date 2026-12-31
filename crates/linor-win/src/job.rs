//! Installers without a window: the whole tree of processes is waited for and, when it hangs, ended.

use crate::error::{Ctx, Result};
use crate::proc::system_dir;
use crate::util::{wide, OwnedHandle};
use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
    QueryInformationJobObject, TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
};
use windows::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, ResumeThread, TerminateProcess, WaitForSingleObject,
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION,
    STARTUPINFOW,
};

const POLL: Duration = Duration::from_millis(100);

/// A started program with everything that it starts. Dropping it ends nothing: half an
/// installation is worse than one that nobody watches.
pub struct JobProcess {
    job: OwnedHandle,
    process: OwnedHandle,
}

/// The variables of this process with another folder for temporary files.
fn environment(tmp: &Path) -> Vec<u16> {
    let is_tmp = |name: &OsStr| ["TEMP", "TMP"].iter().any(|t| name.eq_ignore_ascii_case(t));
    let mut vars: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(name, _)| !is_tmp(name))
        .collect();
    vars.extend(["TEMP", "TMP"].map(|name| (name.into(), tmp.into())));
    // Windows looks variables up in an ordered block.
    vars.sort_by_key(|(name, _)| name.to_ascii_uppercase());
    let mut block = Vec::new();
    for (mut line, value) in vars {
        line.push("=");
        line.push(value);
        block.extend(wide(line));
    }
    block.push(0);
    block
}

impl JobProcess {
    /// `args` is the rest of the command line. The temporary files go to `tmp`, because students
    /// can write to the usual folder of SYSTEM and could put a library there.
    pub fn start(exe: &Path, args: &str, tmp: &Path) -> Result<Self> {
        // SAFETY: a new job without a name; the handle is owned by the wrapper.
        let job = OwnedHandle(unsafe { CreateJobObjectW(None, PCWSTR::null()) }.ctx("job")?);
        let app = wide(exe);
        let mut line = wide(format!("\"{}\" {args}", exe.display()).trim_end());
        let (dir, env) = (wide(system_dir()), environment(tmp));
        let startup = STARTUPINFOW {
            cb: u32::try_from(size_of::<STARTUPINFOW>()).unwrap_or(0),
            ..Default::default()
        };
        let mut info = PROCESS_INFORMATION::default();
        // SAFETY: every string is zero-terminated and outlives the call; the environment block
        // ends with two zeros; no handles are inherited.
        unsafe {
            CreateProcessW(
                PCWSTR(app.as_ptr()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                // Suspended: it must not start a child outside of the job.
                CREATE_NO_WINDOW | CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT,
                Some(env.as_ptr().cast()),
                PCWSTR(dir.as_ptr()),
                &startup,
                &mut info,
            )
        }
        .ctx("CreateProcessW")?;
        let (process, thread) = (OwnedHandle(info.hProcess), OwnedHandle(info.hThread));
        // SAFETY: both handles are open.
        if let Err(e) = unsafe { AssignProcessToJobObject(job.0, process.0) } {
            // SAFETY: the process has not run yet.
            let _ = unsafe { TerminateProcess(process.0, 1) };
            return Err(e).ctx("AssignProcessToJobObject");
        }
        // SAFETY: the thread is suspended and its handle is open.
        unsafe { ResumeThread(thread.0) };
        Ok(Self { job, process })
    }

    /// Processes of the tree that still run.
    fn active(&self) -> Result<u32> {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: the buffer is exactly one structure of the asked kind.
        unsafe {
            QueryInformationJobObject(
                Some(self.job.0),
                JobObjectBasicAccountingInformation,
                (&raw mut info).cast(),
                u32::try_from(size_of_val(&info)).unwrap_or(0),
                None,
            )
        }
        .ctx("QueryInformationJobObject")?;
        Ok(info.ActiveProcesses)
    }

    fn end(&self) -> Result<()> {
        // SAFETY: the job is open.
        unsafe { TerminateJobObject(self.job.0, 1) }.ctx("TerminateJobObject")
    }

    /// The exit code of the first process, after the whole tree has ended. `None`: the first
    /// process has not ended within `limit`, and the tree was ended. What the first process leaves
    /// behind gets `rest`: an uninstaller goes on in a copy of itself, but a program that was
    /// started at the end of its installation must not stay open with the rights of SYSTEM.
    pub fn wait(self, limit: Duration, rest: Duration) -> Result<Option<i32>> {
        let start = Instant::now();
        // SAFETY: the handle is owned by `self`.
        while unsafe { WaitForSingleObject(self.process.0, 100) } != WAIT_OBJECT_0 {
            if start.elapsed() >= limit {
                self.end()?;
                return Ok(None);
            }
        }
        let first = Instant::now();
        while self.active()? > 0 {
            if first.elapsed() >= rest {
                self.end()?;
                break;
            }
            std::thread::sleep(POLL);
        }
        let mut code = 0u32;
        // SAFETY: the process has ended and its handle is open.
        unsafe { GetExitCodeProcess(self.process.0, &mut code) }.ctx("GetExitCodeProcess")?;
        Ok(Some(code.cast_signed()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proc::system_exe;

    fn cmd(line: &str) -> JobProcess {
        let tmp = std::env::temp_dir();
        JobProcess::start(&system_exe("cmd.exe"), line, &tmp).unwrap()
    }

    #[test]
    fn the_code_and_the_folder_come_through() {
        let s = Duration::from_secs;
        assert_eq!(cmd("/c exit 7").wait(s(30), s(5)).unwrap(), Some(7));
        let tmp = std::env::temp_dir().join(format!("linor-job-{}", std::process::id()));
        std::fs::create_dir(&tmp).unwrap();
        let run = JobProcess::start(&system_exe("cmd.exe"), "/c echo 1> %TEMP%\\a", &tmp);
        assert_eq!(run.unwrap().wait(s(30), s(5)).unwrap(), Some(0));
        assert!(tmp.join("a").exists());
        std::fs::remove_dir_all(&tmp).unwrap();
        let missing = Path::new(r"C:\no\such\setup.exe");
        assert!(JobProcess::start(missing, "", &std::env::temp_dir()).is_err());
    }

    #[test]
    fn the_whole_tree_is_waited_for_and_ended() {
        let ms = Duration::from_millis;
        // The first process ends at once, its child runs for about two seconds.
        let start = Instant::now();
        let run = cmd("/c start /b ping -n 3 127.0.0.1");
        assert_eq!(run.wait(ms(30_000), ms(30_000)).unwrap(), Some(0));
        assert!(start.elapsed() >= ms(1_500), "{:?}", start.elapsed());

        // Both limits; `active` is asked through another handle of the same job.
        for (line, code) in [
            ("/c ping -n 60 127.0.0.1", None),
            ("/c start /b ping -n 60 127.0.0.1", Some(0)),
        ] {
            let start = Instant::now();
            assert_eq!(cmd(line).wait(ms(500), ms(500)).unwrap(), code, "{line}");
            assert!(start.elapsed() < ms(20_000), "{line}");
        }
        let run = cmd("/c start /b ping -n 60 127.0.0.1");
        run.end().unwrap();
        std::thread::sleep(ms(500));
        assert_eq!(run.active().unwrap(), 0);
    }
}
