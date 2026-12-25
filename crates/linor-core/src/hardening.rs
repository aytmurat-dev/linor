//! Values of the Windows registry and firewall rules that keep students from going around
//! the policy (5.5, 5.7).

use crate::consts::{
    EXT_ID_CHROME, EXT_ID_EDGE, FW_BLOCK_DNS, FW_BLOCK_DOT, PORT_DNS, PORT_DOT, REG_CHROME,
    REG_CHROMIUM, REG_EDGE, REG_FIREFOX, REG_FIREFOX_DOH, REG_FIREFOX_PROXY, REG_INTERNET_SETTINGS,
};
use crate::policy::base::{BrowserPolicy, PolicySettings, YoutubeMode};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum RegData {
    Text(String),
    /// One line in a value of several lines.
    Multi(String),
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
    add_person: &'static str,
    /// Empty until the store has published the extension.
    extension: &'static str,
    update_url: &'static str,
}

const CHROME: Browser = Browser {
    key: REG_CHROME,
    private_mode: "IncognitoModeAvailability",
    add_person: "BrowserAddPersonEnabled",
    extension: EXT_ID_CHROME,
    update_url: "https://clients2.google.com/service/update2/crx",
};
const EDGE: Browser = Browser {
    key: REG_EDGE,
    private_mode: "InPrivateModeAvailability",
    add_person: "BrowserAddProfileEnabled",
    extension: EXT_ID_EDGE,
    update_url: "https://edge.microsoft.com/extensionwebstorebase/v1/crx",
};

/// The other ones made from Chromium; no store has an extension of Linor for them.
const OTHERS: [Browser; 4] = [
    other(REG_CHROMIUM[0]),
    other(REG_CHROMIUM[1]),
    other(REG_CHROMIUM[2]),
    other(REG_CHROMIUM[3]),
];

const fn other(key: &'static str) -> Browser {
    Browser {
        key,
        extension: "",
        ..CHROME
    }
}

/// Number of our value in the lists of extensions: a school that has its own lists numbers
/// them from 1.
const LIST_ENTRY: &str = "4701";

/// The part of a policy that the browsers get.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserRules {
    pub browser: BrowserPolicy,
    pub safe_search: bool,
    pub youtube: YoutubeMode,
    /// Only an administrator changes the proxy.
    pub lock_proxy: bool,
}

impl BrowserRules {
    pub fn new(settings: &PolicySettings, lock_proxy: bool) -> Self {
        Self {
            browser: settings.browser.clone(),
            safe_search: settings.guard.safe_search,
            youtube: settings.guard.youtube,
            lock_proxy,
        }
    }
}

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

fn chromium(browser: &Browser, rules: &BrowserRules) -> Vec<RegValue> {
    let policy = &rules.browser;
    let Browser { key, extension, .. } = *browser;
    let mut out = vec![
        text(key.into(), "DnsOverHttpsMode", "off"),
        dword(
            key,
            "DeveloperToolsAvailability",
            if policy.devtools { 0 } else { 2 },
        ),
        dword(key, "BrowserGuestModeEnabled", 0),
        dword(key, browser.add_person, 0),
        dword(key, browser.private_mode, u32::from(!policy.incognito)),
        // Neither an extension nor the command line sets another proxy.
        text(key.into(), "ProxyMode", "system"),
    ];
    let list = |list: &str| format!("{key}\\ExtensionInstall{list}");
    // A VPN from the store would go around every rule (V06S-01).
    out.push(text(list("Blocklist"), LIST_ENTRY, "*"));
    if policy.force_extension && !extension.is_empty() {
        let source = format!("{extension};{}", browser.update_url);
        out.push(text(list("Forcelist"), LIST_ENTRY, source));
        out.push(text(list("Allowlist"), LIST_ENTRY, extension));
    }
    // The second layer of the rules that the DNS keeps.
    if rules.safe_search {
        out.push(dword(key, "ForceGoogleSafeSearch", 1));
        if key == REG_EDGE {
            out.push(dword(key, "ForceBingSafeSearch", 2));
        }
    }
    match rules.youtube {
        YoutubeMode::Off => {}
        YoutubeMode::Moderate => out.push(dword(key, "ForceYouTubeRestrict", 1)),
        YoutubeMode::Strict => out.push(dword(key, "ForceYouTubeRestrict", 2)),
    }
    if key == REG_CHROMIUM[1] {
        out.push(dword(key, "TorDisabled", 1));
        out.push(dword(key, "BraveVPNDisabled", 1));
    }
    out
}

