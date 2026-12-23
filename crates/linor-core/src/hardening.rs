//! Values of the Windows registry and firewall rules that keep students from going around
//! the policy (5.5, 5.7).

use crate::consts::{
    DNS_SOURCE_PORTS, EXT_ID_CHROME, EXT_ID_EDGE, FW_BLOCK_DNS, FW_BLOCK_DOT, PORT_DNS, PORT_DOT,
    REG_CHROME, REG_EDGE, REG_FIREFOX, REG_FIREFOX_DOH, REG_INTERNET_SETTINGS,
};
use crate::policy::base::BrowserPolicy;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum RegData {
    Text(String),
    Dword(u32),
}

/// A value below `HKEY_LOCAL_MACHINE`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RegValue {
    pub key: String,
    pub name: &'static str,
    pub data: RegData,
}

struct Browser {
    key: &'static str,
    private_mode: &'static str,
    /// Empty until the store has published the extension.
    extension: &'static str,
    update_url: &'static str,
}

const CHROME: Browser = Browser {
    key: REG_CHROME,
    private_mode: "IncognitoModeAvailability",
    extension: EXT_ID_CHROME,
    update_url: "https://clients2.google.com/service/update2/crx",
};
const EDGE: Browser = Browser {
    key: REG_EDGE,
    private_mode: "InPrivateModeAvailability",
    extension: EXT_ID_EDGE,
    update_url: "https://edge.microsoft.com/extensionwebstorebase/v1/crx",
};

fn dword(key: &str, name: &'static str, value: u32) -> RegValue {
    RegValue {
        key: key.into(),
        name,
        data: RegData::Dword(value),
    }
}

fn text(key: String, name: &'static str, value: impl Into<String>) -> RegValue {
    RegValue {
        key,
        name,
        data: RegData::Text(value.into()),
    }
}

fn chromium(browser: &Browser, policy: &BrowserPolicy) -> Vec<RegValue> {
    let Browser { key, extension, .. } = *browser;
    let mut out = vec![
        text(key.into(), "DnsOverHttpsMode", "off"),
        dword(
            key,
            "DeveloperToolsAvailability",
            if policy.devtools { 0 } else { 2 },
        ),
        dword(key, "BrowserGuestModeEnabled", 0),
        dword(key, "BrowserAddPersonEnabled", 0),
        dword(key, browser.private_mode, u32::from(!policy.incognito)),
    ];
    // Without an identifier the browser could not install the extension, and the other two
    // lists would only forbid every extension, ours too.
    if policy.force_extension && !extension.is_empty() {
        let list = |list: &str| format!("{key}\\ExtensionInstall{list}");
        let source = format!("{extension};{}", browser.update_url);
        out.push(text(list("Forcelist"), "1", source));
        out.push(text(list("Blocklist"), "1", "*"));
        out.push(text(list("Allowlist"), "1", extension));
    }
    out
}

fn desired(browsers: [&Browser; 2], policy: &BrowserPolicy) -> Vec<RegValue> {
    let mut out: Vec<_> = browsers.iter().flat_map(|b| chromium(b, policy)).collect();
    out.extend([
        // Only an administrator changes the proxy.
        dword(REG_INTERNET_SETTINGS, "ProxySettingsPerUser", 0),
        dword(REG_FIREFOX_DOH, "Enabled", 0),
        dword(REG_FIREFOX_DOH, "Locked", 1),
        dword(REG_FIREFOX, "DisablePrivateBrowsing", 1),
    ]);
    out
}

/// What the registry has to hold while the computer has a policy (5.5.1–5.5.5).
pub fn desired_browser_policy(policy: &BrowserPolicy) -> Vec<RegValue> {
    desired([&CHROME, &EDGE], policy)
}

/// Everything that `desired_browser_policy` can ask for. Only these values may be deleted.
fn possible(browsers: [&Browser; 2]) -> BTreeSet<RegValue> {
    let mut all = BTreeSet::new();
    for bits in 0..8 {
        let policy = BrowserPolicy {
            force_extension: bits & 1 != 0,
            incognito: bits & 2 != 0,
            devtools: bits & 4 != 0,
        };
        all.extend(desired(browsers, &policy));
    }
    all
}

