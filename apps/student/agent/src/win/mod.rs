//! Windows part of the agent.

pub mod children;
pub mod ensure;
pub mod links;
pub mod service;

use crate::platform::Platform;
use crate::soft::Times;
use crate::state::state_file;
use anyhow::{Context, Result};
use linor_core::applocker::{AppEvents, EventMarks};
use linor_core::consts::{
    APPLOCKER_BEFORE_FILE, APPLOCKER_FILE, DEFENDER_UPDATE_EXE, KF_FOCUS, LINOR_DATA_DIR,
    LINOR_DATA_SDDL, PUBLIC_SDDL, REG_BOOT_KEY, REG_KEY, REG_LAUNCHER_VERSION, TMP_DIR,
    WINDOWS_BEFORE_FILE,
};
use linor_core::crypto::random_bytes;
use linor_core::dnscfg::Adapter;
use linor_core::freeze::{UwfCmd, UwfStatus};
use linor_core::installs::FileInfo;
use linor_core::proto::PowerAction;
use linor_core::restrict::{ActiveUser, Wanted};
use linor_core::soft::{InstalledProgram, InstallerExt, InstallerKind, Removed};
use linor_core::updaters::{Change, Updaters};
use linor_win::paths::data_dir;
use linor_win::proc::{run_hidden, system_exe};
use linor_win::{
    applocker, fs, kf, netcfg, process, registry, restrict, session, soft, sysinfo, updaters, uwf,
};
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Duration;

pub struct WindowsPlatform;

impl Platform for WindowsPlatform {
    fn active_user(&self) -> Option<String> {
        session::active_session().map(|s| s.user)
    }

