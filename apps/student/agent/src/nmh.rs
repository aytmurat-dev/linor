//! Browser extension: rules, decisions and the log of pages (5.2). Works on any stream.

use crate::activity::within;
use crate::app::{lock, App};
use crate::dns::handler::is_local;
use crate::events::Event;
use linor_core::consts::{
    APP_TITLE_MAX, EXTENSION_NAME, EXT_ID_CHROME, EXT_ID_DEV, EXT_ID_EDGE, NMH_HOST, PAGE_LOG_MAX,
    PAGE_LOG_MS, PAGE_PATH_MAX,
};
use linor_core::policy::base::GuardMode;
use linor_core::policy::{Action, Decision};
use linor_core::proto::{AccessRequest, NmhMsg};
use linor_net::frame::{read_json, write_json, FrameError};
use serde_json::json;
use std::collections::HashMap;
use std::hash::Hash;
use std::path::Path;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, Notify};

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

    fn page_opened(&self, seen: &mut Seen<(i64, String, String)>, page: (i64, &str, &str, &str)) {
        let (tab_id, host, path, title) = page;
        let logs = self.log_settings();
        let path = cut(path.split(['?', '#']).next().unwrap_or(""), PAGE_PATH_MAX);
        let key = (tab_id, host.to_owned(), path.clone());
        if !logs.sites || !seen.due(key, self.clock.now_ms()) {
            return;
        }
        let title = if logs.titles {
            cut(title, APP_TITLE_MAX)
        } else {
            String::new()
        };
        let detail = json!({"path": path, "title": title});
        self.db.log_event("page", Some(host), Some(&detail));
    }

    fn access_requested(&self, host: String) {
        if !lock(&self.access).due(host.clone(), self.clock.now_ms()) {
            return;
        }
        tracing::info!(host, "access_request");
        self.send_event(Event::Access(AccessRequest { host }));
    }
}

/// The browser counts as connected while this lives.
struct Known<'a>(&'a App, String);

impl<'a> Known<'a> {
    fn new(app: &'a App, name: String) -> Self {
        lock(&app.browsers).push(name.clone());
        Self(app, name)
    }
}

impl Drop for Known<'_> {
    fn drop(&mut self) {
        let mut all = lock(&self.0.browsers);
        if let Some(i) = all.iter().position(|name| *name == self.1) {
            all.swap_remove(i);
        }
    }
}

/// Serves one browser until its pipe closes.
pub async fn serve_browser(app: &App, pipe: impl AsyncRead + AsyncWrite) -> Result<(), FrameError> {
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let (answers, mut waiting) = mpsc::channel(QUEUE);
    let hello = Notify::new();
    let mut pages = Seen::new(PAGE_LOG_MS, PAGE_LOG_MAX);
    let read = async {
        let mut _known = None;
        loop {
            match read_json(&mut reader).await? {
                NmhMsg::Hello { browser, ext_ver } => {
                    let (browser, ext_ver) = (cut(&browser, 16), cut(&ext_ver, 16));
                    tracing::info!("nmh hello browser={browser} ext_ver={ext_ver}");
                    // First the old one goes: a second `hello` must not count twice.
                    drop(_known.take());
                    _known = Some(Known::new(app, browser));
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
                NmhMsg::Page {
                    host,
                    path,
                    title,
                    tab_id,
                    ..
                } => {
                    if let Some(host) = clean_host(&host) {
                        app.page_opened(&mut pages, (tab_id, &host, &path, &title));
                    }
                }
                NmhMsg::RequestAccess { host } => {
                    if let Some(host) = clean_host(&host) {
                        app.access_requested(host);
                    }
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
