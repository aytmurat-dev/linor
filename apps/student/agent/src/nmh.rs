//! Browser extension: rules, decisions and the log of pages (5.2). Works on any stream.

use crate::activity::within;
use crate::app::{lock, App};
use crate::dns::handler::is_local;
use crate::events::Event;
use crate::problems::browser;
use linor_core::consts::{
    APP_TITLE_MAX, EXTENSION_NAME, EXT_ID_CHROME, EXT_ID_DEV, EXT_ID_EDGE, NMH_HOST, OPEN_MAX,
    PAGE_PATH_MAX,
};
use linor_core::policy::base::GuardMode;
use linor_core::policy::{Action, Decision, Rule};
use linor_core::proto::{AccessRequest, NmhMsg};
use linor_net::frame::{read_json, write_json, FrameError};
use serde_json::json;
use std::collections::{BTreeSet, HashMap};
use std::hash::Hash;
use std::path::Path;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, Notify};
use uuid::Uuid;

/// Answers that may wait for a browser that does not read.
const QUEUE: usize = 64;
const MAX_HOST: usize = 253;

/// Lets each key through once in a window, and only so many different keys.
pub(crate) struct Seen<K> {
    window: i64,
    max: usize,
    last: HashMap<K, i64>,
}

impl<K: Eq + Hash> Seen<K> {
    pub(crate) fn new(window: i64, max: usize) -> Self {
        Self {
            window,
            max,
            last: HashMap::new(),
        }
    }

    /// Went through in this window already.
    fn contains(&self, key: &K, now: i64) -> bool {
        self.last
            .get(key)
            .is_some_and(|last| within(*last, now, self.window))
    }

    pub(crate) fn due(&mut self, key: K, now: i64) -> bool {
        self.last.retain(|_, last| within(*last, now, self.window));
        if self.last.len() >= self.max || self.last.contains_key(&key) {
            return false;
        }
        self.last.insert(key, now);
        true
    }
}

/// Manifest of the native messaging host for the browsers.
pub fn manifest_text(exe: &Path) -> serde_json::Result<String> {
    // The key of the development build is public, so a release does not trust it.
    let dev = if cfg!(debug_assertions) {
        EXT_ID_DEV
    } else {
        ""
    };
    let origins: Vec<String> = [EXT_ID_CHROME, EXT_ID_EDGE, dev]
        .iter()
        .filter(|id| !id.is_empty())
        .map(|id| format!("chrome-extension://{id}/"))
        .collect();
    serde_json::to_string_pretty(&json!({
        "name": NMH_HOST,
        "description": EXTENSION_NAME,
        "path": exe.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": origins,
    }))
}

/// The host of a page in the form that the rules use.
fn clean_host(host: &str) -> Option<String> {
    let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    let ok = (1..=MAX_HOST).contains(&host.len())
        && host.bytes().all(|b| b.is_ascii_graphic() && b != b'/');
    ok.then_some(host)
}