pub trait Registry {
    type Error;
    /// `None` when the value is missing or has another type.
    fn get(&self, value: &RegValue) -> Result<Option<RegData>, Self::Error>;
    fn set(&self, value: &RegValue) -> Result<(), Self::Error>;
    fn delete(&self, value: &RegValue) -> Result<(), Self::Error>;
}

fn apply<R: Registry>(
    registry: &R,
    wanted: &[RegValue],
    possible: &BTreeSet<RegValue>,
) -> Result<(), R::Error> {
    for value in wanted {
        if registry.get(value)?.as_ref() != Some(&value.data) {
            registry.set(value)?;
        }
    }
    for value in possible {
        let kept = wanted
            .iter()
            .any(|w| w.key == value.key && w.name == value.name);
        // A different value belongs to somebody else.
        if !kept && registry.get(value)?.as_ref() == Some(&value.data) {
            registry.delete(value)?;
        }
    }
    Ok(())
}

/// Writes the wanted values and deletes the ones of an earlier policy; without a policy all
/// of them are deleted.
pub fn apply_browser_policy<R: Registry>(
    registry: &R,
    policy: Option<&BrowserPolicy>,
) -> Result<(), R::Error> {
    let wanted = policy.map(desired_browser_policy).unwrap_or_default();
    apply(registry, &wanted, &possible([&CHROME, &EDGE]))
}

/// An outbound rule that blocks a remote port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockRule {
    pub name: &'static str,
    pub protocol: &'static str,
    pub remote_port: u16,
    /// Empty: every local port.
    pub local_ports: Vec<String>,
}

