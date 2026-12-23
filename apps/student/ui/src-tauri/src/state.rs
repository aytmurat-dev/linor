//! What the agent told the UI.

use crate::demo::Demo;
use crate::files::Files;
use crate::login::LoginList;
use crate::poll::ShownPoll;
use linor_core::consts::{DEFAULT_LANG, LINOR_DATA_DIR};
use linor_core::proto::{AgentState, DemoMode, TrayState, UiConfig, UiMsg};
use linor_core::tools::{Poll, StudentInfo};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub seq: u32,
    pub text: String,
    pub duration_s: u32,
    /// A folder that the message can open.
    #[serde(serialize_with = "is_some", rename = "open")]
    pub folder: Option<PathBuf>,
}

fn is_some<T, S: serde::Serializer>(value: &Option<T>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_bool(value.is_some())
}

pub struct Inner {
    pub config: Option<UiConfig>,
    pub tray: TrayState,
    pub demo: Option<Demo>,
    pub student: Option<StudentInfo>,
    /// The hand is raised.
    pub hand: bool,
    /// The login window is shown.
    pub login: Option<LoginList>,
    /// The name in the question of the teacher.
    pub assign: Option<String>,
    pub poll: Option<ShownPoll>,
    message: Option<Message>,
    /// Number of the newest message.
    seq: u32,
}

type Answer = Result<(), String>;

pub struct UiState {
    inner: Mutex<Inner>,
    pub files: Arc<Mutex<Files>>,
    /// Messages for the agent, while there is one.
    out: Mutex<Option<mpsc::UnboundedSender<UiMsg>>>,
    waiting: Mutex<HashMap<Uuid, oneshot::Sender<Answer>>>,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                config: None,
                tray: TrayState::Normal,
                demo: None,
                student: None,
                hand: false,
                login: None,
                assign: None,
                poll: None,
                message: None,
                seq: 0,
            }),
            files: Arc::new(Mutex::new(Files::new(LINOR_DATA_DIR))),
            out: Mutex::default(),
            waiting: Mutex::default(),
        }
    }
}

/// Everything the pages show.
#[derive(Debug, Serialize)]
pub struct UiInfo {
    version: &'static str,
    config: Option<UiConfig>,
    message: Option<Message>,
    login: Option<LoginList>,
    assign: Option<String>,
    poll: Option<PollInfo>,
}

#[derive(Debug, Serialize)]
struct PollInfo {
    #[serde(flatten)]
    poll: Poll,
    left_ms: u64,
}

impl Inner {
    pub fn lang(&self) -> &str {
        self.config.as_ref().map_or(DEFAULT_LANG, |c| &c.lang)
    }

    pub fn is_pending(&self) -> bool {
        self.config
            .as_ref()
            .is_some_and(|c| c.state == AgentState::Pending)
    }

    pub fn demo_mode(&self) -> Option<DemoMode> {
        self.demo.as_ref().map(Demo::mode)
    }

    pub fn set_message(&mut self, text: String, duration_s: u32) {
        self.seq = self.seq.wrapping_add(1);
        self.message = Some(Message {
            seq: self.seq,
            text,
            duration_s,
            folder: None,
        });
    }

    /// Adds a button that opens a folder to the newest message.
    pub fn set_folder(&mut self, folder: PathBuf) {
        if let Some(message) = &mut self.message {
            message.folder = Some(folder);
        }
    }

    pub fn folder(&self) -> Option<PathBuf> {
        self.message.as_ref()?.folder.clone()
    }

    /// What only the agent knows ends with it; without it nobody could leave the login window.
    pub fn agent_lost(&mut self) {
        self.tray = TrayState::Normal;
        self.hand = false;
        self.login = None;
        self.assign = None;
        self.poll = None;
    }

    pub fn has_message(&self) -> bool {
        self.message.is_some()
    }

    /// The person closed the window, whatever it showed.
    pub fn drop_message(&mut self) {
        self.message = None;
    }

    /// Returns false when a newer message has replaced this one: the window must stay.
    pub fn finish_message(&mut self, seq: u32) -> bool {
        let current = self.message.as_ref().is_some_and(|m| m.seq == seq);
        if current {
            self.message = None;
        }
        current
    }
}

impl UiState {
    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        lock(&self.inner)
    }

    /// A new connection to the agent.
    pub fn connect(&self) -> mpsc::UnboundedReceiver<UiMsg> {
        let (out, queue) = mpsc::unbounded_channel();
        *lock(&self.out) = Some(out);
        queue
    }

    pub fn disconnect(&self) {
        *lock(&self.out) = None;
        // Those who wait for an answer get an error now.
        lock(&self.waiting).clear();
        lock(&self.files).cancel();
        self.lock().agent_lost();
    }

    /// Returns false without an agent.
    pub fn send(&self, msg: UiMsg) -> bool {
        lock(&self.out)
            .as_ref()
            .is_some_and(|o| o.send(msg).is_ok())
    }

    /// Sends a message that gets a `re`.
    pub fn ask(&self, rid: Uuid, msg: UiMsg) -> oneshot::Receiver<Answer> {
        let (tx, rx) = oneshot::channel();
        lock(&self.waiting).insert(rid, tx);
        if !self.send(msg) {
            lock(&self.waiting).remove(&rid);
        }
        rx
    }

    pub fn answered(&self, rid: Uuid, answer: Answer) {
        if let Some(waiting) = lock(&self.waiting).remove(&rid) {
            let _ = waiting.send(answer);
        }
    }

    /// `window`: the lists are long and only for their own windows.
    pub fn info(&self, window: &str) -> UiInfo {
        let inner = self.lock();
        UiInfo {
            version: env!("CARGO_PKG_VERSION"),
            config: inner.config.clone(),
            message: inner.message.clone(),
            login: inner.login.clone().filter(|_| window == "login"),
            assign: inner.assign.clone(),
            poll: inner.poll.as_ref().map(|p| PollInfo {
                poll: p.poll.clone(),
                left_ms: p.left_ms(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stale_close_keeps_the_newer_message() {
        let state = UiState::default();
        let mut inner = state.lock();
        inner.set_message("A".into(), 5);
        let a = inner.seq;
        inner.set_message("B".into(), 0);
        assert!(!inner.finish_message(a));
        assert_eq!(inner.message.as_ref().unwrap().text, "B");
        let b = inner.seq;
        assert!(inner.finish_message(b));
        // The number never repeats, so a late second request for B cannot close C.
        inner.set_message("C".into(), 0);
        assert!(!inner.finish_message(b));
        assert!(inner.has_message());
    }
}
