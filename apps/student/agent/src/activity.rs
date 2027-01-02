//! What the student does now, and which of it goes to the log (2.6, F.5).

use crate::app::{lock, App};
use crate::events::Event;
use linor_core::consts::{
    APP_LOG_MS, APP_REPEAT_MS, APP_TITLE_MAX, DNS_BLOCK_LOG_MS, DNS_LOG_HOSTS, DNS_LOG_MAX,
    DNS_OK_LOG_MS, IDLE_AFTER_MS, OPEN_MAX, PAGE_LOG_MS, RECENT_HOSTS,
};
use linor_core::policy::base::LogsPolicy;
use linor_core::policy::{is_protected, Action, Decision};
use linor_core::proto::{ActiveApp, ActiveNow, BlockedEvent, GuardNowData, RecentHost};
use serde::Serialize;
use serde_json::json;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::Mutex;

/// `now` is still inside the window that began at `last`. A clock set back ends the window.
pub(crate) fn within(last: i64, now: i64, window: i64) -> bool {
    (0..window).contains(&now.saturating_sub(last))
}

/// Times of the last rows of one host.
#[derive(Default)]
struct Logged {
    ok: Option<i64>,
    block: Option<i64>,
}

/// Leaves out repeated DNS rows, and most of a flood: a student can ask for new names as fast
/// as the computer allows, to push the other rows out (V01S-04).
#[derive(Default)]
struct DnsLog {
    hosts: HashMap<String, Logged>,
    /// Beginning of the window, and the rows in it.
    since: i64,
    rows: usize,
    dropped: usize,
}

impl DnsLog {
    /// The row has to be written now.
    fn due(&mut self, host: &str, action: Action, now: i64) -> bool {
        if !self.hosts.contains_key(host) && self.hosts.len() >= DNS_LOG_HOSTS {
            let newest = |l: &Logged| l.ok.max(l.block);
            let oldest = self.hosts.iter().min_by_key(|(_, l)| newest(l));
            if let Some(oldest) = oldest.map(|(host, _)| host.clone()) {
                self.hosts.remove(&oldest);
            }
        }
        let logged = self.hosts.entry(host.to_owned()).or_default();
        let (last, window) = match action {
            Action::Allow => (&mut logged.ok, DNS_OK_LOG_MS),
            Action::Block => (&mut logged.block, DNS_BLOCK_LOG_MS),
        };
        if last.is_some_and(|last| within(last, now, window)) {
            return false;
        }
        *last = Some(now);
        self.rows += 1;
        if self.rows > DNS_LOG_MAX {
            self.dropped += 1;
            return false;
        }
        true
    }