/// Some addresses are a key themselves, for example the link to a document or to a new password.
/// The log shows such a part as `…` (V03S-08).
fn without_secrets(path: &str) -> String {
    let secret = |part: &&str| {
        let any = |test: fn(&char) -> bool| part.chars().any(|c| test(&c));
        let long = |n| part.split(['-', '_', '.', '~']).any(|run| run.len() > n);
        part.len() > 16
            && part.is_ascii()
            && any(char::is_ascii_digit)
            && any(char::is_ascii_alphabetic)
            && (any(char::is_ascii_uppercase)
                || long(16)
                || part.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
    };
    let parts = path.split('/');
    let shown = parts.map(|part| if secret(&part) { "…" } else { part });
    shown.collect::<Vec<_>>().join("/")
}

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

impl App {
    fn browser_rules(&self, version: u32) -> NmhMsg {
        let engine = self.guard.engine();
        NmhMsg::Rules {
            version,
            mode: engine.as_ref().map_or(GuardMode::Blocklist, |e| e.mode()),
            block: engine.map_or_else(Vec::new, |e| e.path_rules().to_vec()),
            allow: Vec::new(),
            lang: self.lang().into(),
            tabs: true,
        }
    }

    fn page_decision(&self, host: &str, path: &str) -> Decision {
        const ALLOW: Decision = Decision {
            action: Action::Allow,
            reason: None,
        };
        // The same names that the DNS proxy leaves alone, and this computer.
        if is_local(host) || host.starts_with("127.") || host == "[::1]" {
            return ALLOW;
        }
        let engine = self.guard.engine();
        engine.map_or(ALLOW, |e| e.decide_page(host, path))
    }

    /// `active`: the tab is in front of the others.
    fn page_opened(&self, tab_id: i64, host: &str, path: &str, title: &str, active: bool) {
        let logs = self.log_settings();
        let path = without_secrets(path.split(['?', '#']).next().unwrap_or(""));
        let path = cut(&path, PAGE_PATH_MAX);
        // A page that loaded behind is written again when the student goes to it.
        let key = (tab_id, host.to_owned(), path.clone(), active);
        if !logs.sites || !lock(&self.pages).due(key, self.clock.now_ms()) {
            return;
        }
        let title = if logs.titles {
            cut(title, APP_TITLE_MAX)
        } else {
            String::new()
        };
        let mut detail = json!({"path": path, "title": title});
        if !active {
            detail["behind"] = true.into();
        }
        self.db.log_event("page", Some(host), Some(&detail));
    }

    /// The page of the extension names the host, so a site or the student may ask for anything:
    /// only what is really closed goes to the teacher (V03S-05).
    fn is_closed(&self, host: &str) -> bool {
        let blocked = |path: &str| self.page_decision(host, path).action == Action::Block;
        let section = |rule: &Rule| match rule {
            Rule::Path { path, .. } => blocked(&format!("/{path}")),
            Rule::Domain(_) => false,
        };
        let engine = self.guard.engine();
        host.contains('.')
            && (blocked("/") || engine.is_some_and(|e| e.path_rules().iter().any(section)))
    }

    /// Returns whether a teacher has got the request, now or a moment ago.
    fn access_requested(&self, host: String) -> bool {
        let now = self.clock.now_ms();
        let mut sent = lock(&self.access);
        if sent.contains(&host, now) {
            return true;
        }
        if self.inner().lesson.is_none()
            || self.events.receiver_count() == 0
            || !self.is_closed(&host)
            || !sent.due(host.clone(), now)
        {
            return false;
        }
        // The name of the site is only in the journal, where the policy decides about it (H10-06).
        tracing::info!("access_request");
        self.send_event(Event::Access(AccessRequest { host }));
        true
    }
}

/// A connected browser and the sites of its tabs.
pub(crate) struct Browser {
    id: Uuid,
    pub(crate) name: String,
    front: Option<String>,
    sites: Vec<String>,
}

impl App {
    /// The site in the browser in front, and all open ones with that one first.
    pub fn open_sites(&self) -> (Option<String>, Vec<String>) {
        let exe = self.active_app().map(|a| a.exe);
        let name = exe.and_then(|exe| browser(&exe));
        let all = lock(&self.browsers);
        let front = all.iter().filter(|b| Some(b.name.as_str()) == name);
        let site = front.filter_map(|b| b.front.clone()).next_back();
        let mut sites: Vec<String> = Vec::new();
        for host in site.iter().chain(all.iter().flat_map(|b| &b.sites)) {
            if sites.len() < OPEN_MAX && !sites.contains(host) {
                sites.push(host.clone());
            }
        }
        (site, sites)
    }

    /// The sites of all tabs, for the log.
    pub(crate) fn all_sites(&self) -> BTreeSet<String> {
        let all = lock(&self.browsers);
        let hosts = all.iter().flat_map(|b| &b.sites);
        hosts.take(OPEN_MAX).cloned().collect()
    }
}

/// The browser counts as connected while this lives.
struct Known<'a>(&'a App, Uuid);

impl<'a> Known<'a> {
    fn new(app: &'a App, name: String) -> Self {
        let id = Uuid::new_v4();
        lock(&app.browsers).push(Browser {
            id,
            name,
            front: None,
            sites: Vec::new(),
        });
        Self(app, id)
    }

    fn tabs(&self, front: &str, hosts: &[String]) {
        let Self(app, id) = self;
        if let Some(open) = lock(&app.browsers).iter_mut().find(|b| b.id == *id) {
            open.front = clean_host(front);
            let hosts = hosts.iter().take(OPEN_MAX);
            open.sites = hosts.filter_map(|h| clean_host(h)).collect();
        }
        app.log_open();
        app.changed();
    }
}

impl Drop for Known<'_> {
    fn drop(&mut self) {
        lock(&self.0.browsers).retain(|b| b.id != self.1);
        self.0.log_open();
        self.0.changed();
    }
}

