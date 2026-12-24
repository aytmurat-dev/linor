//! AppLocker policy as XML (5.6.4, 5.6.5).

use crate::crypto::sha256_hex;
use crate::policy::base::ApplockerMode;

const EVERYONE: &str = "S-1-1-0";
const ADMINISTRATORS: &str = "S-1-5-32-544";
const WINDIR: &str = r"%WINDIR%\*";
const PROGRAMS: &[&str] = &[
    r"%PROGRAMFILES%\*",
    r"%OSDRIVE%\ProgramData\Linor\Student\bin\*",
];
const SHARED_DIR: &str = r"%OSDRIVE%\LinorData\*";
/// Folders inside Windows that an ordinary user can write to.
const WINDIR_EXCEPTIONS: &[&str] = &[
    r"%WINDIR%\Temp\*",
    r"%WINDIR%\Tasks\*",
    r"%WINDIR%\tracing\*",
    r"%WINDIR%\Registration\CRMLog\*",
    r"%SYSTEM32%\FxsTmp\*",
    r"%SYSTEM32%\com\dmp\*",
    r"%SYSTEM32%\Microsoft\Crypto\RSA\MachineKeys\*",
    r"%SYSTEM32%\spool\PRINTERS\*",
    r"%SYSTEM32%\spool\SERVERS\*",
    r"%SYSTEM32%\spool\drivers\color\*",
    r"%SYSTEM32%\Tasks\Microsoft\Windows\SyncCenter\*",
];

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The same rule always has the same identifier, so equal settings give equal text.
fn rule_id(collection: &str, sid: &str, path: &str) -> String {
    let h = sha256_hex(format!("{collection}|{sid}|{path}").as_bytes());
    let parts = [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32]];
    parts.join("-")
}

fn rule(collection: &str, sid: &str, path: &str, exceptions: &[&str]) -> String {
    let id = rule_id(collection, sid, path);
    let path = escape(path);
    let mut out = format!(
        "    <FilePathRule Id=\"{id}\" Name=\"{path}\" Description=\"Linor\" \
         UserOrGroupSid=\"{sid}\" Action=\"Allow\">\n      \
         <Conditions>\n        <FilePathCondition Path=\"{path}\" />\n      </Conditions>\n"
    );
    if !exceptions.is_empty() {
        out.push_str("      <Exceptions>\n");
        for path in exceptions {
            out.push_str(&format!("        <FilePathCondition Path=\"{path}\" />\n"));
        }
        out.push_str("      </Exceptions>\n");
    }
    out + "    </FilePathRule>\n"
}

/// `allow_paths` come from a checked policy: they are full and end with a backslash.
pub fn build_xml(mode: ApplockerMode, allow_paths: &[String], dev_mode: bool) -> String {
    let enforcement = match mode {
        ApplockerMode::Off => "NotConfigured",
        ApplockerMode::Audit => "AuditOnly",
        ApplockerMode::Enforce => "Enabled",
    };
    let mut out = String::from("<AppLockerPolicy Version=\"1\">\n");
    for collection in ["Exe", "Script"] {
        let head =
            format!("  <RuleCollection Type=\"{collection}\" EnforcementMode=\"{enforcement}\"");
        out.push_str(&head);
        if mode == ApplockerMode::Off {
            out.push_str(" />\n");
            continue;
        }
        out.push_str(">\n");
        out.push_str(&rule(collection, EVERYONE, WINDIR, WINDIR_EXCEPTIONS));
        let own = allow_paths.iter().map(|p| format!("{p}*"));
        let shared = dev_mode.then(|| SHARED_DIR.to_owned());
        let paths = PROGRAMS.iter().map(|p| (*p).to_owned()).chain(own);
        for path in paths.chain(shared) {
            out.push_str(&rule(collection, EVERYONE, &path, &[]));
        }
        out.push_str(&rule(collection, ADMINISTRATORS, "*", &[]));
        out.push_str("  </RuleCollection>\n");
    }
    out + "</AppLockerPolicy>\n"
}

/// Newest read event of each log.
pub type EventMarks = [u64; 2];

/// What AppLocker stopped or, in the audit mode, would have stopped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppEvents {
    pub marks: EventMarks,
    /// Full paths, oldest first.
    pub paths: Vec<String>,
}

/// PowerShell runs such a file at every start only to learn whether scripts are restricted.
pub fn is_policy_test(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let name = path.rsplit('\\').next().unwrap_or_default();
    name.starts_with("__psscriptpolicytest_") && (name.ends_with(".ps1") || name.ends_with(".psm1"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples() {
        let paths = [r"C:\Dars & amaliyot\".to_owned()];
        let samples = [
            (
                ApplockerMode::Off,
                true,
                include_str!("../tests/applocker/off.xml"),
            ),
            (
                ApplockerMode::Audit,
                false,
                include_str!("../tests/applocker/audit.xml"),
            ),
            (
                ApplockerMode::Enforce,
                false,
                include_str!("../tests/applocker/enforce.xml"),
            ),
            (
                ApplockerMode::Enforce,
                true,
                include_str!("../tests/applocker/dev_mode.xml"),
            ),
        ];
        for (mode, dev_mode, sample) in samples {
            let sample = sample.replace("\r\n", "\n");
            assert_eq!(
                build_xml(mode, &paths, dev_mode),
                sample,
                "{mode:?} {dev_mode}"
            );
        }
    }

    #[test]
    fn policy_tests_of_powershell() {
        let dir = r"C:\Users\S\Temp\";
        let is = |name: &str| is_policy_test(&format!("{dir}{name}"));
        assert!(is("__PSScriptPolicyTest_x.y.ps1") && is("__PSSCRIPTPOLICYTEST_X.Y.PSM1"));
        assert!(!is("__PSScriptPolicyTest_x.exe") && !is("my__PSScriptPolicyTest_x.ps1"));
    }

    #[test]
    fn identifiers_differ() {
        let xml = build_xml(ApplockerMode::Enforce, &[], true);
        let mut ids: Vec<&str> = xml.split("Id=\"").skip(1).map(|s| &s[..36]).collect();
        let count = ids.len();
        assert_eq!(count, 10);
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }
}