    /// Begins a new window. Returns how many rows the old one has left out.
    fn turn(&mut self, now: i64) -> usize {
        if within(self.since, now, PAGE_LOG_MS) {
            return 0;
        }
        self.since = now;
        self.rows = 0;
        std::mem::take(&mut self.dropped)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Window {
    exe: String,
    title: String,
}

/// Everything that is open at one time, also behind the window in front.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
struct Open {
    apps: BTreeSet<String>,
    sites: BTreeSet<String>,
}

/// Writes a changed window, or a changed list of them, at most once in five seconds; of several
/// changes the last one. The same one comes again from time to time.
struct ChangeLog<T> {
    last: Option<(i64, T)>,
    pending: Option<T>,
}

impl<T> Default for ChangeLog<T> {
    fn default() -> Self {
        Self {
            last: None,
            pending: None,
        }
    }
}

impl<T: Clone + PartialEq> ChangeLog<T> {
    fn due(&mut self, now: i64) -> Option<T> {
        let old = |window: i64| {
            let last = self.last.as_ref();
            last.is_none_or(|(at, _)| !within(*at, now, window))
        };
        if !old(APP_LOG_MS) {
            return None;
        }
        let repeat = old(APP_REPEAT_MS);
        let last = self.last.as_ref().map(|(_, window)| window);
        let new = self.pending.take().filter(|w| Some(w) != last);
        let window = new.or_else(|| last.filter(|_| repeat).cloned())?;
        self.last = Some((now, window.clone()));
        Some(window)
    }

    /// Nobody works with the window any more. Returns true when it was written.
    fn end(&mut self) -> bool {
        self.pending = None;
        self.last.take().is_some()
    }
}

/// The last hosts, newest at the end. The same host in a row stays one entry.
fn remember(recent: &mut VecDeque<RecentHost>, entry: RecentHost) {
    if recent.back().is_some_and(|last| last.host == entry.host) {
        recent.pop_back();
    }
    recent.push_back(entry);
    if recent.len() > RECENT_HOSTS {
        recent.pop_front();
    }
}

#[derive(Default)]
struct State {
    active: Option<(i64, Window)>,
    /// Programs with a window.
    open: Vec<String>,
    /// Nobody has touched the computer since then.
    idle_since: Option<i64>,
    recent: VecDeque<RecentHost>,
    dns: DnsLog,
    apps: ChangeLog<Window>,
    opens: ChangeLog<Open>,
}

#[derive(Default)]
pub struct Activity(Mutex<State>);

impl App {
    pub(crate) fn log_settings(&self) -> LogsPolicy {
        let policy = self.guard.policy();
        policy
            .map(|p| p.base.settings.logs.clone())
            .unwrap_or_default()
    }

    /// A host was decided by the policy.
    pub(crate) fn host_seen(&self, host: &str, decision: &Decision) {
        let now = self.clock.now_ms();
        let action = decision.action;
        let logged = action == Action::Block || self.log_settings().sites;
        let (due, dropped) = {
            let mut state = lock(&self.activity.0);
            let entry = RecentHost {
                ts_ms: now,
                host: host.to_owned(),
                action,
            };
            remember(&mut state.recent, entry);
            let dropped = state.dns.turn(now);
            (logged && state.dns.due(host, action, now), dropped)
        };
        if dropped > 0 {
            let detail = json!({"count": dropped});
            self.db.log_event("dns_flood", None, Some(&detail));
        }
        if !due {
            return;
        }
        if action == Action::Allow {
            return self.db.log_event("dns_ok", Some(host), None);
        }
        let rule = decision.reason.as_deref().unwrap_or_default().to_owned();
        self.db
            .log_event("dns_block", Some(host), Some(&json!({"rule": rule})));
        self.send_event(Event::Blocked(BlockedEvent {
            ts_ms: now,
            host: host.to_owned(),
            rule,
        }));
    }

    pub fn window_changed(&self, exe: String, title: String) {
        let window = Window { exe, title };
        {
            let mut state = lock(&self.activity.0);
            if state.active.as_ref().is_some_and(|(_, w)| *w == window) {
                return;
            }
            state.active = Some((self.clock.now_ms(), window.clone()));
            state.apps.pending = Some(window);
        }
        self.log_window();
        self.changed();
    }

    pub fn programs_changed(&self, exes: Vec<String>) {
        lock(&self.activity.0).open = exes;
        self.log_open();
        self.changed();
    }

    /// Open programs that are not in front; the ones of Windows do not count.
    pub fn behind(&self) -> Vec<String> {
        let state = lock(&self.activity.0);
        let front = state.active.as_ref().map(|(_, w)| w.exe.as_str());
        let open = state.open.iter();
        open.filter(|exe| Some(exe.as_str()) != front && !is_protected(exe))
            .cloned()
            .collect()
    }

    /// Writes a waiting window change when its time has come.
    pub(crate) fn log_window(&self) {
        let logs = self.log_settings();
        let due = {
            let mut state = lock(&self.activity.0);
            if !logs.apps || state.idle_since.is_some() {
                state.apps.end();
            }
            state.apps.due(self.clock.now_ms())
        };
        if let Some(window) = due {
            let title = if logs.titles { &window.title } else { "" };
            let title: String = title.chars().take(APP_TITLE_MAX).collect();
            let detail = json!({"exe": window.exe, "title": title});
            self.db.log_event("app", None, Some(&detail));
        }
    }

    /// Writes the list of everything that is open when it has changed: the history shows what was
    /// open at the same time.
    pub(crate) fn log_open(&self) {
        let logs = self.log_settings();
        let sites = if logs.sites {
            self.all_sites()
        } else {
            BTreeSet::new()
        };
        let due = {
            let mut state = lock(&self.activity.0);
            if state.idle_since.is_some() {
                state.opens.end();
                return;
            }
            let apps = state
                .open
                .iter()
                .filter(|exe| logs.apps && !is_protected(exe));
            let open = Open {
                apps: apps.take(OPEN_MAX).cloned().collect(),
                sites,
            };
            let nothing = Open::default();
            let last = state.opens.last.as_ref().map(|(_, open)| open);
            if open == nothing && last.is_none_or(|last| *last == nothing) {
                return;
            }
            state.opens.pending = Some(open);
            state.opens.due(self.clock.now_ms())
        };
        if let Some(open) = due {
            self.db.log_event("open", None, Some(&json!(open)));
        }
    }

    /// Another student sits here now: the next rows tell what was open when they came.
    pub(crate) fn tell_open_again(&self) {
        let mut state = lock(&self.activity.0);
        state.apps.end();
        state.opens.end();
        state.apps.pending = state.active.as_ref().map(|(_, w)| w.clone());
    }

    pub fn idle_changed(&self, idle: bool) {
        // The helper reports a pause when it has lasted this long.
        let since = self.clock.now_ms() - i64::from(IDLE_AFTER_MS);
        let ended = {
            let mut state = lock(&self.activity.0);
            state.idle_since = idle.then_some(since);
            let ended = idle && state.apps.end();
            if !idle {
                state.apps.pending = state.active.as_ref().map(|(_, w)| w.clone());
            }
            ended
        };
        self.log_app_end(ended);
    }

    fn log_app_end(&self, ended: bool) {
        if ended {
            self.db.log_event("app_end", None, None);
        }
    }

    /// Nobody uses the computer for two minutes.
    pub fn idle(&self) -> bool {
        lock(&self.activity.0).idle_since.is_some()
    }

    /// Length of the pause, when it is longer than two minutes.
    pub(crate) fn idle_ms(&self) -> Option<i64> {
        let since = lock(&self.activity.0).idle_since?;
        Some(self.clock.now_ms().saturating_sub(since))
    }

    /// The helper ended, for example because the user logged off.
    pub fn helper_gone(&self) {
        self.screen_lost();
        let (had, ended) = {
            let mut state = lock(&self.activity.0);
            state.idle_since = None;
            state.open.clear();
            (state.active.take().is_some(), state.apps.end())
        };
        self.log_app_end(ended);
        if had {
            self.changed();
        }
    }

    pub fn active_now(&self) -> Option<ActiveNow> {
        let titles = self.log_settings().titles;
        let state = lock(&self.activity.0);
        state.active.as_ref().map(|(since_ms, w)| ActiveNow {
            exe: w.exe.clone(),
            title: if titles {
                w.title.clone()
            } else {
                String::new()
            },
            since_ms: *since_ms,
        })
    }

    pub fn active_app(&self) -> Option<ActiveApp> {
        self.active_now().map(|a| ActiveApp {
            exe: a.exe,
            title: a.title,
        })
    }

    pub fn guard_now(&self) -> GuardNowData {
        GuardNowData {
            active: self.active_now(),
            hosts: lock(&self.activity.0).recent.iter().cloned().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dns_rows_are_not_repeated() {
        let mut log = DnsLog::default();
        assert!(log.due("a.com", Action::Allow, 1_000));
        assert!(!log.due("a.com", Action::Allow, 300_999));
        assert!(log.due("a.com", Action::Allow, 301_000));
        assert!(log.due("b.com", Action::Allow, 301_000));
        // A block of the same host has its own, shorter window.
        assert!(log.due("a.com", Action::Block, 301_000));
        assert!(!log.due("a.com", Action::Block, 310_999));
        assert!(log.due("a.com", Action::Block, 311_000));
        // The clock was set back.
        assert!(log.due("a.com", Action::Allow, 5));
    }

    #[test]
    fn a_flood_of_names_is_only_counted() {
        let mut log = DnsLog::default();
        assert_eq!(log.turn(PAGE_LOG_MS), 0);
        let rows = (0..DNS_LOG_MAX + 50)
            .filter(|i| log.due(&format!("h{i}.com"), Action::Block, PAGE_LOG_MS))
            .count();
        assert_eq!(rows, DNS_LOG_MAX);
        assert_eq!(log.turn(PAGE_LOG_MS * 2 - 1), 0);
        assert_eq!(log.turn(PAGE_LOG_MS * 2), 50);
        assert!(log.due("a.com", Action::Block, PAGE_LOG_MS * 2));
    }

    #[test]
    fn the_oldest_host_leaves_a_full_list() {
        let mut log = DnsLog::default();
        for i in 0..DNS_LOG_HOSTS {
            let now = i64::try_from(i).unwrap();
            log.rows = 0;
            assert!(log.due(&format!("h{i}.com"), Action::Allow, now));
        }
        assert!(log.due("new.com", Action::Allow, 6_000));
        assert_eq!(log.hosts.len(), DNS_LOG_HOSTS);
        assert!(!log.hosts.contains_key("h0.com") && log.hosts.contains_key("h1.com"));
    }

    #[test]
    fn windows_are_written_every_five_seconds() {
        let window = |exe: &str| Window {
            exe: exe.into(),
            title: String::new(),
        };
        let mut log = ChangeLog::default();
        let push = |log: &mut ChangeLog<Window>, exe: &str, now| {
            log.pending = Some(window(exe));
            log.due(now)
        };
        assert_eq!(push(&mut log, "a", 0), Some(window("a")));
        assert_eq!(push(&mut log, "b", 1_000), None);
        assert_eq!(push(&mut log, "c", 2_000), None);
        assert_eq!(log.due(4_999), None);
        assert_eq!(log.due(5_000), Some(window("c")));
        assert_eq!(log.due(20_000), None);
        // There and back again within the window changes nothing.
        assert_eq!(push(&mut log, "d", 20_000), Some(window("d")));
        assert_eq!(push(&mut log, "e", 21_000), None);
        assert_eq!(push(&mut log, "d", 22_000), None);
        assert_eq!(log.due(25_000), None);
        // A long work in one window has a row every four minutes, until it ends.
        assert_eq!(log.due(259_999), None);
        assert_eq!(log.due(260_000), Some(window("d")));
        assert!(log.end() && !log.end());
        assert_eq!(log.due(900_000), None);
        assert_eq!(push(&mut log, "d", 900_001), Some(window("d")));
    }

    #[test]
    fn twenty_last_hosts() {
        let mut recent = VecDeque::new();
        let entry = |host: String, ts_ms| RecentHost {
            ts_ms,
            host,
            action: Action::Allow,
        };
        for i in 0..25 {
            remember(&mut recent, entry(format!("h{i}"), i));
            remember(&mut recent, entry(format!("h{i}"), i + 100));
        }
        assert_eq!(recent.len(), RECENT_HOSTS);
        assert_eq!((recent[0].host.as_str(), recent[0].ts_ms), ("h5", 105));
        assert_eq!(recent[19].host, "h24");
    }
}
