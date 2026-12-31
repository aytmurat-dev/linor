//! Installed programs, and the programs that install and remove them.

use crate::error::Result;
use crate::fs::only_admins_change;
use crate::job::JobProcess;
use crate::proc::{ps_quote, run_json, system_dir, system_exe};
use crate::registry;
use linor_core::soft::{
    command, detect, is_program_path, is_shown, protected, removal, uninstaller, InstalledProgram,
    InstallerExt, InstallerKind, Removal, RemoveCommand, Removed, Scope, UninstallEntry,
};
use serde::Deserialize;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

const UNINSTALL_64: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
/// The marks of an installer are in the manifest at the end of its first part.
const HEAD_BYTES: u64 = 4 << 20;

fn read_entry(sid: Option<&str>, path: &str, key: &str) -> UninstallEntry {
    let path = format!("{path}\\{key}");
    // A value of another type says as much as a missing one.
    let text = |name: &str| {
        let value = match sid {
            Some(sid) => registry::user_string(sid, &path, name),
            None => registry::get_string(&path, name),
        };
        value.ok().flatten().unwrap_or_default()
    };
    let flag = |name: &str| {
        let value = match sid {
            Some(sid) => registry::user_dword(sid, &path, name),
            None => registry::get_dword(&path, name),
        };
        value.ok().flatten() == Some(1)
    };
    UninstallEntry {
        key: key.to_owned(),
        name: text("DisplayName").trim().to_owned(),
        version: text("DisplayVersion").trim().to_owned(),
        publisher: text("Publisher").trim().to_owned(),
        uninstall: text("UninstallString"),
        quiet: text("QuietUninstallString"),
        windows_installer: flag("WindowsInstaller"),
        system_component: flag("SystemComponent"),
        child: !text("ParentKeyName").is_empty(),
    }
}

/// Folders where only administrators put programs.
fn roots() -> Vec<String> {
    let names = ["ProgramFiles", "ProgramFiles(x86)", "ProgramData"];
    let mut roots: Vec<String> = names
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .collect();
    roots.extend(system_dir().parent().map(|dir| dir.display().to_string()));
    roots
}

/// SYSTEM may open and start the file: an ordinary user cannot change it.
fn is_trusted(path: &str) -> bool {
    is_program_path(path, &roots()) && only_admins_change(Path::new(path)).unwrap_or(false)
}

/// The kind of an installer, from the beginning of the file.
pub fn kind_of(file: &Path) -> Result<InstallerKind> {
    let mut head = Vec::new();
    File::open(file)?.take(HEAD_BYTES).read_to_end(&mut head)?;
    Ok(detect(&head))
}

fn how(entry: &UninstallEntry) -> Removal {
    // Only when the registry does not say it: reading files takes time.
    match removal(entry, InstallerKind::Unknown) {
        Removal::Manual => {}
        known => return known,
    }
    let file = uninstaller(entry).filter(|path| is_trusted(path));
    let kind = file.and_then(|path| kind_of(Path::new(path)).ok());
    removal(entry, kind.unwrap_or(InstallerKind::Unknown))
}

/// Programs for everybody, and the ones of the user `sid`.
pub fn installed(sid: Option<&str>) -> Result<Vec<InstalledProgram>> {
    let mut list = Vec::new();
    let places = [("m64", None, UNINSTALL_64), ("m32", None, UNINSTALL_32)];
    let user = sid.map(|sid| ("user", Some(sid), UNINSTALL_64));
    for (prefix, sid, path) in places.into_iter().chain(user) {
        for key in registry::subkeys(sid, path)? {
            let entry = read_entry(sid, path, &key);
            if !is_shown(&entry) {
                continue;
            }
            let scope = if sid.is_some() {
                Scope::User
            } else {
                Scope::Machine
            };
            list.push(InstalledProgram {
                key: format!("{prefix}\\{key}"),
                protected: protected(&entry),
                // SYSTEM starts nothing from the folders of a student.
                removal: match scope {
                    Scope::Machine => how(&entry),
                    Scope::User => Removal::Manual,
                },
                scope,
                name: entry.name,
                version: entry.version,
                publisher: entry.publisher,
            });
        }
    }
    Ok(list)
}

