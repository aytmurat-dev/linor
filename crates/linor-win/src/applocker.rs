//! AppLocker: the policy of this computer and its events (5.6.6, 5.6.8, 5.6.10).

use crate::error::{Result, WinError};
use crate::proc::{ps_quote, run_json, run_powershell};
use linor_core::applocker::{build_xml, AppEvents, EventMarks};
use linor_core::policy::base::ApplockerMode;
use serde::Deserialize;
use std::path::Path;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(60);
/// Gives the rules of `$file` to Windows, which checks programs against prepared files and not
/// against the registry. Measured on GitHub (B-1): the service does not prepare new rules by itself
/// for two minutes after its start, and rules that are written before it runs, or in its first
/// seconds, count as prepared although they are not. Then new rules stop nothing, and old ones
/// stay in force after they were removed. So the prepared file is looked at, and the rules are
/// written again until it is new.
///
/// Only SYSTEM may start the program that prepares them, but Linor is removed by an
/// administrator, hence the task.
const SET_RULES: &str = r"
$name = 'LinorAppLocker'
$system = [Environment]::SystemDirectory
$time = { (Get-Item ($system + '\AppLocker\Exe.AppLocker') -ErrorAction SilentlyContinue).LastWriteTimeUtc }
$run = New-ScheduledTaskAction -Execute ($system + '\appidpolicyconverter.exe')
$set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
Start-Service AppIDSvc
$old = & $time
$null = Register-ScheduledTask -TaskName $name -Action $run -Settings $set -User 'S-1-5-18' -Force
try {
  $watch = [Diagnostics.Stopwatch]::StartNew()
  while ($true) {
    Set-AppLockerPolicy -XmlPolicy $file
    Start-ScheduledTask -TaskName $name
    do {
      Start-Sleep -Milliseconds 200
      $code = (Get-ScheduledTaskInfo -TaskName $name).LastTaskResult
      # 267011: it has not started yet, 267009: it runs.
    } while (($code -eq 267011 -or $code -eq 267009) -and $watch.Elapsed.TotalSeconds -lt 30)
    if ((& $time) -ne $old) { break }
    if ($watch.Elapsed.TotalSeconds -ge 30) { throw ('the rules are not prepared: ' + $code) }
    Start-Sleep 1
  }
} finally { Unregister-ScheduledTask -TaskName $name -Confirm:$false }";
/// Events of one log that are read at once; the rest waits for the next time.
const READ_MAX: u32 = 200;

/// Replaces the local policy. `file` is only used on the way; `before` keeps the policy of the
/// school until `clear`.
pub fn apply(xml: &str, file: &Path, before: &Path) -> Result<()> {
    std::fs::write(file, xml)?;
    let [path, before] = [file, before].map(|p| ps_quote(&p.display().to_string()));
    let script = format!(
        "$now = Get-AppLockerPolicy -Local -Xml\n\
         if ($now -match '<File' -and $now -notmatch 'Description=\"Linor\"') \
         {{ [IO.File]::WriteAllText({before}, $now) }}\n\
         $file = {path}\n\
         {SET_RULES}"
    );
    run_powershell(&script, TIMEOUT)?;
    Ok(())
}

/// Removes the policy of Linor and gives the one of the school back. A policy that somebody else
/// has made meanwhile stays.
pub fn clear(before: &Path) -> Result<()> {
    let before = ps_quote(&before.display().to_string());
    let off = ps_quote(&build_xml(ApplockerMode::Off, &[], false));
    let script = format!(
        "if ((Get-AppLockerPolicy -Local -Xml) -match 'Description=\"Linor\"') {{\n\
         $file = [IO.Path]::GetTempFileName()\n\
         try {{\n\
         if (Test-Path -LiteralPath {before}) {{ Copy-Item -LiteralPath {before} $file }}\n\
         else {{ [IO.File]::WriteAllText($file, {off}) }}\n\
         {SET_RULES}\n\
         }} finally {{ Remove-Item -LiteralPath $file }} }}\n\
         Remove-Item -LiteralPath {before} -ErrorAction SilentlyContinue"
    );
    run_powershell(&script, TIMEOUT)?;
    Ok(())
}

#[derive(Deserialize)]
struct Row {
    id: u64,
    path: String,
}

