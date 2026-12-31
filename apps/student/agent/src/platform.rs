//! What the agent asks from the operating system.

use crate::soft::Times;
use anyhow::Result;
use linor_core::applocker::{AppEvents, EventMarks};
use linor_core::dnscfg::Adapter;
use linor_core::freeze::{UwfCmd, UwfStatus};
use linor_core::installs::FileInfo;
use linor_core::proto::PowerAction;
use linor_core::restrict::{ActiveUser, Wanted};
use linor_core::soft::{InstalledProgram, InstallerExt, InstallerKind, Removed};
use linor_core::updaters::{Change, Updaters};
use std::net::Ipv4Addr;
use std::path::Path;

/// Calls may block; the agent runs them outside the async workers.
pub trait Platform: Send + Sync + 'static {
    /// Windows user of the active session.
    fn active_user(&self) -> Option<String>;
    /// Starts the action after `delay_s` seconds and returns at once. A logoff ends only the
    /// session that is active now.
    fn power(&self, action: PowerAction, delay_s: u32) -> Result<()>;
    fn adapters(&self) -> Result<Vec<Adapter>>;
    /// Broadcast addresses of the networks this computer is in.
    fn broadcasts(&self) -> Vec<Ipv4Addr> {
        Vec::new()
    }
    /// Sets the DNS servers of an adapter to the local proxy.
    fn use_dns_proxy(&self, index: u32) -> Result<()>;
    /// Gives the adapters the DNS servers back that they had before the proxy.
    fn restore_dns(&self, data_dir: &Path) -> Result<()>;
    /// Ends the programs of the student that hold the port, and returns their names.
    fn free_port(&self, port: u16) -> Result<Vec<String>>;
    /// Empties the DNS cache of Windows.
    fn flush_dns(&self) -> Result<()>;
    /// Free bytes on the disk of `dir`.
    fn free_space(&self, dir: &Path) -> Result<u64>;
    /// Version of the installed launcher; an unknown one is older than any other.
    fn launcher_version(&self) -> String;
    /// Edition and build number, for the support.
    fn windows_version(&self) -> String {
        "-".into()
    }
    /// Milliseconds since the start of Windows.
    fn uptime_ms(&self) -> i64;
    /// Different after every start of Windows, whatever the clock shows.
    fn boot_id(&self) -> Result<String>;
    /// Installed memory in bytes.
    fn memory(&self) -> Result<u64>;
    fn uwf_status(&self) -> Result<UwfStatus>;
    fn uwf(&self, cmd: &UwfCmd) -> Result<()>;
    /// Makes sure that the folder of the students exists and has its rights.
    fn prepare_shared_dir(&self) -> Result<()>;
    /// Settings of Windows and the shortcut to the folder of the students.
    fn prepare_freeze(&self, folder_name: &str) -> Result<()>;
    fn updaters(&self) -> Result<Updaters>;
    fn change_updater(&self, change: &Change) -> Result<()>;
    /// Downloads new virus definitions; may take minutes.
    fn update_defender(&self) -> Result<()>;
    /// Programs of the active session: number of the process and name of the file.
    fn session_programs(&self) -> Result<Vec<(u32, String)>>;
    /// Ends a process if it still has this file name.
    fn end_program(&self, pid: u32, name: &str) -> Result<()>;
    /// Sets the AppLocker policy; `None` removes the one that Linor has set.
    fn set_applocker(&self, xml: Option<&str>) -> Result<()>;
    /// What AppLocker stopped since `after`. Without `after` only the end of the logs.
    fn applocker_events(&self, after: Option<EventMarks>) -> Result<AppEvents>;
    /// Programs for everybody and the ones of the present user.
    fn installed_programs(&self) -> Result<Vec<InstalledProgram>>;
    /// Signature and names of an installer that students cannot change; it is not started.
    fn describe_installer(&self, file: &Path, kind: InstallerKind) -> Result<FileInfo>;
    /// Runs an installer without a window and waits for everything that it starts. Returns its
    /// exit code; `None`: it did not end in time.
    fn install_program(
        &self,
        file: &Path,
        ext: InstallerExt,
        args: &str,
        log: &Path,
        times: &Times,
    ) -> Result<Option<i32>>;
    /// The command comes from the registry of this computer. `tmp`: folder for temporary files.
    fn remove_program(
        &self,
        key: &str,
        name: &str,
        args: Option<&str>,
        tmp: &Path,
        times: &Times,
    ) -> Result<Removed>;
    /// The user of the active session and the rights of the account.
    fn session_user(&self) -> Result<Option<ActiveUser>>;
    /// Sets the wanted values and gives back what is not wanted any more, for the computer and
    /// this user. Returns whether the group policy of the school has decided one of them.
    fn restrict(&self, sid: Option<&str>, wanted: &Wanted) -> Result<bool>;
    /// A folder where students can only read.
    fn prepare_public_dir(&self, dir: &Path) -> Result<()>;
    /// Turns the Keyboard Filter keys that matter only during a lock on or off.
    fn set_focus_keys(&self, on: bool) -> Result<()>;
}
