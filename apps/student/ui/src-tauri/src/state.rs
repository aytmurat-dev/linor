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
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tokio::sync::{mpsc::UnboundedSender, oneshot};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub seq: u32,
    pub text: String,
    pub duration_s: u32,
    /// The message is about a file in this folder.
    pub folder: Option<PathBuf>,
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
    message: Option<Message>,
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
            message: None,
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

    pub fn set_message(&mut self, text: String, duration_s: u32) {
        self.set_file_message(text, duration_s, None);
    }

    pub fn set_file_message(&mut self, text: String, duration_s: u32, folder: Option<&Path>) {
        self.seq = self.seq.wrapping_add(1);
        self.message = Some(Message {
            seq: self.seq,
            text,
            duration_s,
            folder: folder.map(Path::to_owned),
        });
    }

    pub fn message_folder(&self) -> Option<PathBuf> {
        self.message.as_ref()?.folder.clone()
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
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn info(&self) -> UiInfo {
        let inner = self.lock();
        UiInfo {
            version: env!("CARGO_PKG_VERSION"),
            config: inner.config.clone(),
            message: inner.message.clone(),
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
        assert_eq!(inner.message.as_ref().unwrap().text, "B");
        let b = inner.seq;
        assert!(inner.finish_message(b));
        // The number never repeats, so a late second request for B cannot close C.
        inner.set_message("C".into(), 0);
        assert!(!inner.finish_message(b));
        assert!(inner.has_message());
    }
}