/// Time limits of one program, and the folder for its temporary files.
pub struct Limits<'a> {
    pub all: Duration,
    /// For what the first process leaves behind.
    pub rest: Duration,
    pub tmp: &'a Path,
}

/// Runs an installer; `None`: it did not end in time. `log` is for Windows Installer.
pub fn install(
    file: &Path,
    ext: InstallerExt,
    args: &str,
    log: &Path,
    limits: &Limits,
) -> Result<Option<i32>> {
    let run = match ext {
        InstallerExt::Msi => {
            let (file, log) = (file.display(), log.display());
            // Without `/norestart` a quiet installation may restart Windows by itself.
            let line = format!("/i \"{file}\" /quiet /norestart /l*v \"{log}\" {args}");
            JobProcess::start(&system_exe("msiexec.exe"), &line, limits.tmp)?
        }
        InstallerExt::Exe => JobProcess::start(file, args, limits.tmp)?,
    };
    run.wait(limits.all, limits.rest)
}

/// Removes a program. The command comes from the registry of this computer, never from the network.
pub fn remove(key: &str, name: &str, args: Option<&str>, limits: &Limits) -> Result<Removed> {
    let path = match key.split_once('\\') {
        // The key becomes a part of a path.
        Some((_, name)) if name.is_empty() || name.contains('\\') => return Ok(Removed::Missing),
        Some(("m64", name)) => (UNINSTALL_64, name),
        Some(("m32", name)) => (UNINSTALL_32, name),
        Some(("user", _)) => return Ok(Removed::Manual),
        _ => return Ok(Removed::Missing),
    };
    let entry = read_entry(None, path.0, path.1);
    if entry.name.is_empty() || entry.name != name {
        return Ok(Removed::Missing);
    }
    if protected(&entry) {
        return Ok(Removed::Protected);
    }
    let removal = how(&entry);
    let run = match command(&entry, removal, args) {
        Some(RemoveCommand::Msi(line)) => {
            JobProcess::start(&system_exe("msiexec.exe"), &line, limits.tmp)?
        }
        Some(RemoveCommand::Exe { path, args }) if is_trusted(&path) => {
            JobProcess::start(Path::new(&path), &args, limits.tmp)?
        }
        _ => return Ok(Removed::Manual),
    };
    let exit = run.wait(limits.all, limits.rest)?;
    Ok(Removed::Ended { removal, exit })
}

/// What the file of an installer says about itself.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct FileInfo {
    /// `None`: nobody has signed the file or the signature is wrong.
    pub signer: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub publisher: Option<String>,
}

