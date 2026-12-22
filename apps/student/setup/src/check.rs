//! Pure checks: Windows edition, versions and DISM output.

use semver::Version;

const EDITIONS: &[&str] = &[
    "Enterprise",
    "EnterpriseN",
    "EnterpriseS",
    "EnterpriseSN",
    "Education",
    "EducationN",
    "IoTEnterprise",
    "IoTEnterpriseS",
    "IoTEnterpriseSK",
];
const MIN_BUILD: u32 = 22_000;

pub fn edition_ok(edition: &str) -> bool {
    EDITIONS.contains(&edition)
}

pub fn windows_ok(build: u32, architecture: &str) -> bool {
    build >= MIN_BUILD && architecture.eq_ignore_ascii_case("AMD64")
}

/// `State : Enabled` in the output of `dism /English /Get-FeatureInfo`.
pub fn feature_enabled(dism_output: &str) -> bool {
    dism_output.lines().any(|line| {
        line.split_once(':')
            .is_some_and(|(name, value)| name.trim() == "State" && value.trim() == "Enabled")
    })
}

/// The installed version is newer than the payload. Unreadable versions never block.
pub fn is_newer(installed: &str, payload: &str) -> bool {
    match (Version::parse(installed.trim()), Version::parse(payload)) {
        (Ok(installed), Ok(payload)) => installed > payload,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editions() {
        for ok in EDITIONS {
            assert!(edition_ok(ok), "{ok}");
        }
        for bad in ["Professional", "Core", "", "enterprise", "ServerStandard"] {
            assert!(!edition_ok(bad), "{bad}");
        }
    }

    #[test]
    fn windows_version() {
        assert!(windows_ok(22_000, "AMD64"));
        assert!(!windows_ok(19_045, "AMD64"));
        assert!(!windows_ok(26_100, "ARM64"));
    }

    #[test]
    fn dism_output() {
        let out = |state: &str| {
            format!(
                "\r\nDeployment Image Servicing and Management tool\r\nVersion: 10.0.1\r\n\r\n\
                 Feature Name : Client-KeyboardFilter\r\nRestart Required : Possible\r\n\
                 State : {state}\r\n\r\nThe operation completed successfully.\r\n"
            )
        };
        assert!(feature_enabled(&out("Enabled")));
        for state in ["Disabled", "Enable Pending", "Disable Pending"] {
            assert!(!feature_enabled(&out(state)), "{state}");
        }
        assert!(!feature_enabled(""));
    }

    #[test]
    fn versions() {
        assert!(is_newer("0.10.0\r\n", "0.9.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("garbage", "0.1.0"));
    }
}