fn read(log: &str, ids: [u32; 2], after: Option<u64>) -> Result<Vec<Row>> {
    let log = ps_quote(log);
    let [a, b] = ids;
    let query = match after {
        // The oldest of the new ones come first, so none is skipped.
        Some(id) => format!(
            "-Oldest -MaxEvents {READ_MAX} -FilterXPath \
             '*[System[(EventID={a} or EventID={b}) and EventRecordID>{id}]]'"
        ),
        None => "-MaxEvents 1".into(),
    };
    let script = format!(
        "try {{ $found = @(Get-WinEvent -LogName {log} {query}) }} catch {{\n\
         if ($_.FullyQualifiedErrorId -notlike 'NoMatchingEventsFound*') {{ throw }}\n\
         $found = @()\n\
         }}\n\
         ConvertTo-Json -Compress @($found | ForEach-Object {{\n\
         $data = ([xml]$_.ToXml()).Event.UserData.RuleAndFileData\n\
         $path = if ($data.FullFilePath) {{ $data.FullFilePath }} else {{ $data.FilePath }}\n\
         @{{ id = $_.RecordId; path = [string]$path }}\n\
         }})"
    );
    run_json(&script, TIMEOUT)
}

/// Programs and scripts that were stopped, or would be, since `after`. Without `after` only
/// the current end of the logs is found.
pub fn events(after: Option<EventMarks>) -> Result<AppEvents> {
    const LOGS: [(&str, [u32; 2]); 2] = [
        ("Microsoft-Windows-AppLocker/EXE and DLL", [8003, 8004]),
        ("Microsoft-Windows-AppLocker/MSI and Script", [8006, 8007]),
    ];
    let mut out = AppEvents::default();
    for (n, (log, ids)) in LOGS.into_iter().enumerate() {
        let rows = read(log, ids, after.map(|marks| marks[n]))
            .map_err(|e| WinError::Other(format!("{log}: {e}")))?;
        let before = after.map_or(0, |marks| marks[n]);
        out.marks[n] = rows.iter().map(|row| row.id).fold(before, u64::max);
        if after.is_some() {
            out.paths.extend(rows.into_iter().map(|row| row.path));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proc::system_exe;

    #[test]
    fn events_are_read_from_the_end() {
        if system_exe("wineboot.exe").exists() {
            eprintln!("skipped: Wine has no PowerShell");
            return;
        }
        let start = events(None).unwrap();
        assert!(start.paths.is_empty());
        let later = events(Some(start.marks)).unwrap();
        assert!(later.marks[0] >= start.marks[0] && later.marks[1] >= start.marks[1]);
        // Everything that the logs still have.
        let all = events(Some([0, 0])).unwrap();
        assert!(all.paths.iter().all(|path| path.contains('\\')), "{all:?}");
    }

    /// Changes the policy of the computer, so it runs only on a disposable one.
    #[test]
    fn policy_is_applied_and_only_ours_is_removed() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("skipped: changes the AppLocker policy of this computer");
            return;
        }
        let text = || {
            let script = "Get-AppLockerPolicy -Local -Xml";
            run_powershell(script, TIMEOUT).unwrap().stdout
        };
        let file = std::env::temp_dir().join(format!("linor-al-{}.xml", std::process::id()));
        let before = file.with_extension("before");
        // What Windows really follows.
        let prepared = || {
            let file = system_exe(r"AppLocker\Exe.AppLocker");
            std::fs::metadata(file).and_then(|m| m.modified()).ok()
        };
        let xml = build_xml(ApplockerMode::Audit, &[r"D:\O‘quv\".into()], false);

        // The folder of Linor is in the rules of the school too.
        let (ours, school) = ("Description=\"Linor\"", "Description=\"School\"");
        let other = xml.replace(ours, school);
        let old = prepared();
        apply(&other, &file, &before).unwrap();
        assert!(prepared().is_some() && prepared() != old);
        clear(&before).unwrap();
        assert!(text().contains(school), "{}", text());

        apply(&xml, &file, &before).unwrap();
        let now = text();
        assert!(now.contains(ours) && now.contains("AuditOnly"), "{now}");
        assert!(now.contains(r"D:\O‘quv\"), "{now}");

        let old = prepared();
        clear(&before).unwrap();
        assert_ne!(prepared(), old);
        let now = text();
        assert!(!now.contains(ours) && now.contains(school), "{now}");
        assert!(!before.exists());
        std::fs::remove_file(&file).unwrap();
    }
}