/// Serves one browser until its pipe closes.
pub async fn serve_browser(app: &App, pipe: impl AsyncRead + AsyncWrite) -> Result<(), FrameError> {
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let (answers, mut waiting) = mpsc::channel(QUEUE);
    let hello = Notify::new();
    let read = async {
        let mut known = None;
        loop {
            match read_json(&mut reader).await? {
                NmhMsg::Hello { browser, ext_ver } => {
                    let (browser, ext_ver) = (cut(&browser, 16), cut(&ext_ver, 16));
                    tracing::info!("nmh hello browser={browser} ext_ver={ext_ver}");
                    // First the old one goes: a second `hello` must not count twice.
                    drop(known.take());
                    known = Some(Known::new(app, browser));
                    hello.notify_one();
                }
                NmhMsg::Check { rid, host, path } => {
                    let decision = clean_host(&host).map(|h| app.page_decision(&h, &path));
                    let ok = decision.is_some();
                    let (action, reason) =
                        decision.map_or((Action::Allow, None), |d| (d.action, d.reason));
                    let answer = NmhMsg::Re {
                        rid,
                        ok,
                        action,
                        reason: reason.unwrap_or_default().into_owned(),
                    };
                    // The other half lives as long as this one.
                    let _ = answers.send(answer).await;
                }
                NmhMsg::Tabs { front, hosts } => {
                    if let Some(known) = &known {
                        known.tabs(&front, &hosts);
                    }
                }
                NmhMsg::Page {
                    host,
                    path,
                    title,
                    tab_id,
                    active,
                    ..
                } => {
                    if let Some(host) = clean_host(&host) {
                        app.page_opened(tab_id, &host, &path, &title, active);
                    }
                }
                NmhMsg::RequestAccess { rid, host } => {
                    let ok = clean_host(&host).is_some_and(|h| app.access_requested(h));
                    let answer = NmhMsg::Re {
                        rid,
                        ok,
                        action: Action::Allow,
                        reason: String::new(),
                    };
                    let _ = answers.send(answer).await;
                }
                _ => {}
            }
        }
    };
    let write = async {
        hello.notified().await;
        let mut versions = app.guard.versions();
        versions.mark_changed();
        loop {
            tokio::select! {
                biased;
                _ = versions.changed() => {
                    let version = *versions.borrow_and_update();
                    write_json(&mut writer, &app.browser_rules(version)).await?;
                }
                Some(answer) = waiting.recv() => write_json(&mut writer, &answer).await?,
            }
        }
    };
    // Neither side is restarted after a cancellation, so half-read frames do not matter.
    tokio::select! {
        result = read => result,
        result = write => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_and_too_many_keys() {
        let mut seen = Seen::new(100, 2);
        assert!(seen.due("a", 0));
        assert!(!seen.due("a", 99));
        assert!(seen.due("b", 50));
        assert!(!seen.due("c", 60));
        assert!(seen.due("a", 100));
        assert!(seen.due("b", 200));
        // A clock set back ends the window.
        assert!(seen.due("a", 10));
    }

    #[test]
    fn hosts() {
        assert_eq!(clean_host("WWW.A.uz.").as_deref(), Some("www.a.uz"));
        for bad in ["", ".", "a b", "a/b", "ў.uz", &"a".repeat(254)] {
            assert_eq!(clean_host(bad), None, "{bad}");
        }
    }

    #[test]
    fn secrets_in_an_address() {
        for (path, shown) in [
            (
                "/document/d/1AbCdEfGhIjKlMnOpQ-rs_T/edit",
                "/document/d/…/edit",
            ),
            ("/reset/0f8fad5b-d9cb-469f-a165-70867728950e", "/reset/…"),
            ("/invite/k2j4h5g6f7d8s9a0q1w2", "/invite/…"),
            (
                "/9-sinf-matematika-darsi-2024/1",
                "/9-sinf-matematika-darsi-2024/1",
            ),
            ("/shorts/dQw4w9WgXcQ", "/shorts/dQw4w9WgXcQ"),
            ("/", "/"),
        ] {
            assert_eq!(without_secrets(path), shown);
        }
    }

    #[test]
    fn manifest() {
        let text = manifest_text(Path::new(r"C:\x\linor-nmh.exe")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["name"], "uz.linor.guard");
        assert_eq!(value["path"], r"C:\x\linor-nmh.exe");
        let origins = value["allowed_origins"].as_array().unwrap();
        assert!(origins.contains(&json!(format!("chrome-extension://{EXT_ID_DEV}/"))));
        assert!(!origins.contains(&json!("chrome-extension:///")));
    }
}
