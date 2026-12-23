//! Browser policies in the registry.

use crate::error::Result;
use crate::registry::{delete_value, get_dword, get_string, set_dword, set_string};
use linor_core::consts::{REG_CHROME, REG_EDGE, REG_FIREFOX_DOH};

const DOH_MODE: &str = "DnsOverHttpsMode";
const DOH_OFF: &str = "off";
const FIREFOX: [(&str, u32); 2] = [("Enabled", 0), ("Locked", 1)];

/// Turns the encrypted DNS of the browsers off, or gives the choice back (2.4.11).
pub fn forbid_encrypted_dns(on: bool) -> Result<()> {
    for key in [REG_CHROME, REG_EDGE] {
        if !on {
            delete_value(key, DOH_MODE)?;
        } else if get_string(key, DOH_MODE)?.as_deref() != Some(DOH_OFF) {
            set_string(key, DOH_MODE, DOH_OFF)?;
        }
    }
    for (name, value) in FIREFOX {
        if !on {
            delete_value(REG_FIREFOX_DOH, name)?;
        } else if get_dword(REG_FIREFOX_DOH, name)? != Some(value) {
            set_dword(REG_FIREFOX_DOH, name, value)?;
        }
    }
    Ok(())
}
