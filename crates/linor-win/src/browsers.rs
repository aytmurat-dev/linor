//! Browser policies in the registry.

use crate::error::{Result, WinError};
use crate::registry::{
    delete_value, get_dword, get_multi_string, get_string, logged_on_users, set_dword,
    set_multi_string, set_string, user_dword, user_string,
};
use linor_core::consts::REG_INTERNET_SETTINGS;
use linor_core::hardening::{
    apply_browser_policy, BrowserRules, ProxyState, RegData, RegValue, Registry, PROXY_PER_USER,
};
use linor_core::policy::base::PolicySettings;

/// Proxy of Windows, below the computer and below every user.
const PROXY_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Internet Settings";

struct Windows;

impl Registry for Windows {
    type Error = WinError;

    fn get(&self, value: &RegValue) -> Result<Option<RegData>> {
        let RegValue { key, name, data } = value;
        // Another type is an error of the read, and `set` replaces the value.
        let found = match data {
            RegData::Text(_) => get_string(key, name).map(|v| v.map(RegData::Text)),
            RegData::Multi(_) => get_multi_string(key, name)
                .map(|v| (!v.is_empty()).then(|| RegData::Multi(v.join("\n")))),
            RegData::Dword(_) => get_dword(key, name).map(|v| v.map(RegData::Dword)),
        };
        Ok(found.unwrap_or_default())
    }

    fn set(&self, value: &RegValue) -> Result<()> {
        match &value.data {
            RegData::Text(text) => set_string(&value.key, value.name, text),
            RegData::Multi(line) => {
                set_multi_string(&value.key, value.name, std::slice::from_ref(line))
            }
            RegData::Dword(number) => set_dword(&value.key, value.name, *number),
        }
    }

    fn delete(&self, value: &RegValue) -> Result<()> {
        delete_value(&value.key, value.name)
    }
}

/// `text` and `number` read a value of `PROXY_KEY`.
fn has_proxy(
    text: impl Fn(&str) -> Result<Option<String>>,
    number: impl Fn(&str) -> Result<Option<u32>>,
) -> bool {
    let filled = |name| matches!(text(name), Ok(Some(value)) if !value.is_empty());
    filled("AutoConfigURL")
        || (matches!(number("ProxyEnable"), Ok(Some(on)) if on != 0) && filled("ProxyServer"))
}

fn proxy_state() -> Result<ProxyState> {
    let users = logged_on_users()?;
    let user = |sid: &String| {
        has_proxy(
            |name| user_string(sid, PROXY_KEY, name),
            |name| user_dword(sid, PROXY_KEY, name),
        )
    };
    Ok(ProxyState {
        locked: get_dword(REG_INTERNET_SETTINGS, PROXY_PER_USER)? == Some(0),
        machine: has_proxy(
            |name| get_string(PROXY_KEY, name),
            |name| get_dword(PROXY_KEY, name),
        ),
        user: (!users.is_empty()).then(|| users.iter().any(user)),
    })
}

/// Applies the settings of the policy (5.5.6); without a policy the values are deleted.
/// Returns whether the proxy of the user had to stay open.
pub fn set_policy(settings: Option<&PolicySettings>) -> Result<bool> {
    let Some(settings) = settings else {
        apply_browser_policy(&Windows, None)?;
        return Ok(false);
    };
    let proxy = proxy_state()?;
    let rules = BrowserRules::new(settings, proxy.may_lock());
    apply_browser_policy(&Windows, Some(&rules))?;
    Ok(proxy.is_open())
}