/// What the registry has to hold while the computer has a policy (5.5.1–5.5.5).
fn desired(browsers: [&Browser; 2], rules: &BrowserRules) -> Vec<RegValue> {
    let browsers = browsers.into_iter().chain(&OTHERS);
    let mut out: Vec<_> = browsers.flat_map(|b| chromium(b, rules)).collect();
    out.extend([
        dword(REG_FIREFOX_DOH, "Enabled", 0),
        dword(REG_FIREFOX_DOH, "Locked", 1),
        text(REG_FIREFOX_PROXY.into(), "Mode", "system"),
        dword(REG_FIREFOX_PROXY, "Locked", 1),
        RegValue {
            key: REG_FIREFOX.into(),
            name: "ExtensionSettings",
            data: RegData::Multi(r#"{"*": {"installation_mode": "blocked"}}"#.into()),
        },
    ]);
    if !rules.browser.incognito {
        out.push(dword(REG_FIREFOX, "DisablePrivateBrowsing", 1));
    }
    if !rules.browser.devtools {
        out.push(dword(REG_FIREFOX, "DisableDeveloperTools", 1));
    }
    if rules.lock_proxy {
        out.push(dword(REG_INTERNET_SETTINGS, PROXY_PER_USER, 0));
    }
    out
}

/// Everything that `desired` can ask for. Only these values may be deleted.
fn possible(browsers: [&Browser; 2]) -> BTreeSet<RegValue> {
    // Up to 0.9.1 Edge got the name that only Chrome knows.
    let mut all = BTreeSet::from([dword(REG_EDGE, CHROME.add_person, 0)]);
    for bits in 0..32 {
        for youtube in [YoutubeMode::Off, YoutubeMode::Moderate, YoutubeMode::Strict] {
            let rules = BrowserRules {
                browser: BrowserPolicy {
                    force_extension: bits & 1 != 0,
                    incognito: bits & 2 != 0,
                    devtools: bits & 4 != 0,
                },
                safe_search: bits & 8 != 0,
                youtube,
                lock_proxy: bits & 16 != 0,
            };
            all.extend(desired(browsers, &rules));
        }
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
        let now = registry.get(value)?;
        // The school may have its own list of extensions for Firefox in this single value.
        let foreign = matches!((&value.data, &now), (RegData::Multi(_), Some(_)));
        if !foreign && now.as_ref() != Some(&value.data) {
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
    rules: Option<&BrowserRules>,
) -> Result<(), R::Error> {
    let browsers = [&CHROME, &EDGE];
    let wanted = rules.map(|r| desired(browsers, r)).unwrap_or_default();
    apply(registry, &wanted, &possible(browsers))
}

/// 0: every user has the proxy of the computer.
pub const PROXY_PER_USER: &str = "ProxySettingsPerUser";

/// What the registry says about the proxy of Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProxyState {
    pub locked: bool,
    /// The computer itself has a proxy.
    pub machine: bool,
    /// `None`: nobody has logged on. Else whether a user has a proxy.
    pub user: Option<bool>,
}

impl ProxyState {
    /// The proxy of a user is the only way to the internet in some schools, and the lock would
    /// take it away (V02C-06). A lock that exists stays: a student could else set a proxy to
    /// open it.
    pub fn may_lock(self) -> bool {
        self.locked || self.machine || self.user == Some(false)
    }

    /// The student can change the proxy, and the teacher has to know it.
    pub fn is_open(self) -> bool {
        !self.may_lock() && self.user == Some(true)
    }
}

/// An outbound rule that blocks a remote port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockRule {
    pub name: &'static str,
    pub protocol: &'static str,
    pub remote_port: u16,
    /// Only the people who work at the computer. The services of Windows and of Linor may ask
    /// the outer servers.
    pub people_only: bool,
}

/// Rules that the firewall has to hold (5.7). A program of the student can choose its source
/// port, so the DNS rules look at the user and not at the port (V02S-09).
pub fn desired_block_rules(has_policy: bool, dns: bool) -> Vec<BlockRule> {
    let mut rules = Vec::new();
    if !has_policy {
        return rules;
    }
    let mut add = |names: [&'static str; 2], remote_port, people_only| {
        for (name, protocol) in names.into_iter().zip(["TCP", "UDP"]) {
            rules.push(BlockRule {
                name,
                protocol,
                remote_port,
                people_only,
            });
        }
    };
    add(FW_BLOCK_DOT, PORT_DOT, false);
    if dns {
        add(FW_BLOCK_DNS, PORT_DNS, true);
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

    fn policy(force_extension: bool, incognito: bool, devtools: bool) -> BrowserRules {
        BrowserRules {
            browser: BrowserPolicy {
                force_extension,
                incognito,
                devtools,
            },
            safe_search: devtools,
            youtube: if incognito {
                YoutubeMode::Strict
            } else {
                YoutubeMode::Off
            },
            lock_proxy: force_extension,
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
            let rules = policy(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            let p = &rules.browser;
            let got = desired([&STORE, &EDGE], &rules);
            for browser in [&STORE, &EDGE].into_iter().chain(&OTHERS) {
                let get = |name| find(&got, browser.key, name);
                let number = |n| Some(RegData::Dword(n));
                assert_eq!(get("DnsOverHttpsMode"), Some(RegData::Text("off".into())));
                let devtools = if p.devtools { 0 } else { 2 };
                assert_eq!(get("DeveloperToolsAvailability"), number(devtools));
                assert_eq!(get("BrowserGuestModeEnabled"), number(0));
                assert_eq!(get(browser.add_person), number(0));
                assert_eq!(get(browser.private_mode), number(u32::from(!p.incognito)));
                assert_eq!(get("ProxyMode"), Some(RegData::Text("system".into())));
                let safe = rules.safe_search.then_some(RegData::Dword(1));
                assert_eq!(get("ForceGoogleSafeSearch"), safe);
                let youtube = p.incognito.then_some(RegData::Dword(2));
                assert_eq!(get("ForceYouTubeRestrict"), youtube);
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
                    let wanted = forced || list == "Blocklist";
                    let want = wanted.then(|| RegData::Text(value.into()));
                    assert_eq!(find(&got, &key, LIST_ENTRY), want, "{key}");
                }
            }
            let settings = REG_INTERNET_SETTINGS;
            let proxy = find(&got, settings, PROXY_PER_USER);
            assert_eq!(proxy, rules.lock_proxy.then_some(RegData::Dword(0)));
            let tools = find(&got, REG_FIREFOX, "DisableDeveloperTools");
            assert_eq!(tools, (!p.devtools).then_some(RegData::Dword(1)));
            let private = find(&got, REG_FIREFOX, "DisablePrivateBrowsing");
            assert_eq!(private, (!p.incognito).then_some(RegData::Dword(1)));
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
        assert_eq!(registry.get(&foreign).unwrap(), Some(foreign.data.clone()));
        assert_eq!(registry.values.borrow().len(), forced.len() + 2);
        apply(&registry, &wanted, &all).unwrap();
        assert_eq!(registry.values.borrow().len(), wanted.len() + 2);
        apply(&registry, &[], &all).unwrap();
        assert_eq!(registry.values.borrow().len(), 2);
    }

    #[test]
    fn firefox_extensions_of_the_school_stay() {
        let registry = Fake::default();
        let theirs = RegValue {
            key: REG_FIREFOX.into(),
            name: "ExtensionSettings",
            data: RegData::Multi("{}".into()),
        };
        registry.set(&theirs).unwrap();
        for rules in [Some(policy(true, false, false)), None] {
            apply_browser_policy(&registry, rules.as_ref()).unwrap();
            assert_eq!(registry.get(&theirs).unwrap(), Some(theirs.data.clone()));
        }
    }

    #[test]
    fn proxy_of_a_user_is_not_taken_away() {
        let state = |locked, machine, user| ProxyState {
            locked,
            machine,
            user,
        };
        for (state, may_lock, open) in [
            (state(false, false, Some(false)), true, false),
            (state(false, false, Some(true)), false, true),
            (state(false, true, Some(true)), true, false),
            (state(true, false, Some(true)), true, false),
            (state(false, false, None), false, false),
        ] {
            assert_eq!(state.may_lock(), may_lock, "{state:?}");
            assert_eq!(state.is_open(), open, "{state:?}");
        }
    }

    #[test]
    fn without_a_policy_nothing_stays() {
        let registry = Fake::default();
        let rules = BrowserRules::new(&PolicySettings::default(), true);
        apply_browser_policy(&registry, Some(&rules)).unwrap();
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
        assert!(dot.iter().all(|r| r.remote_port == 853 && !r.people_only));
        let all = desired_block_rules(true, true);
        assert_eq!(all[..2], dot);
        assert_eq!(all.len(), 4);
        assert!(all[2..]
            .iter()
            .all(|r| r.remote_port == 53 && r.people_only));
    }
}
