//! Closes the programs that the policy or the lesson forbids (5.6.2).

use crate::app::App;
use crate::events::Event;
use crate::nmh::Seen;
use linor_core::consts::{APP_BLOCK_LOG_MS, APP_GUARD_INTERVAL_MS};
use linor_core::proto::{BlockedEvent, RULE_APP, RULE_APP_BASE};
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::MissedTickBehavior;

/// A policy names no more programs than this at once in the log.
const SEEN_MAX: usize = 256;

/// The programs that must not run. The names are in lower case.
fn forbidden<'a>(
    programs: &'a [(u32, String)],
    names: &'a BTreeSet<String>,
) -> impl Iterator<Item = &'a (u32, String)> {
    programs
        .iter()
        .filter(|(_, name)| names.contains(&name.to_lowercase()))
}

impl App {
    /// `apps.deny_exe` and the `block_exe` of the lesson.
    fn denied_programs(&self) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        if let Some(policy) = self.guard.policy() {
            names.extend(policy.base.settings.apps.deny_exe.iter().cloned());
        }
        if let Some(stored) = self.guard.layer() {
            names.extend(stored.layer.block_exe.iter().cloned());
        }
        names
    }

    /// The program in front when the lesson allows only some and this is not one of them. The
    /// ones behind stay: many work without a window that the student sees.
    fn strange_program(&self) -> Option<String> {
        let exe = self.active_app()?.exe.to_lowercase();
        self.guard.layer()?.layer.is_strange(&exe).then_some(exe)
    }

    /// Ends the forbidden programs and returns their names.
    fn close_forbidden(&self) -> anyhow::Result<BTreeSet<String>> {
        let mut denied = self.denied_programs();
        denied.extend(self.strange_program());
        let mut closed = BTreeSet::new();
        // Mostly there is nothing to look for.
        if denied.is_empty() {
            return Ok(closed);
        }
        let programs = self.platform.session_programs()?;
        for (pid, name) in forbidden(&programs, &denied) {
            match self.platform.end_program(*pid, name) {
                Ok(()) => {
                    closed.insert(name.to_lowercase());
                }
                // It may have ended by itself.
                Err(e) => tracing::warn!(pid, name, "cannot end the program: {e:#}"),
            }
        }
        Ok(closed)
    }
}

pub async fn guard_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(Duration::from_millis(APP_GUARD_INTERVAL_MS));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut seen = Seen::new(APP_BLOCK_LOG_MS, SEEN_MAX);
    loop {
        every.tick().await;
        let here = app.clone();
        let closed = match tokio::task::spawn_blocking(move || here.close_forbidden()).await {
            Ok(Ok(closed)) => closed,
            Ok(Err(e)) => {
                tracing::error!("list of the programs: {e:#}");
                continue;
            }
            Err(e) => {
                tracing::error!("list of the programs: {e}");
                continue;
            }
        };
        for exe in closed {
            let now = app.clock.now_ms();
            if !seen.due(exe.clone(), now) {
                continue;
            }
            tracing::info!(exe, "app_block");
            let detail = json!({"exe": exe, "source": "guard"});
            app.db.log_event("app_block", None, Some(&detail));
            let base = app.guard.policy();
            let base = base.is_some_and(|p| p.base.settings.apps.deny_exe.contains(&exe));
            let rule = if base { RULE_APP_BASE } else { RULE_APP };
            app.send_event(Event::Blocked(BlockedEvent {
                ts_ms: now,
                host: exe.clone(),
                rule: rule.to_owned(),
            }));
            app.notice("app_blocked", &[("app", exe)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_forbidden_names() {
        let programs = [
            (1, "Telegram.exe".to_owned()),
            (2, "telegram.exe.bak".to_owned()),
            (3, "chrome.exe".to_owned()),
            (4, "TELEGRAM.EXE".to_owned()),
        ];
        let names = BTreeSet::from(["telegram.exe".to_owned()]);
        let pids: Vec<u32> = forbidden(&programs, &names).map(|(pid, _)| *pid).collect();
        assert_eq!(pids, [1, 4]);
        assert_eq!(forbidden(&programs, &BTreeSet::new()).count(), 0);
    }
}