/// Rules that the firewall has to hold (5.7). The DNS proxy of Linor asks the outer servers
/// from `DNS_SOURCE_PORTS`, so the DNS rules leave those ports out.
pub fn desired_block_rules(has_policy: bool, dns: bool) -> Vec<BlockRule> {
    let mut rules = Vec::new();
    if !has_policy {
        return rules;
    }
    let mut add = |names: [&'static str; 2], remote_port, local_ports: &[String]| {
        for (name, protocol) in names.into_iter().zip(["TCP", "UDP"]) {
            rules.push(BlockRule {
                name,
                protocol,
                remote_port,
                local_ports: local_ports.to_vec(),
            });
        }
    };
    add(FW_BLOCK_DOT, PORT_DOT, &[]);
    if dns {
        let (first, last) = DNS_SOURCE_PORTS;
        let others = [format!("1-{}", first - 1), format!("{}-65535", last + 1)];
        add(FW_BLOCK_DNS, PORT_DNS, &others);
    }
    rules
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::convert::Infallible;

    #[derive(Default)]
    struct Fake {
        values: RefCell<BTreeMap<(String, &'static str), RegData>>,
        writes: RefCell<usize>,
    }

    impl Registry for Fake {
        type Error = Infallible;
        fn get(&self, v: &RegValue) -> Result<Option<RegData>, Infallible> {
            let key = (v.key.clone(), v.name);
            Ok(self.values.borrow().get(&key).cloned())
        }
        fn set(&self, v: &RegValue) -> Result<(), Infallible> {
            *self.writes.borrow_mut() += 1;
            let key = (v.key.clone(), v.name);
            self.values.borrow_mut().insert(key, v.data.clone());
            Ok(())
        }
        fn delete(&self, v: &RegValue) -> Result<(), Infallible> {
            self.values.borrow_mut().remove(&(v.key.clone(), v.name));
            Ok(())
        }
    }

    const STORE: Browser = Browser {
        extension: "abc",
        ..CHROME
    };

    fn policy(force_extension: bool, incognito: bool, devtools: bool) -> BrowserPolicy {
        BrowserPolicy {
            force_extension,
            incognito,
            devtools,
        }
    }

    fn find(values: &[RegValue], key: &str, name: &str) -> Option<RegData> {
        let mut found = values.iter().filter(|v| v.key == key && v.name == name);
        let value = found.next().map(|v| v.data.clone());
        assert!(found.next().is_none(), "{key} {name} twice");
        value
    }

    #[test]
    fn every_combination() {
        for bits in 0..8 {
            let p = policy(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            let got = desired([&STORE, &EDGE], &p);
            for browser in [&STORE, &EDGE] {
                let get = |name| find(&got, browser.key, name);
                let number = |n| Some(RegData::Dword(n));
                assert_eq!(get("DnsOverHttpsMode"), Some(RegData::Text("off".into())));
                let devtools = if p.devtools { 0 } else { 2 };
                assert_eq!(get("DeveloperToolsAvailability"), number(devtools));
                assert_eq!(get("BrowserGuestModeEnabled"), number(0));
                assert_eq!(get("BrowserAddPersonEnabled"), number(0));
                assert_eq!(get(browser.private_mode), number(u32::from(!p.incognito)));
                let forced = p.force_extension && !browser.extension.is_empty();
                for (list, value) in [
                    (
                        "Forcelist",
                        "abc;https://clients2.google.com/service/update2/crx",
                    ),
                    ("Blocklist", "*"),
                    ("Allowlist", "abc"),
                ] {
                    let key = format!("{}\\ExtensionInstall{list}", browser.key);
                    let want = forced.then(|| RegData::Text(value.into()));
                    assert_eq!(find(&got, &key, "1"), want, "{key}");
                }
            }
            let settings = REG_INTERNET_SETTINGS;
            let proxy = find(&got, settings, "ProxySettingsPerUser");
            assert_eq!(proxy, Some(RegData::Dword(0)));
            let private = find(&got, REG_FIREFOX, "DisablePrivateBrowsing");
            assert_eq!(private, Some(RegData::Dword(1)));
            for (name, value) in [("Enabled", 0), ("Locked", 1)] {
                let doh = find(&got, REG_FIREFOX_DOH, name);
                assert_eq!(doh, Some(RegData::Dword(value)));
            }
        }
    }

    #[test]
    fn values_of_others_stay() {
        let registry = Fake::default();
        let all = possible([&STORE, &EDGE]);
        let foreign = text(format!("{REG_CHROME}\\ExtensionInstallForcelist"), "1", "x");
        registry.set(&foreign).unwrap();
        let other = dword(REG_CHROME, "HomepageIsNewTabPage", 1);
        registry.set(&other).unwrap();

        let wanted = desired([&STORE, &EDGE], &policy(false, false, false));
        apply(&registry, &wanted, &all).unwrap();
        for value in wanted.iter().chain([&foreign, &other]) {
            assert_eq!(registry.get(value).unwrap().as_ref(), Some(&value.data));
        }
        let writes = *registry.writes.borrow();
        apply(&registry, &wanted, &all).unwrap();
        assert_eq!(*registry.writes.borrow(), writes, "written again");

        // The extension comes and goes with the setting.
        let forced = desired([&STORE, &EDGE], &policy(true, true, true));
        apply(&registry, &forced, &all).unwrap();
        assert_eq!(registry.values.borrow().len(), forced.len() + 1);
        apply(&registry, &wanted, &all).unwrap();
        assert_eq!(registry.values.borrow().len(), wanted.len() + 1);
        apply(&registry, &[], &all).unwrap();
        assert_eq!(registry.values.borrow().len(), 1);
    }

    #[test]
    fn without_a_policy_nothing_stays() {
        let registry = Fake::default();
        apply_browser_policy(&registry, Some(&BrowserPolicy::default())).unwrap();
        assert!(!registry.values.borrow().is_empty());
        apply_browser_policy(&registry, None).unwrap();
        assert!(registry.values.borrow().is_empty());
    }

    #[test]
    fn firewall_rules() {
        assert!(desired_block_rules(false, true).is_empty());
        let dot = desired_block_rules(true, false);
        let names: Vec<_> = dot.iter().map(|r| (r.name, r.protocol)).collect();
        assert_eq!(names, [(FW_BLOCK_DOT[0], "TCP"), (FW_BLOCK_DOT[1], "UDP")]);
        assert!(dot
            .iter()
            .all(|r| r.remote_port == 853 && r.local_ports.is_empty()));
        let all = desired_block_rules(true, true);
        assert_eq!(all[..2], dot);
        assert_eq!(all.len(), 4);
        assert!(all[2..]
            .iter()
            .all(|r| r.remote_port == 53 && r.local_ports == ["1-52999", "53016-65535"]));
    }
}
