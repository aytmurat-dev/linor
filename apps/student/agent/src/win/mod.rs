//! Windows part of the agent.

pub mod children;
pub mod ensure;
pub mod links;
pub mod service;

use crate::platform::Platform;
use anyhow::{Context, Result};
use linor_core::consts::KF_FOCUS;
use linor_core::proto::PowerAction;
use linor_win::proc::{run_hidden, system_exe};
use linor_win::{kf, session};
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
                let active = session::active_session().context("nobody is logged on")?;
                return Ok(session::logoff(active.id)?);
            }
        };
        let args = [flag, "/t", &delay_s.to_string()];
        run_hidden(&system_exe("shutdown.exe"), &args, Duration::from_secs(30))?
            .check("shutdown.exe")?;
        Ok(())
    }

    fn set_focus_keys(&self, on: bool) -> Result<()> {
        set_keys(KF_FOCUS, on)
    }
}

pub(crate) fn set_keys(ids: &[&str], on: bool) -> Result<()> {
    let unknown = kf::set_many(ids, on)?;
    if !unknown.is_empty() {
        tracing::warn!("Keyboard Filter does not know: {}", unknown.join(", "));
    }
    Ok(())
}
