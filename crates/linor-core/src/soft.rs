//! Programs of the student computers: the list, what installs and removes them, and the signed
//! orders of the administrator (Phase 10).

use crate::consts::{
    BUILD_TIME_MS, PERMIT_SKEW_MS, PRODUCT, SOFT_ARGS_MAX, SOFT_STEPS_MAX, SOFT_TARGETS_MAX,
};
use crate::crypto::Pk;
use crate::doc::{DocKind, SignedDoc};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use ts_rs::TS;
use uuid::Uuid;

/// Exit codes of Windows Installer; Burn returns them as well.
const MSI_UNKNOWN_PRODUCT: i32 = 1605;
const MSI_BUSY: i32 = 1618;
const MSI_REBOOT: [i32; 2] = [1641, 3010];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Machine,
    User,
}

/// How a program can be removed without a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Removal {
    Msi,
    Quiet,
    Nsis,
    Inno,
    Burn,
    /// The administrator has to know the parameters.
    #[serde(other)]
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct InstalledProgram {
    /// `m64\<key>`, `m32\<key>` or `user\<key>`.
    pub key: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub scope: Scope,
    pub removal: Removal,
    /// Linor and the parts of Windows: they are never removed.
    pub protected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InstallerKind {
    Msi,
    Nsis,
    Inno,
    Burn,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InstallerExt {
    Msi,
    Exe,
}

impl InstallerExt {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Msi => "msi",
            Self::Exe => "exe",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Step {
    Install {
        sha256: String,
        ext: InstallerExt,
        kind: InstallerKind,
        /// The whole parameters of an `.exe`; more parameters of an `.msi`.
        #[serde(default)]
        args: String,
        name: String,
        #[serde(default)]
        version: String,
        /// Exit codes that also mean success.
        #[serde(default)]
        ok_codes: Vec<i32>,
    },
    Remove {
        key: String,
        /// The key may belong to another program by now.
        name: String,
        /// Instead of the usual quiet parameters.
        #[serde(default)]
        args: Option<String>,
    },
}

impl Step {
    pub fn name(&self) -> &str {
        match self {
            Self::Install { name, .. } | Self::Remove { name, .. } => name,
        }
    }

    pub fn version(&self) -> &str {
        match self {
            Self::Install { version, .. } => version,
            Self::Remove { .. } => "",
        }
    }

    pub fn action(&self) -> &'static str {
        match self {
            Self::Install { .. } => "install",
            Self::Remove { .. } => "remove",
        }
    }
}

/// Order of the administrator, signed by the organization key itself: it starts programs with the
/// rights of SYSTEM, so the permit of a deputy is not enough.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftJob {
    pub job_id: Uuid,
    pub issued_ms: i64,
    pub targets: Vec<Pk>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running,
    Done,
    /// Done, but Windows has to be restarted.
    Reboot,
    Failed {
        /// One of the `FAIL_` codes.
        code: String,
        exit: Option<i32>,
    },
    Cancelled,
}

pub const FAIL_EXIT: &str = "exit";
/// The installer says that it is done, but the list of programs is the same.
pub const FAIL_NO_CHANGE: &str = "no_change";
pub const FAIL_STILL_THERE: &str = "still_there";
pub const FAIL_TIMEOUT: &str = "timeout";
/// The agent or Windows has stopped in the middle.
pub const FAIL_INTERRUPTED: &str = "interrupted";
pub const FAIL_MANUAL: &str = "manual";
pub const FAIL_PROTECTED: &str = "protected";
pub const FAIL_MISSING: &str = "missing";
/// The file is not there or is not the signed one.
pub const FAIL_FILE: &str = "file";
pub const FAIL_START: &str = "start";
/// The organization has another key now.
pub const FAIL_KEY: &str = "key";

impl JobState {
    pub fn failed(code: &str, exit: Option<i32>) -> Self {
        Self::Failed {
            code: code.to_owned(),
            exit,
        }
    }

    pub fn is_over(&self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }
}

/// Why a signed order is refused; the code goes to the application of the administrator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderError {
    NotOrg,
    BadDoc,
    OtherComputer,
    Clock,
}

