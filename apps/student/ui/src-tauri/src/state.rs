//! What the agent told the UI.

use crate::audio::Audio;
use crate::demo::Demo;
use crate::installs::{Install, Upload};
use crate::login::Asked;
use linor_core::consts::DEFAULT_LANG;
use linor_core::proto::{
    AgentState, DemoMode, PollStartArgs, StudentState, TrayState, UiConfig, UiMsg,
};
use linor_core::time::now_ms;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc::UnboundedSender, oneshot};
use uuid::Uuid;

const MAX_NOTICES: usize = 20;
/// The end of a question comes a little before or after its time.
const NEAR_END_MS: i64 = 2_000;

/// The words of the teacher.
#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub seq: u32,
    text: String,
    duration_s: u32,
    teacher: String,
}

/// Everything else that the student has to know: text `notice.<code>` of the page.
#[derive(Debug, Clone, Serialize)]
pub struct Notice {
    pub seq: u32,
    pub code: String,
    params: BTreeMap<String, String>,
    duration_s: u32,
    /// The end of the countdown.
    ends_ms: Option<i64>,
    /// The notice is about files in this folder.
    folder: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PollState {
    Open,
    Sent,
    Over,
    /// The agent is gone; it asks again when it is back.
    Lost,
}

/// The question on the screen.
#[derive(Debug, Clone, Serialize)]
pub struct Poll {
    pub poll_id: Uuid,
    question: String,
    options: Vec<String>,
    ends_ms: i64,
    pub state: PollState,
    /// What the student has chosen.
    pub answer: Option<u32>,
}

impl From<PollStartArgs> for Poll {
    fn from(args: PollStartArgs) -> Self {
        Self {
            poll_id: args.poll_id,
            question: args.question,
            options: args.options,
            ends_ms: now_ms() + i64::from(args.duration_s) * 1000,
            state: PollState::Open,
            answer: None,
        }
    }
}

/// A click on the icon while the menu is open takes the keyboard from the menu, which hides it
/// before the click arrives.
const SAME_CLICK: Duration = Duration::from_millis(300);

/// The menu of the tray icon.
#[derive(Debug, Default)]
pub struct Menu {
    /// The student wants to see it; the page says when it is ready.
    pub open: bool,
    hidden_at: Option<Instant>,
    /// The button that is down now has hidden the menu.
    closing: bool,
}

impl Menu {
    pub fn hide(&mut self) {
        if std::mem::take(&mut self.open) {
            self.hidden_at = Some(Instant::now());
        }
    }

    /// The mouse button goes down on the icon.
    pub fn press(&mut self) {
        let hidden = self.hidden_at.take();
        self.closing = hidden.is_some_and(|at| at.elapsed() < SAME_CLICK);
    }

    /// The button comes up; returns true when the menu has to appear.
    pub fn click(&mut self) -> bool {
        self.open = !std::mem::take(&mut self.closing) && !self.open;
        self.open
    }
}

pub struct Inner {
    pub config: Option<UiConfig>,
    pub tray: TrayState,
    /// Whose lesson it is; empty without one.
    pub teacher: String,
    pub demo: Option<Demo>,
    pub audio: Option<Audio>,
    pub asked: Option<Asked>,
    pub student: Option<StudentState>,
    pub poll: Option<Poll>,
    /// A program that the student wants to install (12.2).
    pub install: Option<Install>,
    /// Waits for the first `file.next`.
    pub upload: Option<Upload>,
    /// Name of the installer that goes to the agent now.
    pub sending: Option<String>,
    /// The student calls the teacher.
    pub hand: bool,
    pub menu: Menu,
    /// The connection to the agent.
    pub agent: Option<UnboundedSender<UiMsg>>,
    /// Requests without an answer.
    waiting: HashMap<Uuid, oneshot::Sender<Result<(), String>>>,
    pub message: Option<Message>,
    /// The first one is on the screen; the others wait.
    notices: VecDeque<Notice>,
    /// Number of the newest message or notice.
    seq: u32,
}

pub struct UiState(Mutex<Inner>);

impl Default for UiState {
    fn default() -> Self {
        Self(Mutex::new(Inner {
            config: None,
            tray: TrayState::Normal,
            teacher: String::new(),
            demo: None,
            audio: None,
            asked: None,
            student: None,
            poll: None,
            install: None,
            upload: None,
            sending: None,
            hand: false,
            menu: Menu::default(),
            agent: None,
            waiting: HashMap::new(),
            message: None,
            notices: VecDeque::new(),
            seq: 0,
        }))
    }
}

/// Everything the pages show.
#[derive(Debug, Serialize)]
pub struct UiInfo {
    version: &'static str,
    config: Option<UiConfig>,
    tray: TrayState,
    teacher: String,
    /// Name of the present student, who may leave.
    student: Option<String>,
    hand: bool,
    message: Option<Message>,
    notice: Option<Notice>,
    asked: Option<Asked>,
    poll: Option<Poll>,
    install: Option<Install>,
    sending: Option<String>,
    demo: Option<DemoMode>,
    /// The teacher speaks.
    voice: bool,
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
        if let Some(poll) = &mut self.poll {
            if poll.state == PollState::Open {
                poll.state = PollState::Lost;
            }
        }
        self.hand = false;
        // The agent tells again what it still knows.
        self.install.take_if(|i| !i.is_over());
        self.upload = None;
        self.waiting.clear();
    }

