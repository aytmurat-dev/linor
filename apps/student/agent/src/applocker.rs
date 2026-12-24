//! Keeps the AppLocker policy of the computer and reads what it stopped (5.6.6-5.6.8).

use crate::app::App;
use crate::nmh::Seen;
use crate::run::backoff;
use linor_core::applocker::{build_xml, is_policy_test, EventMarks};
use linor_core::consts::{
    APPLOCKER_INTERVAL_MS, APPLOCKER_LOG_MS, APPLOCKER_READ_MS, APPLOCKER_UI_TRIES,
    ENSURE_STATE_INTERVAL_MS,
};
use linor_core::policy::base::ApplockerMode;
use linor_core::policy::effective;
use serde_json::json;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::MissedTickBehavior;

/// Different programs that are remembered to keep the log short.
const SEEN_MAX: usize = 256;

pub struct Applocker {
    /// The policy in force; `None` until the first one is set.
    applied: Option<(ApplockerMode, String)>,
    /// Policy that stopped the student UI and is therefore only watched.
    harmful: Option<u64>,
    failures: u32,
    retry_at: Option<Instant>,
    read_at: Option<Instant>,
    marks: Option<EventMarks>,
    seen: Seen<String>,
}

impl Default for Applocker {
    fn default() -> Self {
        Self {
            applied: None,
            harmful: None,
            failures: 0,
            retry_at: None,
            read_at: None,
            marks: None,
            seen: Seen::new(APPLOCKER_LOG_MS, SEEN_MAX),
        }
    }
}

impl Applocker {
    /// What the policy and the lesson ask for.
    fn wanted(&self, app: &App) -> (ApplockerMode, String) {
        let Some(policy) = app.guard.policy() else {
            return (ApplockerMode::Off, String::new());
        };
        let apps = &policy.base.settings.apps;
        let mode = match apps.applocker {
            ApplockerMode::Off => return (ApplockerMode::Off, String::new()),
            ApplockerMode::Enforce if self.harmful == Some(policy.base.serial) => {
                ApplockerMode::Audit
            }
            mode => mode,
        };
        let layer = app.guard.layer();
        let dev_mode = layer.is_some_and(|l| effective(&policy.base, &l.layer).dev_mode);
        (mode, build_xml(mode, &apps.allow_paths, dev_mode))
    }

    /// One round. It starts PowerShell only when there is something to do.
    pub fn step(&mut self, app: &App, now: Instant) {
        let enforced = matches!(self.applied, Some((ApplockerMode::Enforce, _)));
        let blocked = enforced && app.ui_blocked.load(Ordering::SeqCst) >= APPLOCKER_UI_TRIES;
        if blocked && self.harmful != app.guard.serial() {
            tracing::error!("AppLocker stops the student UI, from now on it only watches");
            self.harmful = app.guard.serial();
        }
        let wanted = self.wanted(app);
        if self.applied.as_ref() != Some(&wanted) {
            if self.retry_at.is_some_and(|at| now < at) {
                return;
            }
            let xml = (wanted.0 != ApplockerMode::Off).then_some(&*wanted.1);
            if let Err(e) = app.platform.set_applocker(xml) {
                tracing::error!("AppLocker: {e:#}");
                self.failures += 1;
                let max = Duration::from_millis(ENSURE_STATE_INTERVAL_MS);
                self.retry_at = Some(now + backoff(self.failures, max));
                return;
            }
            tracing::info!(mode = ?wanted.0, "AppLocker");
            app.ui_blocked.store(0, Ordering::SeqCst);
            self.applied = Some(wanted);
            self.failures = 0;
            self.retry_at = None;
        }
        let off = matches!(self.applied, Some((ApplockerMode::Off, _)));
        if off || self.read_at.is_some_and(|at| now < at) {
            return;
        }
        self.read_at = Some(now + Duration::from_millis(APPLOCKER_READ_MS));
        self.read(app);
    }

    fn read(&mut self, app: &App) {
        let found = match app.platform.applocker_events(self.marks) {
            Ok(found) => found,
            Err(e) => return tracing::error!("events of AppLocker: {e:#}"),
        };
        self.marks = Some(found.marks);
        for path in found.paths {
            let new = !path.is_empty() && !is_policy_test(&path);
            if new && self.seen.due(path.to_lowercase(), app.clock.now_ms()) {
                let detail = json!({"exe": path, "source": "applocker"});
                app.db.log_event("app_block", None, Some(&detail));
            }
        }
    }
}

pub async fn applocker_loop(app: Arc<App>) {
    if !app.cfg.applocker {
        return;
    }
    let mut every = tokio::time::interval(Duration::from_millis(APPLOCKER_INTERVAL_MS));
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut state = Applocker::default();
    loop {
        every.tick().await;
        let here = app.clone();
        let work = move || {
            state.step(&here, Instant::now());
            state
        };
        state = match tokio::task::spawn_blocking(work).await {
            Ok(state) => state,
            Err(e) => {
                tracing::error!("AppLocker: {e}");
                Applocker::default()
            }
        };
    }
}
