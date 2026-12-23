//! Questions of the teacher (7.6).

use crate::state::UiState;
use crate::windows;
use linor_core::proto::UiMsg;
use linor_core::tools::{Poll, PollAnswer};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

pub struct ShownPoll {
    pub poll: Poll,
    until: Instant,
}

impl ShownPoll {
    fn new(poll: Poll) -> Self {
        let until = Instant::now() + Duration::from_secs(poll.duration_s.into());
        Self { poll, until }
    }

    pub fn left_ms(&self) -> u64 {
        let left = self.until.saturating_duration_since(Instant::now());
        u64::try_from(left.as_millis()).unwrap_or(0)
    }
}

pub fn show(app: &AppHandle, poll: Poll) {
    app.state::<UiState>().lock().poll = Some(ShownPoll::new(poll));
    windows::update(app);
}

/// A newer poll stays.
pub fn stop(app: &AppHandle, poll_id: Uuid) {
    let state = app.state::<UiState>();
    let ended = state.lock().poll.take_if(|p| p.poll.poll_id == poll_id);
    if ended.is_some() {
        windows::update(app);
    }
}

/// `None`: the time is over.
#[tauri::command]
pub fn poll_answer(app: AppHandle, state: State<UiState>, poll_id: Uuid, option: Option<u32>) {
    if let Some(option) = option {
        state.send(UiMsg::PollAnswer(PollAnswer { poll_id, option }));
    }
    stop(&app, poll_id);
}