impl OrderError {
    pub fn code(self) -> &'static str {
        match self {
            Self::NotOrg => "not_org",
            Self::BadDoc => "bad_doc",
            Self::OtherComputer => "other_computer",
            Self::Clock => "clock",
        }
    }
}

/// The document is signed by the organization key itself.
pub fn signed_by_org(doc: &SignedDoc, kind: DocKind, org_pk: &Pk) -> Result<(), OrderError> {
    if doc.kind != kind || doc.signer != *org_pk || !doc.verify_sig() {
        return Err(OrderError::NotOrg);
    }
    Ok(())
}

/// The order was signed about now. A computer whose clock is certainly wrong cannot tell.
pub fn is_recent(issued_ms: i64, now_ms: i64) -> bool {
    now_ms >= BUILD_TIME_MS && now_ms.abs_diff(issued_ms) <= PERMIT_SKEW_MS.unsigned_abs()
}

/// Checks a new order. The caller still has to look whether the number was used before.
pub fn check_job(
    doc: &SignedDoc,
    org_pk: &Pk,
    agent_pk: &Pk,
    now_ms: i64,
) -> Result<SoftJob, OrderError> {
    signed_by_org(doc, DocKind::SoftJob, org_pk)?;
    let job: SoftJob = doc.payload().map_err(|_| OrderError::BadDoc)?;
    let steps = 1..=SOFT_STEPS_MAX;
    if !steps.contains(&job.steps.len())
        || job.targets.len() > SOFT_TARGETS_MAX
        || !job.steps.iter().all(valid_step)
    {
        return Err(OrderError::BadDoc);
    }
    if !job.targets.contains(agent_pk) {
        return Err(OrderError::OtherComputer);
    }
    if !is_recent(job.issued_ms, now_ms) {
        return Err(OrderError::Clock);
    }
    Ok(job)
}

pub fn valid_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Parameters for one command line.
pub fn valid_args(args: &str) -> bool {
    args.len() <= SOFT_ARGS_MAX && !args.chars().any(char::is_control)
}

fn valid_step(step: &Step) -> bool {
    match step {
        Step::Install {
            sha256,
            ext,
            kind,
            args,
            ..
        } => {
            // The kind of an `.msi` decides how it is started.
            let same = (*ext == InstallerExt::Msi) == (*kind == InstallerKind::Msi);
            valid_sha256(sha256) && valid_args(args) && same
        }
        Step::Remove { args, .. } => args.as_deref().is_none_or(valid_args),
    }
}

// ---- kinds of installers ----

/// The kind of an installer or uninstaller, from the beginning of its file.
pub fn detect(bytes: &[u8]) -> InstallerKind {
    const OLE: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    if bytes.starts_with(OLE) {
        return InstallerKind::Msi;
    }
    if !bytes.starts_with(b"MZ") {
        return InstallerKind::Unknown;
    }
    // The marks are plain letters, so what is no text does not matter.
    let text = String::from_utf8_lossy(bytes);
    let has = |marks: [&str; 2]| marks.iter().any(|mark| text.contains(mark));
    // The name of a section, so it is near the beginning.
    if String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).contains(".wixburn") {
        InstallerKind::Burn
    } else if has(["JR.Inno.Setup", "Inno Setup Setup Data"]) {
        InstallerKind::Inno
    } else if has(["Nullsoft.NSIS", "NullsoftInst"]) {
        InstallerKind::Nsis
    } else {
        InstallerKind::Unknown
    }
}

/// Parameters that install without a window. `None`: nobody knows them.
pub fn quiet_install(kind: InstallerKind) -> Option<&'static str> {
    match kind {
        // `msi_line` has them.
        InstallerKind::Msi => Some(""),
        InstallerKind::Nsis => Some("/S"),
        InstallerKind::Inno => Some("/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-"),
        InstallerKind::Burn => Some("/quiet /norestart"),
        InstallerKind::Unknown => None,
    }
}

// ---- removing ----

/// One row of an `Uninstall` key of the registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UninstallEntry {
    /// Name of the key, often a GUID.
    pub key: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub uninstall: String,
    pub quiet: String,
    pub windows_installer: bool,
    pub system_component: bool,
    /// An update of another program.
    pub child: bool,
}