    pub fn demo_mode(&self) -> Option<DemoMode> {
        self.demo.as_ref().map(Demo::mode)
    }

    fn next_seq(&mut self) -> u32 {
        self.seq = self.seq.wrapping_add(1);
        self.seq
    }

    /// A message of the teacher replaces the one before it.
    pub fn set_message(&mut self, text: String, duration_s: u32) {
        self.message = Some(Message {
            seq: self.next_seq(),
            text,
            duration_s,
            teacher: self.teacher.clone(),
        });
    }

    /// Returns false when this message is not on the screen any more.
    pub fn finish_message(&mut self, seq: u32) -> bool {
        self.message.take_if(|m| m.seq == seq).is_some()
    }

    /// A countdown (`seconds` in `params`) cannot wait; what was there comes back.
    pub fn add_notice(&mut self, code: &str, params: BTreeMap<String, String>, duration_s: u32) {
        let seconds: Option<u32> = params.get("seconds").and_then(|s| s.parse().ok());
        let notice = Notice {
            seq: self.next_seq(),
            code: code.to_owned(),
            params,
            duration_s: seconds.unwrap_or(duration_s),
            ends_ms: seconds.map(|s| now_ms() + i64::from(s) * 1000),
            folder: None,
        };
        if seconds.is_some() {
            self.notices.push_front(notice);
            self.notices.truncate(MAX_NOTICES);
        } else if self.notices.len() < MAX_NOTICES {
            self.notices.push_back(notice);
        }
    }

    /// Files that come one after another to the same folder are one notice.
    pub fn file_received(&mut self, name: &str, folder: &Path, duration_s: u32) {
        let seq = self.next_seq();
        let same = |n: &&mut Notice| n.folder.as_deref() == Some(folder);
        if let Some(notice) = self.notices.iter_mut().find(same) {
            let count = notice.params.get("count").and_then(|c| c.parse().ok());
            let count = count.unwrap_or(1_u32) + 1;
            notice.params.insert("count".into(), count.to_string());
            // Its time begins again.
            notice.seq = seq;
        } else if self.notices.len() < MAX_NOTICES {
            let last = folder.file_name().unwrap_or_default().to_string_lossy();
            let params = [("name", name), ("folder", &last), ("count", "1")];
            self.notices.push_back(Notice {
                seq,
                code: "file_received".into(),
                params: params.map(|(k, v)| (k.into(), v.into())).into(),
                duration_s,
                ends_ms: None,
                folder: Some(folder.to_owned()),
            });
        }
    }

    /// It is not true any more.
    pub fn forget_notice(&mut self, code: &str) {
        self.notices.retain(|n| n.code != code);
    }

    pub fn notice_folder(&self) -> Option<PathBuf> {
        self.notices.front()?.folder.clone()
    }

    pub fn has_notice(&self) -> bool {
        !self.notices.is_empty()
    }

    /// Returns false when this notice is not on the screen any more.
    pub fn finish_notice(&mut self, seq: u32) -> bool {
        self.notices.pop_front_if(|n| n.seq == seq).is_some()
    }