    fn power(&self, action: PowerAction, delay_s: u32) -> Result<()> {
        let flag = match action {
            PowerAction::Shutdown => "/s",
            PowerAction::Restart => "/r",
            PowerAction::Logoff => {
                // Nobody is logged on: that is what the teacher wants.
                return session::active_session().map_or(Ok(()), |s| logoff(s.id, delay_s));
            }
        };
        let run = move |args: &[&str]| -> Result<()> {
            run_hidden(&system_exe("shutdown.exe"), args, Duration::from_secs(30))?
                .check("shutdown.exe")?;
            Ok(())
        };
        if delay_s == 0 {
            return run(&[flag, "/t", "0"]);
        }
        // Not `shutdown /t`: every user can cancel that with `shutdown /a`. The user has been
        // warned, so an open program does not stop it, as with `/t`.
        std::thread::Builder::new()
            .name("power".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_secs(delay_s.into()));
                if let Err(e) = run(&[flag, "/t", "0", "/f"]) {
                    tracing::error!("{flag}: {e:#}");
                }
            })?;
        Ok(())
    }

    fn adapters(&self) -> Result<Vec<Adapter>> {
        Ok(netcfg::adapters()?)
    }

    fn broadcasts(&self) -> Vec<Ipv4Addr> {
        let list = linor_win::net::ipv4_interfaces().unwrap_or_else(|e| {
            tracing::error!("interfaces: {e}");
            Vec::new()
        });
        list.into_iter().map(|i| i.broadcast).collect()
    }

    fn use_dns_proxy(&self, index: u32) -> Result<()> {
        Ok(netcfg::set_dns(index, &netcfg::PROXY)?)
    }

    fn restore_dns(&self, data_dir: &Path) -> Result<()> {
        Ok(netcfg::guard_dns_restore(data_dir)?)
    }

    fn flush_dns(&self) -> Result<()> {
        run_hidden(
            &system_exe("ipconfig.exe"),
            &["/flushdns"],
            Duration::from_secs(30),
        )?
        .check("ipconfig.exe")?;
        Ok(())
    }

    fn free_space(&self, dir: &Path) -> Result<u64> {
        Ok(fs::free_space(dir)?)
    }

    fn free_port(&self, port: u16) -> Result<Vec<String>> {
        Ok(process::free_port(port)?)
    }

    fn windows_version(&self) -> String {
        registry::windows_version()
    }

    fn launcher_version(&self) -> String {
        match registry::get_string(REG_KEY, REG_LAUNCHER_VERSION) {
            Ok(Some(version)) => return version,
            Ok(None) => tracing::error!("{REG_LAUNCHER_VERSION} is missing"),
            Err(e) => tracing::error!("{REG_LAUNCHER_VERSION}: {e}"),
        }
        "0.0.0".into()
    }

    fn uptime_ms(&self) -> i64 {
        i64::try_from(sysinfo::uptime_ms()).unwrap_or(i64::MAX)
    }

    fn boot_id(&self) -> Result<String> {
        let new = hex::encode(random_bytes::<8>()?);
        Ok(registry::boot_string(REG_BOOT_KEY, "Id", &new)?)
    }

    fn memory(&self) -> Result<u64> {
        Ok(sysinfo::total_memory()?)
    }

    fn uwf_status(&self) -> Result<UwfStatus> {
        Ok(uwf::status()?)
    }

    fn uwf(&self, cmd: &UwfCmd) -> Result<()> {
        Ok(uwf::run(cmd)?)
    }

    fn prepare_shared_dir(&self) -> Result<()> {
        Ok(fs::ensure_root_dir(
            Path::new(LINOR_DATA_DIR),
            LINOR_DATA_SDDL,
        )?)
    }

    fn prepare_freeze(&self, folder_name: &str) -> Result<()> {
        uwf::prepare_windows()?;
        let tmp = data_dir().join(TMP_DIR);
        // Only a convenience: the folder works without it.
        if let Err(e) = uwf::desktop_shortcut(Path::new(LINOR_DATA_DIR), folder_name, &tmp) {
            tracing::error!("shortcut: {e}");
        }
        Ok(())
    }

    fn updaters(&self) -> Result<Updaters> {
        Ok(updaters::read()?)
    }

    fn change_updater(&self, change: &Change) -> Result<()> {
        Ok(updaters::change(change)?)
    }

    fn update_defender(&self) -> Result<()> {
        let limit = Duration::from_secs(1800);
        run_hidden(Path::new(DEFENDER_UPDATE_EXE), &["-SignatureUpdate"], limit)?
            .check("MpCmdRun.exe")?;
        Ok(())
    }

    fn session_programs(&self) -> Result<Vec<(u32, String)>> {
        let Some(active) = session::active_session() else {
            return Ok(Vec::new());
        };
        let list = process::session_programs(active.id)?;
        Ok(list.into_iter().map(|p| (p.pid, p.name)).collect())
    }

    fn end_program(&self, pid: u32, name: &str) -> Result<()> {
        process::kill_named(pid, name)?;
        Ok(())
    }

    fn set_applocker(&self, xml: Option<&str>) -> Result<()> {
        let before = state_file(&data_dir(), APPLOCKER_BEFORE_FILE);
        match xml {
            Some(xml) => {
                let file = data_dir().join(TMP_DIR).join(APPLOCKER_FILE);
                applocker::apply(xml, &file, &before)?;
            }
            None => applocker::clear(&before)?,
        }
        Ok(())
    }

    fn applocker_events(&self, after: Option<EventMarks>) -> Result<AppEvents> {
        Ok(applocker::events(after)?)
    }

    fn installed_programs(&self) -> Result<Vec<InstalledProgram>> {
        let sid = session::active_user_sid().unwrap_or_else(|e| {
            tracing::warn!("programs of the user: {e}");
            None
        });
        Ok(soft::installed(sid.as_deref())?)
    }

    fn describe_installer(&self, file: &Path, kind: InstallerKind) -> Result<FileInfo> {
        Ok(soft::describe(file, kind)?)
    }

    fn install_program(
        &self,
        file: &Path,
        ext: InstallerExt,
        args: &str,
        log: &Path,
        times: &Times,
    ) -> Result<Option<i32>> {
        let tmp = log.parent().context("folder of the log")?;
        Ok(soft::install(file, ext, args, log, &limits(times, tmp))?)
    }

    fn remove_program(
        &self,
        key: &str,
        name: &str,
        args: Option<&str>,
        tmp: &Path,
        times: &Times,
    ) -> Result<Removed> {
        Ok(soft::remove(key, name, args, &limits(times, tmp))?)
    }

    fn session_user(&self) -> Result<Option<ActiveUser>> {
        Ok(session::active_user()?)
    }

    fn restrict(&self, sid: Option<&str>, wanted: &Wanted) -> Result<bool> {
        let before = state_file(&data_dir(), WINDOWS_BEFORE_FILE);
        Ok(restrict::apply(&before, sid, wanted)?)
    }

    fn prepare_public_dir(&self, dir: &Path) -> Result<()> {
        Ok(fs::ensure_root_dir(dir, PUBLIC_SDDL)?)
    }

    fn set_focus_keys(&self, on: bool) -> Result<()> {
        set_keys(KF_FOCUS, on)
    }
}

fn limits<'a>(times: &Times, tmp: &'a Path) -> soft::Limits<'a> {
    soft::Limits {
        all: times.step,
        rest: times.remove_wait,
        tmp,
    }
}

/// Windows has no delayed logoff, so a thread waits here. Session numbers are not reused, so
/// somebody who logs on in the meantime is not affected.
fn logoff(id: u32, delay_s: u32) -> Result<()> {
    if delay_s == 0 {
        return Ok(session::logoff(id)?);
    }
    std::thread::Builder::new()
        .name("logoff".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(delay_s.into()));
            if let Err(e) = session::logoff(id) {
                tracing::warn!("logoff of session {id}: {e}");
            }
        })?;
    Ok(())
}

pub(crate) fn set_keys(ids: &[&str], on: bool) -> Result<()> {
    let unknown = kf::set_many(ids, on)?;
    if !unknown.is_empty() {
        tracing::warn!("Keyboard Filter does not know: {}", unknown.join(", "));
    }
    Ok(())
}