fn is_guid(text: &str) -> bool {
    text.len() == 38
        && text.starts_with('{')
        && text.ends_with('}')
        && Uuid::try_parse(&text[1..37]).is_ok()
}

fn find_guid(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    text.get(start..start + 38).filter(|g| is_guid(g))
}

/// Splits a command line of the registry. Many are written without quotes although the path has
/// spaces; then the program ends with the first `.exe`.
pub fn split_command(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if let Some(rest) = line.strip_prefix('"') {
        let (exe, args) = rest.split_once('"')?;
        return Some((exe, args.trim()));
    }
    let lower = line.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(".exe") {
        let end = from + at + 4;
        let rest = &line[end..];
        if rest.is_empty() || rest.starts_with([' ', '\t']) {
            return Some((&line[..end], rest.trim()));
        }
        from = end;
    }
    // `MsiExec /X{...}`
    let (exe, args) = line.split_once(' ').unwrap_or((line, ""));
    (!exe.is_empty()).then_some((exe, args.trim()))
}

fn file_name(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let name = name.to_ascii_lowercase();
    name.strip_suffix(".exe").map_or(name.clone(), Into::into)
}

/// The path of the uninstaller, when its kind has to be read from the file.
pub fn uninstaller(entry: &UninstallEntry) -> Option<&str> {
    split_command(&entry.uninstall).map(|(exe, _)| exe)
}

/// How the program is removed. `file` is the kind of the uninstaller, read from the file. Inno and
/// Burn are looked for first: their own quiet command may wait in a message or restart Windows.
pub fn removal(entry: &UninstallEntry, file: InstallerKind) -> Removal {
    let cached = r"\package cache\";
    if entry.windows_installer && is_guid(&entry.key) {
        Removal::Msi
    } else if entry.key.ends_with("_is1") || file == InstallerKind::Inno {
        Removal::Inno
    } else if entry.quiet.to_lowercase().contains(cached) || file == InstallerKind::Burn {
        Removal::Burn
    } else if !entry.quiet.is_empty() {
        Removal::Quiet
    } else if file == InstallerKind::Nsis {
        Removal::Nsis
    } else {
        Removal::Manual
    }
}