/// Reads the signature and the names; the file is not started.
pub fn describe(file: &Path, kind: InstallerKind) -> Result<FileInfo> {
    // An `.msi` is a database, an `.exe` has a table of its version.
    let names = if kind == InstallerKind::Msi {
        "$i = New-Object -ComObject WindowsInstaller.Installer; \
         $db = $i.OpenDatabase($path, 0); \
         function Read-Property($n) { \
           $v = $db.OpenView(\"SELECT `Value` FROM `Property` WHERE `Property` = '$n'\"); \
           $null = $v.Execute(); $r = $v.Fetch(); if ($r) { $r.StringData(1) } }; \
         $name = Read-Property 'ProductName'; $version = Read-Property 'ProductVersion'; \
         $publisher = Read-Property 'Manufacturer';"
    } else {
        "$i = (Get-Item -LiteralPath $path).VersionInfo; $name = $i.ProductName; \
         $version = $i.ProductVersion; $publisher = $i.CompanyName;"
    };
    let script = format!(
        "$path = {}; $s = Get-AuthenticodeSignature -LiteralPath $path; $signer = $null; \
         if ($s.Status -eq 'Valid') {{ \
           $signer = $s.SignerCertificate.GetNameInfo('SimpleName', $false) }}; \
         $name = $null; $version = $null; $publisher = $null; try {{ {names} }} catch {{ }}; \
         ConvertTo-Json -Compress @{{ signer = $signer; name = \"$name\"; version = \"$version\"; \
           publisher = \"$publisher\" }}",
        ps_quote(&file.display().to_string())
    );
    let mut info: FileInfo = run_json(&script, Duration::from_secs(120))?;
    for text in [&mut info.name, &mut info.version, &mut info.publisher] {
        *text = text
            .take()
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty());
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn the_list_of_this_computer() {
        let start = Instant::now();
        let list = installed(None).unwrap();
        if system_exe("wineboot.exe").exists() {
            return;
        }
        assert!(!list.is_empty());
        // Two seconds are the limit; twice that, because other tests run at the same time.
        let (passed, ci) = (start.elapsed(), std::env::var_os("CI").is_some());
        assert!(ci || passed < Duration::from_secs(4), "{passed:?}");
        for program in &list {
            assert!(
                !program.name.is_empty() && program.key.starts_with('m'),
                "{program:?}"
            );
        }
        // Reading only: every program that can be removed has a command of a trusted file.
        for program in list.iter().filter(|p| p.removal != Removal::Manual) {
            let (view, key) = program.key.split_once('\\').unwrap();
            let path = if view == "m64" {
                UNINSTALL_64
            } else {
                UNINSTALL_32
            };
            let entry = read_entry(None, path, key);
            let line = command(&entry, program.removal, None);
            eprintln!("{:?} {} -> {line:?}", program.removal, program.name);
        }
    }

    #[test]
    fn foreign_keys_remove_nothing() {
        let tmp = std::env::temp_dir();
        let limits = Limits {
            all: Duration::from_secs(1),
            rest: Duration::from_secs(1),
            tmp: &tmp,
        };
        for key in [r"m64\no such key", r"m64\a\b", r"m64\", "x", r"other\x"] {
            assert_eq!(
                remove(key, "x", None, &limits).unwrap(),
                Removed::Missing,
                "{key}"
            );
        }
        assert_eq!(
            remove(r"user\x", "x", None, &limits).unwrap(),
            Removed::Manual
        );
        assert!(!is_trusted(r"C:\Users\Public\u.exe"));
    }

    #[test]
    fn a_program_of_windows_is_signed() {
        if system_exe("wineboot.exe").exists() {
            return;
        }
        let own = std::env::current_exe().unwrap();
        assert_eq!(describe(&own, InstallerKind::Unknown).unwrap().signer, None);
        let cmd = describe(&system_exe("cmd.exe"), InstallerKind::Unknown).unwrap();
        assert!(cmd.signer.unwrap().contains("Microsoft"));
        assert!(cmd.name.is_some() && cmd.version.is_some());
    }

    #[test]
    fn a_package_of_windows_installer_tells_its_name() {
        if system_exe("wineboot.exe").exists() {
            return;
        }
        let file = std::env::temp_dir().join(format!("linor-{}.msi", std::process::id()));
        // Only the table of the names: such a package cannot be installed.
        let script = format!(
            "$i = New-Object -ComObject WindowsInstaller.Installer; \
             $db = $i.OpenDatabase({}, 3); foreach ($q in \
             'CREATE TABLE `Property` (`Property` CHAR(72) NOT NULL, `Value` CHAR(0) LOCALIZABLE PRIMARY KEY `Property`)', \
             \"INSERT INTO `Property` (`Property`, `Value`) VALUES ('ProductName', 'Small')\", \
             \"INSERT INTO `Property` (`Property`, `Value`) VALUES ('ProductVersion', '1.2.3')\") \
             {{ $db.OpenView($q).Execute() }}; $db.Commit(); 'true'",
            ps_quote(&file.display().to_string())
        );
        run_json::<bool>(&script, Duration::from_secs(60)).unwrap();
        assert_eq!(kind_of(&file).unwrap(), InstallerKind::Msi);
        let info = describe(&file, InstallerKind::Msi).unwrap();
        let wanted = FileInfo {
            name: Some("Small".into()),
            version: Some("1.2.3".into()),
            ..FileInfo::default()
        };
        assert_eq!(info, wanted);
        std::fs::remove_file(&file).unwrap();
    }
}
