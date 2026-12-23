//! Browser policies in the registry.

use crate::error::{Result, WinError};
use crate::registry::{delete_value, get_dword, get_string, set_dword, set_string};
use linor_core::hardening::{apply_browser_policy, RegData, RegValue, Registry};
use linor_core::policy::base::BrowserPolicy;

struct Windows;

impl Registry for Windows {
    type Error = WinError;

    fn get(&self, value: &RegValue) -> Result<Option<RegData>> {
        let RegValue { key, name, data } = value;
        // Another type is an error of the read, and `set` replaces the value.
        let found = match data {
            RegData::Text(_) => get_string(key, name).map(|v| v.map(RegData::Text)),
            RegData::Dword(_) => get_dword(key, name).map(|v| v.map(RegData::Dword)),
        };
        Ok(found.unwrap_or_default())
    }

    fn set(&self, value: &RegValue) -> Result<()> {
        match &value.data {
            RegData::Text(text) => set_string(&value.key, value.name, text),
            RegData::Dword(number) => set_dword(&value.key, value.name, *number),
        }
    }

    fn delete(&self, value: &RegValue) -> Result<()> {
        delete_value(&value.key, value.name)
    }
}

/// Applies the settings of the policy (5.5.6); without a policy the values are deleted.
pub fn set_policy(policy: Option<&BrowserPolicy>) -> Result<()> {
    apply_browser_policy(&Windows, policy)
}
