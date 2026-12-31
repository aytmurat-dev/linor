//! What does not work on this computer; the teacher sees it on the card (H10-01).

use crate::app::{lock, App, Inner};
use linor_core::consts::{
    PROBLEM_ADMIN, PROBLEM_CLIPBOARD, PROBLEM_DB, PROBLEM_DESKTOP, PROBLEM_EXTENSION,
    PROBLEM_HELPER, PROBLEM_LOCK, PROBLEM_UI, PROBLEM_WINDOW,
};
use linor_core::logging::short_text;
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Time for the lock screen to appear.
const LOCK_LATE: Duration = Duration::from_secs(3);
/// Time for the helper and the student UI to start again, for example after a logon.
const HELPER_LATE: Duration = Duration::from_secs(20);

/// Time for the extension of a browser that was opened now.
const EXTENSION_LATE: Duration = Duration::from_secs(15);

/// The name that the extension of this browser gives; `Some("")`: Linor has none for it.
pub(crate) fn browser(exe: &str) -> Option<&'static str> {
    match exe.to_ascii_lowercase().as_str() {
        "chrome.exe" => Some("chrome"),
        "msedge.exe" => Some("edge"),
        "firefox.exe" | "opera.exe" | "brave.exe" | "browser.exe" | "vivaldi.exe" => Some(""),
        _ => None,
    }
}

/// Codes of the problems that exist now.
#[derive(Default)]
pub struct Problems(Mutex<BTreeSet<&'static str>>);

/// The lock screen and the helper that shows it.
#[derive(Default)]
pub struct HelperState {
    pub lock_shown: bool,
    /// The lock is wanted, but nobody sees it since then.
    unlocked_since: Option<Instant>,
    gone_since: Option<Instant>,
    ui_gone_since: Option<Instant>,
    no_extension_since: Option<Instant>,
}

/// The state holds for `limit` already. `since` keeps its beginning.
fn lasts(since: &mut Option<Instant>, bad: bool, limit: Duration) -> bool {
    if !bad {
        *since = None;
        return false;
    }
    since.get_or_insert_with(Instant::now).elapsed() >= limit
}

impl App {
    /// `code`: a `PROBLEM_` constant.
    pub fn set_problem(&self, code: &'static str, on: bool) {
        self.problem_changed(code, on);
    }

    /// Returns whether the problem is new or gone.
    fn problem_changed(&self, code: &'static str, on: bool) -> bool {
        let mut list = lock(&self.problems.0);
        let changed = if on {
            list.insert(code)
        } else {
            list.remove(code)
        };
        drop(list);
        if changed {
            tracing::warn!(code, on, "problem");
            self.changed();
        }
        changed
    }

    /// The helper tells what the pictures of the screen do not show.
    pub(crate) fn unseen(&self, desktop: bool, window: &str, clipboard: bool) {
        if self.problem_changed(PROBLEM_DESKTOP, desktop) && desktop {
            self.db.log_event("desktop", None, None);
        }
        let hidden = !window.is_empty();
        if self.problem_changed(PROBLEM_WINDOW, hidden) && hidden {
            let detail = json!({"exe": short_text(window)});
            self.db.log_event("hidden_window", None, Some(&detail));
        }
        self.set_problem(PROBLEM_CLIPBOARD, clipboard);
    }

    pub fn problems(&self) -> Vec<String> {
        lock(&self.problems.0)
            .iter()
            .map(|code| (*code).to_owned())
            .collect()
    }

    /// The helper tells what the student really sees.
    pub(crate) fn lock_state(&self, shown: bool, error: &str) {
        if !error.is_empty() {
            tracing::error!("lock screen: {error}");
        }
        self.inner().helper.lock_shown = shown;
    }

    /// Called once a second.
    pub(crate) fn check_problems(&self, inner: &mut Inner) {
        // Without a user there is no helper and nothing to lock.
        let user = inner.login.has_session();
        let locked = inner.locked;
        let state = &mut inner.helper;
        let open = user && locked && !state.lock_shown;
        let open = lasts(&mut state.unlocked_since, open, LOCK_LATE);
        let gone = user && !self.helper.is_connected();
        let gone = lasts(&mut state.gone_since, gone, HELPER_LATE);
        let ui_gone = user && !self.ui.is_connected();
        let ui_gone = lasts(&mut state.ui_gone_since, ui_gone, HELPER_LATE);
        let bare = self.sections_open();
        let bare = lasts(&mut state.no_extension_since, bare, EXTENSION_LATE);
        // Somebody who only looks after the computer may be an administrator.
        let at_work = inner.lesson.is_some() || inner.login.student().is_some();
        self.set_problem(PROBLEM_ADMIN, user && inner.user_admin && at_work);
        self.set_problem(PROBLEM_EXTENSION, bare);
        self.set_problem(PROBLEM_LOCK, open);
        self.set_problem(PROBLEM_HELPER, gone);
        self.set_problem(PROBLEM_UI, ui_gone);
        self.set_problem(PROBLEM_DB, self.db.is_failing());
    }

    /// Rules like `youtube.com/shorts` wait for the extension in the browser in front (H03-02).
    fn sections_open(&self) -> bool {
        let rules = self
            .guard
            .engine()
            .is_some_and(|e| !e.path_rules().is_empty());
        let front = self.active_app().and_then(|a| browser(&a.exe));
        rules && front.is_some_and(|b| !lock(&self.browsers).iter().any(|open| open.name == b))
    }

    /// The end of the agent also ends the helper, which must not leave a locked screen behind
    /// (V08C-10). Waits until it has opened the screen, at most two seconds.
    pub async fn open_screen(&self) {
        let shown = {
            let mut inner = self.inner();
            inner.locked = false;
            self.send_lock(&inner);
            inner.helper.lock_shown
        };
        if !shown {
            return;
        }
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if !self.inner().helper.lock_shown {
                return;
            }
        }
        tracing::warn!("the lock screen did not close in time");
    }
}
