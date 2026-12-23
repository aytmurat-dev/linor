//! Hidden command-line programs.

use crate::error::{Result, WinError};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::de::DeserializeOwned;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmdOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl CmdOutput {
    /// Turns a non-zero exit code into an error.
    pub fn check(self, program: &str) -> Result<Self> {
        if self.code == 0 {
            return Ok(self);
        }
        Err(WinError::Command {
            program: program.to_owned(),
            code: self.code,
            output: format!("{}{}", self.stdout.trim(), self.stderr.trim()),
        })
    }
}

/// `C:\Windows\System32`, asked from the system and not from the environment.
pub fn system_dir() -> PathBuf {
    let mut buf = [0u16; 260];
    // SAFETY: the buffer length is passed by the slice.
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if len == 0 || len > buf.len() {
        return PathBuf::from(r"C:\Windows\System32");
    }
    PathBuf::from(String::from_utf16_lossy(&buf[..len]))
}

/// Full path of a system program. SYSTEM processes never search `PATH`.
pub fn system_exe(name: &str) -> PathBuf {
    system_dir().join(name)
}

fn read_all(mut pipe: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = pipe.read_to_end(&mut out);
        out
    })
}

/// Runs a program without a console window and collects its output.
pub fn run_hidden(exe: &Path, args: &[&str], timeout: Duration) -> Result<CmdOutput> {
    let mut child = Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().map(read_all);
    let stderr = child.stderr.take().map(read_all);
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(WinError::Timeout(exe.display().to_string()));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let text = |reader: Option<JoinHandle<Vec<u8>>>| {
        let bytes = reader.and_then(|r| r.join().ok()).unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    Ok(CmdOutput {
        code: status.code().unwrap_or(-1),
        stdout: text(stdout),
        stderr: text(stderr),
    })
}

/// Runs a PowerShell script. The script is passed encoded, so no quoting is needed.
/// Only an error that stops the script is a failure: without the last line PowerShell also
/// returns 1 when an ignored error happens to come last.
pub fn run_powershell(script: &str, timeout: Duration) -> Result<CmdOutput> {
    let full = format!(
        "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; \
         [Console]::OutputEncoding=[Text.Encoding]::UTF8\n{script}\nexit 0"
    );
    let bytes: Vec<u8> = full.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let encoded = STANDARD.encode(bytes);
    run_hidden(
        &system_exe(r"WindowsPowerShell\v1.0\powershell.exe"),
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encoded,
        ],
        timeout,
    )?
    .check("powershell.exe")
}

/// Runs a script that prints one JSON value (`ConvertTo-Json -Compress`).
pub fn run_json<T: DeserializeOwned>(script: &str, timeout: Duration) -> Result<T> {
    let out = run_powershell(script, timeout)?;
    serde_json::from_str(out.stdout.trim())
        .map_err(|e| WinError::Other(format!("PowerShell output: {e}")))
}

/// Quotes a value as a PowerShell single-quoted string.
pub fn ps_quote(value: &str) -> String {
    // PowerShell also treats the typographic quotes as string delimiters.
    let mut out = String::from("'");
    for c in value.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_code_and_timeout() {
        let cmd = system_exe("cmd.exe");
        let out = run_hidden(&cmd, &["/c", "echo hi& exit 3"], Duration::from_secs(20)).unwrap();
        assert_eq!((out.code, out.stdout.trim()), (3, "hi"));
        assert!(out.check("cmd").is_err());
        let slow = run_hidden(
            &cmd,
            &["/c", "ping -n 20 127.0.0.1"],
            Duration::from_millis(300),
        );
        assert!(matches!(slow, Err(WinError::Timeout(_))));
    }

    #[test]
    fn powershell_fails_only_when_the_script_stops() {
        if system_exe("wineboot.exe").exists() {
            eprintln!("skipped: Wine has no PowerShell");
            return;
        }
        let run = |script| run_powershell(script, Duration::from_secs(60));
        assert!(run("Get-Item C:\\linor-missing -ErrorAction SilentlyContinue").is_ok());
        assert!(run("Get-Item C:\\linor-missing").is_err());
        assert!(run("throw 'x'").is_err());
        let json = |script| run_json::<Vec<u32>>(script, Duration::from_secs(60));
        assert_eq!(json("ConvertTo-Json -Compress @(5)").unwrap(), [5]);
        assert!(json("'x'").is_err());
    }

    #[test]
    fn powershell_quoting() {
        assert_eq!(ps_quote("a'b"), "'a''b'");
        assert_eq!(ps_quote("a\u{2019}b"), "'a\u{2019}\u{2019}b'");
    }
}
