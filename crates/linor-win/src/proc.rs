//! Hidden command-line programs.

use crate::error::{Result, WinError};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::de::DeserializeOwned;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use windows::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP};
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

/// Time for the rest of the output after the end of the program.
const LAST_OUTPUT: Duration = Duration::from_secs(5);

/// The thread ends with the pipe. A program that was started by the program may keep it open for
/// days, so nobody waits for the thread itself (V04C-08).
fn read_all(mut pipe: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut buf = [0; 8192];
        while let Ok(n @ 1..) = pipe.read(&mut buf) {
            if tx.send(buf[..n].to_vec()).is_err() {
                return;
            }
        }
    });
    rx
}

/// Everything until the end of the pipe or the deadline.
fn collect(pipe: Option<Receiver<Vec<u8>>>, deadline: Instant) -> String {
    let mut out = Vec::new();
    if let Some(pipe) = pipe {
        let left = || deadline.saturating_duration_since(Instant::now());
        while let Ok(part) = pipe.recv_timeout(left()) {
            out.extend(part);
        }
    }
    decode(out)
}

/// `sc.exe`, `icacls.exe` and `schtasks.exe` write in the code page of the console.
fn decode(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| {
        let bytes = e.into_bytes();
        // SAFETY: both slices carry their length.
        let len = unsafe { MultiByteToWideChar(CP_OEMCP, Default::default(), &bytes, None) };
        let mut wide = vec![0u16; usize::try_from(len).unwrap_or(0)];
        // SAFETY: as above.
        unsafe { MultiByteToWideChar(CP_OEMCP, Default::default(), &bytes, Some(&mut wide)) };
        String::from_utf16_lossy(&wide)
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
    let deadline = Instant::now() + LAST_OUTPUT;
    Ok(CmdOutput {
        code: status.code().unwrap_or(-1),
        stdout: collect(stdout, deadline),
        stderr: collect(stderr, deadline),
    })
}

/// Runs a PowerShell script. The script is passed encoded, so no quoting is needed.
/// Only an error that stops the script is a failure: without the last line PowerShell also
/// returns 1 when an ignored error happens to come last. The error is written as plain text:
/// PowerShell itself would write XML.
pub fn run_powershell(script: &str, timeout: Duration) -> Result<CmdOutput> {
    let full = format!(
        "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; \
         [Console]::OutputEncoding=[Text.Encoding]::UTF8\n\
         try {{\n{script}\n}} catch {{ [Console]::Error.WriteLine($_); exit 1 }}\nexit 0"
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
        // The program ends, and the one that it has started keeps the pipe.
        let start = Instant::now();
        let left = ["/c", "echo hi& start /b ping -n 20 127.0.0.1"];
        let out = run_hidden(&cmd, &left, Duration::from_secs(20)).unwrap();
        assert!(out.stdout.starts_with("hi"));
        assert!(start.elapsed() < Duration::from_secs(15));
        let slow = run_hidden(
            &cmd,
            &["/c", "ping -n 20 127.0.0.1"],
            Duration::from_millis(300),
        );
        assert!(matches!(slow, Err(WinError::Timeout(_))));
    }

    #[test]
    fn output_in_the_code_page_of_the_console() {
        assert_eq!(decode("ў".into()), "ў");
        assert_eq!(decode(b"a\xff".to_vec()).chars().count(), 2);
        assert!(!decode(b"a\xe0".to_vec()).contains('\u{fffd}'));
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
        let Err(WinError::Command { output, .. }) = run("throw 'xato: ў'") else {
            panic!("the script has stopped");
        };
        assert_eq!(output, "xato: ў");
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
