//! What the agent asks from the operating system.

use anyhow::Result;
use linor_core::dnscfg::Adapter;
use linor_core::proto::PowerAction;
use std::path::Path;

/// Calls may block; the agent runs them outside the async workers.
pub trait Platform: Send + Sync + 'static {
    /// Windows user of the active session.
    fn active_user(&self) -> Option<String>;
    /// Starts the action after `delay_s` seconds and returns at once. A logoff ends only the
    /// session that is active now.
    fn power(&self, action: PowerAction, delay_s: u32) -> Result<()>;
    fn adapters(&self) -> Result<Vec<Adapter>>;
    /// Sets the DNS servers of an adapter to the local proxy.
    fn use_dns_proxy(&self, index: u32) -> Result<()>;
    /// Empties the DNS cache of Windows.
    fn flush_dns(&self) -> Result<()>;
    /// Free bytes on the disk of `dir`.
    fn free_space(&self, dir: &Path) -> Result<u64>;
    /// Version of the installed launcher; an unknown one is older than any other.
    fn launcher_version(&self) -> String;
    /// Turns the Keyboard Filter keys that matter only during a lock on or off.
    fn set_focus_keys(&self, on: bool) -> Result<()>;
}