/// Programs that run whatever their parameters name, so their own place proves nothing.
const HOSTS: &[&str] = &[
    "cmd",
    "cscript",
    "mshta",
    "powershell",
    "pwsh",
    "regsvr32",
    "rundll32",
    "wscript",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoveCommand {
    /// `msiexec.exe` of Windows with these parameters.
    Msi(String),
    /// The caller has to check that students cannot change the file.
    Exe { path: String, args: String },
}

/// The command that removes the program without a window; `None`: only by hand. `args` are the
/// parameters of the administrator, used instead of the usual ones.
pub fn command(
    entry: &UninstallEntry,
    removal: Removal,
    args: Option<&str>,
) -> Option<RemoveCommand> {
    let msi = |guid: &str| {
        let more = args.unwrap_or_default();
        let line = format!("/X{guid} /quiet /norestart {more}");
        Some(RemoveCommand::Msi(line.trim_end().to_owned()))
    };
    if removal == Removal::Msi {
        return msi(&entry.key);
    }
    let quiet = matches!(removal, Removal::Quiet | Removal::Burn) && !entry.quiet.is_empty();
    let line = if quiet {
        &entry.quiet
    } else {
        &entry.uninstall
    };
    let (exe, own) = split_command(line)?;
    let name = file_name(exe);
    if name == "msiexec" {
        return msi(find_guid(own)?);
    }
    if HOSTS.contains(&name.as_str()) {
        return None;
    }
    let usual = match removal {
        Removal::Quiet => "",
        Removal::Inno => "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART",
        Removal::Nsis => "/S",
        Removal::Burn => "/uninstall /quiet /norestart",
        Removal::Msi | Removal::Manual => args?,
    };
    let mut line = own.to_owned();
    // The registry may already name some of them.
    let has = |word: &str| own.split(' ').any(|w| w.eq_ignore_ascii_case(word));
    for word in args.unwrap_or(usual).split(' ').filter(|word| !has(word)) {
        line.push(' ');
        line.push_str(word);
    }
    let args = line.trim().to_owned();
    Some(RemoveCommand::Exe {
        path: exe.to_owned(),
        args,
    })
}

/// A full path below one of the folders where only administrators put programs. The rights of the
/// file are checked apart.
pub fn is_program_path(path: &str, roots: &[String]) -> bool {
    let path = path.replace('/', "\\").to_lowercase();
    !path.split('\\').any(|part| part == ".." || part == ".")
        && roots.iter().any(|root| {
            let root = root.trim_end_matches('\\').to_lowercase() + "\\";
            root.len() > 3 && path.starts_with(&root)
        })
}

/// Linor itself, the browser engine it needs, hidden parts of Windows and drivers.
pub fn protected(entry: &UninstallEntry) -> bool {
    let name = entry.name.to_lowercase();
    let commands = format!("{} {}", entry.uninstall, entry.quiet).to_lowercase();
    let product = PRODUCT.to_lowercase();
    entry.system_component
        || name == product
        || name.starts_with(&format!("{product} "))
        || name.starts_with("microsoft edge")
        || ["dpinst", "pnputil", r"\driverstore\", "nvi2.dll"]
            .iter()
            .any(|mark| commands.contains(mark))
}

/// Rows that Windows does not show in its list either.
pub fn is_shown(entry: &UninstallEntry) -> bool {
    !entry.name.trim().is_empty() && !entry.child && !entry.system_component
}

// ---- names and versions ----

/// The name of a program without its version, so that all versions are one program:
/// `7-Zip 24.08 (x64)` is `7-Zip (x64)`.
pub fn title(name: &str, version: &str) -> String {
    let is_version = |word: &str| {
        let word = word.trim_matches(['(', ')', ',']);
        let number = word.trim_start_matches(['v', 'V']);
        word.eq_ignore_ascii_case("version")
            || (!version.is_empty() && word == version)
            || (number.contains('.') && number.split('.').all(is_number))
    };
    let words: Vec<&str> = name.split_whitespace().filter(|w| !is_version(w)).collect();
    let title = words.join(" ");
    let title = title.trim_end_matches([' ', '-', ',']);
    if title.is_empty() { name } else { title }.to_owned()
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// `None`: nobody can tell which one is newer.
pub fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    if a == b {
        return Some(Ordering::Equal);
    }
    let parts = |text: &str| -> Option<Vec<u64>> {
        let numbers = text.trim().trim_start_matches(['v', 'V']).split('.');
        let mut parts: Vec<u64> = numbers.map(|n| n.parse().ok()).collect::<Option<_>>()?;
        // 1.2 is 1.2.0.
        while parts.last() == Some(&0) {
            parts.pop();
        }
        Some(parts)
    };
    Some(parts(a)?.cmp(&parts(b)?))
}

// ---- results ----

/// What came of the start of an uninstaller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removed {
    /// No such row, or another program has this key now.
    Missing,
    Protected,
    /// Nobody knows how to remove it without a window, or a student can change its file.
    Manual,
    Ended {
        removal: Removal,
        /// `None`: not in time.
        exit: Option<i32>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Over(JobState),
    /// Another installation is running in Windows.
    Retry,
}

/// Names and versions of the list, to notice a change.
fn rows(list: &[InstalledProgram]) -> Vec<(&str, &str, &str)> {
    let mut rows: Vec<_> = list
        .iter()
        .map(|p| (&*p.key, &*p.name, &*p.version))
        .collect();
    rows.sort_unstable();
    rows
}

/// The program is in the list in this version.
pub fn is_present(list: &[InstalledProgram], name: &str, version: &str) -> bool {
    let name = name.to_lowercase();
    !name.is_empty()
        && !version.is_empty()
        && list.iter().any(|p| {
            let have = p.name.to_lowercase();
            let same = compare_versions(&p.version, version) == Some(Ordering::Equal);
            same && (have.contains(&name) || name.contains(&have))
        })
}

/// What an installer has done. Some programs return 0 after a failure, so the list of programs
/// decides as well; Windows Installer tells the truth.
pub fn install_outcome(
    step: &Step,
    exit: i32,
    before: &[InstalledProgram],
    after: &[InstalledProgram],
) -> Outcome {
    let Step::Install {
        kind,
        name,
        version,
        ok_codes,
        ..
    } = step
    else {
        return Outcome::Over(JobState::failed(FAIL_START, None));
    };
    let windows_installer = matches!(kind, InstallerKind::Msi | InstallerKind::Burn);
    if windows_installer && exit == MSI_BUSY {
        return Outcome::Retry;
    }
    let reboot = MSI_REBOOT.contains(&exit);
    if exit != 0 && !reboot && !ok_codes.contains(&exit) {
        return Outcome::Over(JobState::failed(FAIL_EXIT, Some(exit)));
    }
    let changed = rows(before) != rows(after);
    if *kind != InstallerKind::Msi && !changed && !is_present(after, name, version) {
        return Outcome::Over(JobState::failed(FAIL_NO_CHANGE, Some(exit)));
    }
    Outcome::Over(if reboot {
        JobState::Reboot
    } else {
        JobState::Done
    })
}

/// What an uninstaller has done; `there`: the row is still in the list.
pub fn remove_outcome(removal: Removal, exit: i32, there: bool) -> Outcome {
    let windows_installer = matches!(removal, Removal::Msi | Removal::Burn);
    if windows_installer && exit == MSI_BUSY {
        return Outcome::Retry;
    }
    let reboot = MSI_REBOOT.contains(&exit);
    let good = exit == 0 || reboot || (removal == Removal::Msi && exit == MSI_UNKNOWN_PRODUCT);
    Outcome::Over(match (there, good) {
        // Whatever the code says, the program is gone.
        (false, _) if reboot => JobState::Reboot,
        (false, _) => JobState::Done,
        // Removed at the next start of Windows.
        (true, _) if reboot => JobState::Reboot,
        (true, true) => JobState::failed(FAIL_STILL_THERE, Some(exit)),
        (true, false) => JobState::failed(FAIL_EXIT, Some(exit)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::KeyPair;
    use crate::doc::sign_doc;
    use crate::time::now_ms;

    fn entry(uninstall: &str) -> UninstallEntry {
        UninstallEntry {
            key: "Program".into(),
            name: "Program".into(),
            uninstall: uninstall.into(),
            ..UninstallEntry::default()
        }
    }

    fn exe(path: &str, args: &str) -> Option<RemoveCommand> {
        Some(RemoveCommand::Exe {
            path: path.into(),
            args: args.into(),
        })
    }

    #[test]
    fn one_program_in_many_versions() {
        for (name, version, wanted) in [
            ("7-Zip 24.08 (x64)", "24.08", "7-Zip (x64)"),
            ("7-Zip 23.01 (x64)", "23.01.00.0", "7-Zip (x64)"),
            ("Python 3.12.1 (64-bit)", "3.12.1150.0", "Python (64-bit)"),
            ("Inkscape version 1.3", "1.3", "Inkscape"),
            (
                "Microsoft Visual C++ 2015-2022",
                "14.4",
                "Microsoft Visual C++ 2015-2022",
            ),
            ("Tool - 5.1", "5.1", "Tool"),
            ("9.20", "9.20", "9.20"),
        ] {
            assert_eq!(title(name, version), wanted);
        }
        for (a, b, wanted) in [
            ("24.08", "23.01", Some(Ordering::Greater)),
            ("24.8", "24.08", Some(Ordering::Equal)),
            ("1.2", "1.2.0.0", Some(Ordering::Equal)),
            ("1.9", "1.10", Some(Ordering::Less)),
            ("r2", "r2", Some(Ordering::Equal)),
            ("r2", "r3", None),
            ("", "1", None),
        ] {
            assert_eq!(compare_versions(a, b), wanted, "{a} {b}");
        }
    }

    #[test]
    fn command_lines_of_the_registry() {
        for (line, exe, args) in [
            (
                r#""C:\Program Files\A B\u.exe" /x"#,
                r"C:\Program Files\A B\u.exe",
                "/x",
            ),
            (
                r"C:\Program Files\A B\u.exe",
                r"C:\Program Files\A B\u.exe",
                "",
            ),
            (
                r"C:\Program Files\A B\U.EXE  /S",
                r"C:\Program Files\A B\U.EXE",
                "/S",
            ),
            (r"C:\x.exe.d\u.exe /S", r"C:\x.exe.d\u.exe", "/S"),
            ("MsiExec /X{1}", "MsiExec", "/X{1}"),
        ] {
            assert_eq!(split_command(line), Some((exe, args)), "{line}");
        }
        assert_eq!(split_command("  "), None);
        assert_eq!(split_command("\"C:\\x"), None);
    }

    #[test]
    fn how_a_program_is_removed() {
        const GUID: &str = "{23170F69-40C1-2702-2409-000001000000}";
        let line = format!("/X{GUID} /quiet /norestart");
        let msi = UninstallEntry {
            key: GUID.into(),
            windows_installer: true,
            ..entry(&format!("MsiExec.exe /I{GUID}"))
        };
        let how = removal(&msi, InstallerKind::Unknown);
        assert_eq!(how, Removal::Msi);
        assert_eq!(
            command(&msi, how, None),
            Some(RemoveCommand::Msi(line.clone()))
        );
        // The flag without a GUID proves nothing.
        let odd = UninstallEntry {
            key: "x".into(),
            ..msi.clone()
        };
        assert_eq!(removal(&odd, InstallerKind::Unknown), Removal::Manual);

        let quiet = UninstallEntry {
            quiet: r#""C:\Program Files\P\u.exe" /quiet"#.into(),
            ..entry("x")
        };
        let how = removal(&quiet, InstallerKind::Unknown);
        assert_eq!(how, Removal::Quiet);
        assert_eq!(
            command(&quiet, how, None),
            exe(r"C:\Program Files\P\u.exe", "/quiet")
        );
        // The quiet command may be the one of Windows Installer.
        let quiet = UninstallEntry {
            quiet: format!("msiexec /x {GUID} /qn"),
            ..quiet
        };
        assert_eq!(command(&quiet, how, None), Some(RemoveCommand::Msi(line)));

        let inno = UninstallEntry {
            key: "P_is1".into(),
            ..entry(r"C:\Program Files\P\unins000.exe")
        };
        let how = removal(&inno, InstallerKind::Unknown);
        assert_eq!(how, Removal::Inno);
        let quiet_args = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART";
        assert_eq!(
            command(&inno, how, None),
            exe(r"C:\Program Files\P\unins000.exe", quiet_args)
        );

        // Their own quiet command is not quiet enough.
        let inno = UninstallEntry {
            quiet: r#""C:\Program Files\P\unins000.exe" /SILENT"#.into(),
            ..inno
        };
        let how = removal(&inno, InstallerKind::Unknown);
        assert_eq!(
            command(&inno, how, None),
            exe(r"C:\Program Files\P\unins000.exe", quiet_args)
        );
        let cached = r"C:\ProgramData\Package Cache\{1}\redist.exe";
        let burn = UninstallEntry {
            quiet: format!("\"{cached}\" /uninstall /quiet"),
            ..entry("x")
        };
        let how = removal(&burn, InstallerKind::Unknown);
        assert_eq!(how, Removal::Burn);
        assert_eq!(
            command(&burn, how, None),
            exe(cached, "/uninstall /quiet /norestart")
        );

        let nsis = entry(r"C:\Program Files\P Q\Uninstall.exe _x");
        let how = removal(&nsis, InstallerKind::Nsis);
        assert_eq!(
            command(&nsis, how, None),
            exe(r"C:\Program Files\P Q\Uninstall.exe", "_x /S")
        );
        assert_eq!(
            command(&nsis, how, Some("/Q")),
            exe(r"C:\Program Files\P Q\Uninstall.exe", "_x /Q")
        );

        // Only with the parameters of the administrator.
        assert_eq!(removal(&nsis, InstallerKind::Unknown), Removal::Manual);
        assert_eq!(command(&nsis, Removal::Manual, None), None);
        assert_eq!(
            command(&nsis, Removal::Manual, Some("-q")),
            exe(r"C:\Program Files\P Q\Uninstall.exe", "_x -q")
        );
        for host in [
            r"rundll32.exe C:\Users\a\x.dll,Remove",
            r"C:\Windows\System32\cmd.exe /c x",
            "MsiExec.exe /x broken",
        ] {
            assert_eq!(
                command(&entry(host), Removal::Manual, Some("/S")),
                None,
                "{host}"
            );
        }
    }

    #[test]
    fn places_of_programs() {
        let roots = [
            r"C:\Program Files".to_owned(),
            r"C:\Windows\".to_owned(),
            String::new(),
        ];
        for (path, good) in [
            (r"c:\program files\A\u.exe", true),
            (r"C:/Windows/u.exe", true),
            (r"C:\Program Files (x86)\A\u.exe", false),
            (r"C:\Program Files\..\Users\a\u.exe", false),
            (r"C:\Users\a\AppData\u.exe", false),
            ("u.exe", false),
        ] {
            assert_eq!(is_program_path(path, &roots), good, "{path}");
        }
    }

    #[test]
    fn protected_programs() {
        let named = |name: &str| UninstallEntry {
            name: name.into(),
            ..entry("x")
        };
        for name in [
            "Linor Student",
            "Microsoft Edge",
            "Microsoft Edge WebView2 Runtime",
        ] {
            assert!(protected(&named(name)), "{name}");
        }
        assert!(!protected(&named("Linoral")) && !protected(&named("7-Zip")));
        assert!(protected(&UninstallEntry {
            system_component: true,
            ..named("X")
        }));
        assert!(protected(&entry(r"C:\PROGRA~1\DIFX\dpinst.exe /u x.inf")));
        assert!(is_shown(&named("X")));
        assert!(
            !is_shown(&named(" "))
                && !is_shown(&UninstallEntry {
                    child: true,
                    ..named("X")
                })
        );
    }

    #[test]
    fn kinds_of_installers() {
        let program = |mark: &[u8]| [b"MZ".as_slice(), &[0; 600], mark, &[0; 9]].concat();
        for (bytes, kind) in [
            (
                vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0],
                InstallerKind::Msi,
            ),
            (program(b".wixburn"), InstallerKind::Burn),
            (program(b"name=\"JR.Inno.Setup\""), InstallerKind::Inno),
            (
                program(b"name=\"Nullsoft.NSIS.exehead\""),
                InstallerKind::Nsis,
            ),
            (program(b""), InstallerKind::Unknown),
            (b"Nullsoft.NSIS".to_vec(), InstallerKind::Unknown),
            (Vec::new(), InstallerKind::Unknown),
        ] {
            assert_eq!(detect(&bytes), kind);
        }
    }

    fn program(name: &str, version: &str) -> InstalledProgram {
        InstalledProgram {
            key: format!("m64\\{name}"),
            name: name.into(),
            version: version.into(),
            publisher: String::new(),
            scope: Scope::Machine,
            removal: Removal::Manual,
            protected: false,
        }
    }

    fn install(kind: InstallerKind) -> Step {
        Step::Install {
            sha256: "0".repeat(64),
            ext: if kind == InstallerKind::Msi {
                InstallerExt::Msi
            } else {
                InstallerExt::Exe
            },
            kind,
            args: String::new(),
            name: "7-Zip".into(),
            version: "2.0".into(),
            ok_codes: vec![7],
        }
    }

    #[test]
    fn results_of_installing() {
        use InstallerKind::{Burn, Inno, Msi, Nsis, Unknown};
        let old = [program("7-Zip 1.0 (x64)", "1.0")];
        let new = [program("7-Zip 2.0 (x64)", "2.0")];
        let failed = |code, exit| Outcome::Over(JobState::failed(code, Some(exit)));
        let done = Outcome::Over(JobState::Done);
        let reboot = Outcome::Over(JobState::Reboot);
        for (kind, exit, before, after, wanted) in [
            (Msi, 0, &old, &new, done.clone()),
            (Msi, 3010, &old, &new, reboot.clone()),
            (Msi, 1641, &old, &new, reboot.clone()),
            (Msi, 1618, &old, &old, Outcome::Retry),
            (Msi, 1603, &old, &old, failed(FAIL_EXIT, 1603)),
            (Msi, 0, &old, &old, done.clone()),
            (Burn, 3010, &old, &new, reboot),
            (Burn, 1618, &old, &old, Outcome::Retry),
            (Inno, 0, &old, &new, done.clone()),
            (Inno, 0, &old, &old, failed(FAIL_NO_CHANGE, 0)),
            // The same version once more.
            (Nsis, 0, &new, &new, done.clone()),
            (Nsis, 7, &old, &new, done),
            (Nsis, 1618, &old, &old, failed(FAIL_EXIT, 1618)),
            (Unknown, 2, &old, &new, failed(FAIL_EXIT, 2)),
        ] {
            let got = install_outcome(&install(kind), exit, before, after);
            assert_eq!(got, wanted, "{kind:?} {exit}");
        }
    }

    #[test]
    fn results_of_removing() {
        use Removal::{Msi, Nsis};
        let failed = |code, exit| Outcome::Over(JobState::failed(code, Some(exit)));
        let done = Outcome::Over(JobState::Done);
        for (removal, exit, there, wanted) in [
            (Msi, 0, false, done.clone()),
            (Msi, 1605, false, done.clone()),
            (Msi, 1605, true, failed(FAIL_STILL_THERE, 1605)),
            (Msi, 1618, true, Outcome::Retry),
            (Msi, 3010, true, Outcome::Over(JobState::Reboot)),
            (Msi, 1603, true, failed(FAIL_EXIT, 1603)),
            (Nsis, 0, false, done.clone()),
            (Nsis, 2, false, done),
            (Nsis, 0, true, failed(FAIL_STILL_THERE, 0)),
        ] {
            assert_eq!(
                remove_outcome(removal, exit, there),
                wanted,
                "{removal:?} {exit}"
            );
        }
    }

    #[test]
    fn orders_are_checked() {
        let [org, deputy, agent] = [(); 3].map(|()| KeyPair::generate().unwrap());
        let now = now_ms();
        let good = SoftJob {
            job_id: Uuid::new_v4(),
            issued_ms: now,
            targets: vec![agent.public()],
            steps: vec![install(InstallerKind::Msi)],
        };
        let check = |job: &SoftJob, key: &KeyPair, kind| {
            let doc = sign_doc(kind, job, key, None).unwrap();
            check_job(&doc, &org.public(), &agent.public(), now)
        };
        assert_eq!(check(&good, &org, DocKind::SoftJob), Ok(good.clone()));
        assert_eq!(
            check(&good, &deputy, DocKind::SoftJob),
            Err(OrderError::NotOrg)
        );
        assert_eq!(
            check(&good, &org, DocKind::Takeover),
            Err(OrderError::NotOrg)
        );
        let mut doc = sign_doc(DocKind::SoftJob, &good, &org, None).unwrap();
        doc.sig = sign_doc(DocKind::SoftJob, &good, &deputy, None)
            .unwrap()
            .sig;
        assert_eq!(
            check_job(&doc, &org.public(), &agent.public(), now),
            Err(OrderError::NotOrg)
        );

        let bad = |change: &dyn Fn(&mut SoftJob)| {
            let mut job = good.clone();
            change(&mut job);
            check(&job, &org, DocKind::SoftJob).unwrap_err()
        };
        assert_eq!(
            bad(&|j| j.targets = vec![deputy.public()]),
            OrderError::OtherComputer
        );
        for ms in [now - PERMIT_SKEW_MS - 1, now + PERMIT_SKEW_MS + 1] {
            assert_eq!(bad(&|j| j.issued_ms = ms), OrderError::Clock);
        }
        assert_eq!(bad(&|j| j.steps.clear()), OrderError::BadDoc);
        let with = |sha: &str, args: &str| Step::Install {
            sha256: sha.into(),
            ext: InstallerExt::Exe,
            kind: InstallerKind::Nsis,
            args: args.into(),
            name: "x".into(),
            version: String::new(),
            ok_codes: Vec::new(),
        };
        let hash = "a".repeat(64);
        for step in [
            with("../../x", ""),
            with(&hash.to_uppercase(), ""),
            with(&hash, "/S\n/x"),
            with(&hash, &"x".repeat(SOFT_ARGS_MAX + 1)),
        ] {
            assert_eq!(bad(&|j| j.steps = vec![step.clone()]), OrderError::BadDoc);
        }
        // A computer with a dead battery does not know whether the order is old.
        let doc = sign_doc(DocKind::SoftJob, &good, &org, None).unwrap();
        assert_eq!(
            check_job(&doc, &org.public(), &agent.public(), 1),
            Err(OrderError::Clock)
        );
    }
}
