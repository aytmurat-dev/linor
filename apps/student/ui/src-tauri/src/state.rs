//! What the agent told the UI.

use crate::audio::Audio;
use crate::demo::Demo;
use crate::login::Asked;
use linor_core::consts::DEFAULT_LANG;
use linor_core::proto::{
    AgentState, DemoMode, PollStartArgs, StudentState, TrayState, UiConfig, UiMsg,
};
use linor_core::time::now_ms;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tokio::sync::{mpsc::UnboundedSender, oneshot};
use uuid::Uuid;

const MAX_MESSAGES: usize = 20;

#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub seq: u32,
    pub text: String,
    pub duration_s: u32,
    /// The message is about a file in this folder.
    pub folder: Option<PathBuf>,
    #[serde(skip)]
    teacher: bool,
}

/// The open question.
#[derive(Debug, Clone, Serialize)]
pub struct Poll {
    pub poll_id: Uuid,
    question: String,
    options: Vec<String>,
    ends_ms: i64,
}

impl From<PollStartArgs> for Poll {
    fn from(args: PollStartArgs) -> Self {
        Self {
            poll_id: args.poll_id,
            question: args.question,
            options: args.options,
            ends_ms: now_ms() + i64::from(args.duration_s) * 1000,
        }
    }
}

pub struct Inner {
    pub config: Option<UiConfig>,
    pub tray: TrayState,
    pub demo: Option<Demo>,
    pub audio: Option<Audio>,
    pub asked: Option<Asked>,
    pub student: Option<StudentState>,
    pub poll: Option<Poll>,
    /// The student calls the teacher.
    pub hand: bool,
    /// The connection to the agent.
    pub agent: Option<UnboundedSender<UiMsg>>,
    /// Requests without an answer.
    waiting: HashMap<Uuid, oneshot::Sender<Result<(), String>>>,
    /// The first one is on the screen; the others wait.
    messages: VecDeque<Message>,
    /// Number of the newest message.
    seq: u32,
}

pub struct UiState(Mutex<Inner>);

impl Default for UiState {
    fn default() -> Self {
        Self(Mutex::new(Inner {
            config: None,
            tray: TrayState::Normal,
            demo: None,
            audio: None,
            asked: None,
            student: None,
            poll: None,
            hand: false,
            agent: None,
            waiting: HashMap::new(),
            messages: VecDeque::new(),
            seq: 0,
        }))
    }
}

/// Everything the pages show.
#[derive(Debug, Serialize)]
pub struct UiInfo {
    version: &'static str,
    config: Option<UiConfig>,
    message: Option<Message>,
    asked: Option<Asked>,
    poll: Option<Poll>,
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

    pub fn send(&self, msg: UiMsg) {
        if let Some(agent) = &self.agent {
            let _ = agent.send(msg);
        }
    }

    /// The receiver fails when the agent goes away.
    pub fn request(&mut self, rid: Uuid, msg: UiMsg) -> oneshot::Receiver<Result<(), String>> {
        let (tx, rx) = oneshot::channel();
        if self.agent.is_some() {
            self.waiting.insert(rid, tx);
            self.send(msg);
        }
        rx
    }

    pub fn answered(&mut self, rid: Uuid, result: Result<(), String>) {
        if let Some(waiting) = self.waiting.remove(&rid) {
            let _ = waiting.send(result);
        }
    }

    /// The agent is gone.
    pub fn disconnected(&mut self) {
        self.agent = None;
        self.poll = None;
        self.hand = false;
        self.waiting.clear();
    }

    pub fn demo_mode(&self) -> Option<DemoMode> {
        self.demo.as_ref().map(Demo::mode)
    }

    fn message(&mut self, text: String, duration_s: u32) -> Message {
        self.seq = self.seq.wrapping_add(1);
        Message {
            seq: self.seq,
            text,
            duration_s,
            folder: None,
            teacher: false,
        }
    }

    /// A message of the teacher replaces the one before it.
    pub fn set_message(&mut self, text: String, duration_s: u32) {
        let mut message = self.message(text, duration_s);
        message.teacher = true;
        self.messages.retain(|m| !m.teacher);
        self.messages.push_front(message);
    }

    /// Cannot wait, for example the countdown of a restart. What was there comes back.
    pub fn set_notice(&mut self, text: String, duration_s: u32) {
        let message = self.message(text, duration_s);
        self.messages.push_front(message);
        self.messages.truncate(MAX_MESSAGES);
    }

    /// News about a file waits: it must not hide what the teacher wrote.
    pub fn set_file_message(&mut self, text: String, duration_s: u32, folder: Option<&Path>) {
        let mut message = self.message(text, duration_s);
        message.folder = folder.map(Path::to_owned);
        if self.messages.len() < MAX_MESSAGES {
            self.messages.push_back(message);
        }
    }

    pub fn message_folder(&self) -> Option<PathBuf> {
        self.messages.front()?.folder.clone()
    }

    pub fn has_message(&self) -> bool {
        !self.messages.is_empty()
    }

    /// The person closed the window, whatever it showed.
    pub fn drop_message(&mut self) {
        self.messages.pop_front();
    }

    /// Returns false when this message is not on the screen any more.
    pub fn finish_message(&mut self, seq: u32) -> bool {
        self.messages.pop_front_if(|m| m.seq == seq).is_some()
    }
}

impl UiState {
    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn info(&self) -> UiInfo {
        let inner = self.lock();
        UiInfo {
            version: env!("CARGO_PKG_VERSION"),
            config: inner.config.clone(),
            message: inner.messages.front().cloned(),
            asked: inner.asked.clone(),
            poll: inner.poll.clone(),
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
        assert_eq!(inner.messages[0].text, "B");
        let b = inner.seq;
        assert!(inner.finish_message(b));
        // The number never repeats, so a late second request for B cannot close C.
        inner.set_message("C".into(), 0);
        assert!(!inner.finish_message(b));
        assert!(inner.has_message());
    }

    #[test]
    fn a_file_does_not_hide_the_words_of_the_teacher() {
        let state = UiState::default();
        let mut inner = state.lock();
        inner.set_message("task".into(), 0);
        inner.set_file_message("one".into(), 8, Some(Path::new("a")));
        inner.set_file_message("two".into(), 8, None);
        inner.set_notice("restart".into(), 60);
        assert_eq!(inner.message_folder(), None);
        for text in ["restart", "task", "one", "two"] {
            assert_eq!(inner.messages[0].text, text);
            let seq = inner.messages[0].seq;
            assert!(inner.finish_message(seq));
        }
        assert!(!inner.has_message());
    }
}