    /// The agent ends a question. An answer that was sent stays for its few seconds.
    pub fn stop_poll(&mut self, poll_id: Uuid) {
        let over = |p: &Poll| p.ends_ms - now_ms() <= NEAR_END_MS;
        match &mut self.poll {
            Some(p) if p.poll_id != poll_id || p.state == PollState::Sent => {}
            Some(p) if over(p) => p.state = PollState::Over,
            // The teacher has ended it, or the lesson.
            _ => self.poll = None,
        }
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
            tray: inner.tray,
            teacher: inner.teacher.clone(),
            student: inner.student.as_ref().map(|s| s.name.clone()),
            hand: inner.hand,
            message: inner.message.clone(),
            notice: inner.notices.front().cloned(),
            asked: inner.asked.clone(),
            poll: inner.poll.clone(),
            install: inner.install.clone(),
            sending: inner.sending.clone(),
            demo: inner.demo_mode(),
            voice: inner.audio.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(inner: &Inner) -> Vec<&str> {
        inner.notices.iter().map(|n| n.code.as_str()).collect()
    }

    #[test]
    fn a_stale_close_keeps_the_newer_message() {
        let state = UiState::default();
        let mut inner = state.lock();
        inner.set_message("A".into(), 5);
        let a = inner.seq;
        inner.set_message("B".into(), 0);
        assert!(!inner.finish_message(a));
        let b = inner.seq;
        assert!(inner.finish_message(b));
        // The number never repeats, so a late second request for B cannot close C.
        inner.set_message("C".into(), 0);
        assert!(!inner.finish_message(b));
        assert!(inner.message.is_some());
    }

    #[test]
    fn a_countdown_is_first_and_files_of_one_folder_are_one_notice() {
        let state = UiState::default();
        let mut inner = state.lock();
        inner.add_notice("hand_up", BTreeMap::new(), 8);
        inner.file_received("a.txt", Path::new("Dars"), 8);
        let first = inner.seq;
        inner.file_received("b.txt", Path::new("Dars"), 8);
        inner.file_received("c.txt", Path::new("Uy"), 8);
        let params = [("seconds".to_owned(), "60".to_owned())].into();
        inner.add_notice("power_restart", params, 30);
        let list = ["power_restart", "hand_up", "file_received", "file_received"];
        assert_eq!(codes(&inner), list);
        assert_eq!(inner.notices[0].duration_s, 60);
        assert!(inner.notices[0].ends_ms.is_some());
        assert_eq!(inner.notices[2].params["count"], "2");
        assert_eq!(inner.notices[3].params["name"], "c.txt");
        // The hand is down again.
        inner.forget_notice("hand_up");
        let restart = inner.notices[0].seq;
        assert!(inner.finish_notice(restart));
        assert_eq!(inner.notice_folder(), Some("Dars".into()));
        assert!(!inner.finish_notice(first));
        assert!(inner.has_notice());
    }

    #[test]
    fn a_click_on_the_icon_opens_and_closes_the_menu() {
        let mut menu = Menu::default();
        let mut click = |blur: bool| {
            if blur {
                menu.hide();
            }
            menu.press();
            menu.click()
        };
        assert!(click(false));
        // With the keyboard, and when the icon has not taken it.
        assert!(!click(true));
        assert!(click(false));
        assert!(!click(false));
        assert!(click(false));
    }

    #[test]
    fn a_question_ends_as_its_state_wants() {
        let state = UiState::default();
        let mut inner = state.lock();
        let ask = |duration_s| {
            Some(Poll::from(PollStartArgs {
                poll_id: Uuid::nil(),
                question: "?".into(),
                options: vec!["a".into(), "b".into()],
                duration_s,
            }))
        };
        let state = |inner: &Inner| inner.poll.as_ref().map(|p| p.state);
        inner.poll = ask(1);
        inner.stop_poll(Uuid::new_v4());
        assert_eq!(state(&inner), Some(PollState::Open));
        inner.stop_poll(Uuid::nil());
        assert_eq!(state(&inner), Some(PollState::Over));
        inner.poll = ask(60);
        inner.stop_poll(Uuid::nil());
        assert_eq!(state(&inner), None);
        inner.poll = ask(60);
        inner.disconnected();
        assert_eq!(state(&inner), Some(PollState::Lost));
        inner.poll = ask(60);
        inner.poll.as_mut().unwrap().state = PollState::Sent;
        inner.stop_poll(Uuid::nil());
        inner.disconnected();
        assert_eq!(state(&inner), Some(PollState::Sent));
    }
}
