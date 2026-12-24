//! Unified Write Filter: the state through CIM, the changes through `uwfmgr.exe` (3.4).

use crate::error::Result;
use crate::proc::{ps_quote, run_hidden, run_json, run_powershell, system_exe, CmdOutput};
use crate::registry;
use linor_core::consts::{REG_HIBERBOOT, REG_HIBERBOOT_BEFORE, REG_KEY, REG_POWER, UWF_BOOT_FIX};
use linor_core::freeze::{UwfCmd, UwfRaw, UwfStatus};
use std::path::Path;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(60);

/// Without the Windows feature the classes do not exist; any other error is reported.
const STATUS: &str = r"
$ns = 'root\standardcimv2\embedded'
try { $filter = Get-CimInstance -Namespace $ns -ClassName UWF_Filter }
catch [Microsoft.Management.Infrastructure.CimException] {
  if ([string]$_.Exception.NativeErrorCode -notin 'InvalidClass', 'InvalidNamespace') { throw }
  $filter = $null
}
if (-not $filter) { ConvertTo-Json -Compress @{ filter = $null } } else {
  ConvertTo-Json -Compress -Depth 4 ([ordered]@{
    filter = $filter | Select-Object CurrentEnabled, NextEnabled
    volumes = @(Get-CimInstance -Namespace $ns -ClassName UWF_Volume |
      Select-Object CurrentSession, DriveLetter, Protected)
    overlay = Get-CimInstance -Namespace $ns -ClassName UWF_Overlay |
      Select-Object -First 1 OverlayConsumption
    configs = @(Get-CimInstance -Namespace $ns -ClassName UWF_OverlayConfig |
      Select-Object CurrentSession, Type, MaximumSize)
    servicing = @(Get-CimInstance -Namespace $ns -ClassName UWF_Servicing |
      Select-Object CurrentSession, ServicingEnabled)
  })
}";

pub fn status() -> Result<UwfStatus> {
    let raw: UwfRaw = run_json(STATUS, TIMEOUT)?;
    Ok(raw.into())
}

fn uwfmgr(args: &[&str]) -> Result<CmdOutput> {
    run_hidden(&system_exe("uwfmgr.exe"), args, TIMEOUT)
}

pub fn run(cmd: &UwfCmd) -> Result<()> {
    for line in cmd.args() {
        let args: Vec<&str> = line.iter().map(String::as_str).collect();
        let out = uwfmgr(&args)?;
        if out.code != 0 && !excluded_already(cmd) {
            out.check("uwfmgr.exe")?;
        }
    }
    Ok(())
}

/// Adding an exclusion twice may be reported as an error.
fn excluded_already(cmd: &UwfCmd) -> bool {
    let (list, wanted): (&[&str], _) = match cmd {
        UwfCmd::FileExclusion(path) => (&["file", "get-exclusions", "C:"], path),
        UwfCmd::RegistryExclusion(key) => (&["registry", "get-exclusions"], key),
        _ => return false,
    };
    uwfmgr(list).is_ok_and(|out| listed(&out.stdout, wanted))
}

/// `uwfmgr` prints UTF-16 or the code page of the console, so zero bytes are ignored. Paths
/// are printed with or without the name of the disk.
fn listed(output: &str, wanted: &str) -> bool {
    let lower = |s: &str| s.replace('\0', "").to_lowercase();
    let wanted = lower(wanted);
    let wanted = wanted.strip_prefix("c:").unwrap_or(&wanted);
    lower(output).lines().any(|l| l.trim().ends_with(wanted))
}

/// Settings of Windows that a frozen computer needs (3.5.1): no fast startup, because then a
/// shutdown would keep the overlay, and the repair of the start when it is needed.
pub fn prepare_windows() -> Result<()> {
    let hiberboot = registry::get_dword(REG_POWER, REG_HIBERBOOT)?;
    if registry::get_dword(REG_KEY, REG_HIBERBOOT_BEFORE)?.is_none() {
        // Windows has it on when nothing is written.
        registry::set_dword(REG_KEY, REG_HIBERBOOT_BEFORE, hiberboot.unwrap_or(1))?;
    }
    if hiberboot != Some(0) {
        registry::set_dword(REG_POWER, REG_HIBERBOOT, 0)?;
    }
    if UWF_BOOT_FIX == "bootstatuspolicy" {
        let args = ["/set", "{default}", "bootstatuspolicy", "ignoreallfailures"];
        run_hidden(&system_exe("bcdedit.exe"), &args, TIMEOUT)?.check("bcdedit.exe")?;
    }
    Ok(())
}

/// Puts back what `prepare_windows` found.
pub fn restore_windows() -> Result<()> {
    if let Some(before) = registry::get_dword(REG_KEY, REG_HIBERBOOT_BEFORE)? {
        registry::set_dword(REG_POWER, REG_HIBERBOOT, before)?;
    }
    Ok(())
}

/// Deletes the shortcuts with these names from the common desktop.
pub fn remove_desktop_shortcuts(names: &[String]) -> Result<()> {
    let names: Vec<String> = names
        .iter()
        .map(|n| ps_quote(&format!("{n}.lnk")))
        .collect();
    let script = format!(
        "$desktop = [Environment]::GetFolderPath('CommonDesktopDirectory')\n\
         foreach ($name in @({})) {{\n\
           $file = Join-Path $desktop $name\n\
           if (Test-Path -LiteralPath $file) {{ Remove-Item -LiteralPath $file -Force }}\n\
         }}",
        names.join(", ")
    );
    run_powershell(&script, TIMEOUT)?;
    Ok(())
}

/// Puts a shortcut to `target` on the desktop of every user. `WScript.Shell` knows only the
/// characters of the system code page, so the file is made in `tmp` and renamed on its way.
pub fn desktop_shortcut(target: &Path, name: &str, tmp: &Path) -> Result<()> {
    let file = tmp.join("shortcut.lnk");
    let quote = |path: &Path| ps_quote(&path.display().to_string());
    let script = format!(
        "$link = (New-Object -ComObject WScript.Shell).CreateShortcut({file})\n\
         $link.TargetPath = {target}\n\
         $link.Save()\n\
         $desktop = [Environment]::GetFolderPath('CommonDesktopDirectory')\n\
         Move-Item -LiteralPath {file} -Destination (Join-Path $desktop {name}) -Force",
        file = quote(&file),
        target = quote(target),
        name = ps_quote(&format!("{name}.lnk")),
    );
    run_powershell(&script, TIMEOUT)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusion_list() {
        let list = "Excluded files:\r\n    \\ProgramData\\Linor\\Student\r\n  C:\\LinorData \r\n";
        assert!(listed(list, r"C:\ProgramData\Linor\Student"));
        assert!(listed(list, r"c:\linordata"));
        assert!(!listed(list, r"C:\Linor"));
        assert!(!listed(list, r"C:\Program Files\Windows Defender"));
    }

    #[test]
    fn a_computer_without_the_feature() {
        if system_exe("wineboot.exe").exists() {
            eprintln!("skipped: Wine has no PowerShell");
            return;
        }
        // Computers of the tests do not have the feature.
        assert!(!status().unwrap().feature_enabled);
    }
}
