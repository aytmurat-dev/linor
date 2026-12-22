//! What the agent told the UI.

use linor_core::consts::DEFAULT_LANG;
use linor_core::proto::{AgentState, TrayState, UiConfig};
use serde::Serialize;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub seq: u32,
    pub text: String,
    pub duration_s: u32,
}

#[derive(Debug)]
pub struct Inner {
    pub config: Option<UiConfig>,
    pub tray: TrayState,
    message: Option<Message>,
}

pub struct UiState(Mutex<Inner>);

impl Default for UiState {
    fn default() -> Self {
        Self(Mutex::new(Inner {
            config: None,
            tray: TrayState::Normal,
            message: None,
        }))
    }
}

/// Everything the pages show.
#[derive(Debug, Serialize)]
pub struct UiInfo {
    version: &'static str,
    config: Option<UiConfig>,
    message: Option<Message>,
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

    pub fn set_message(&mut self, text: String, duration_s: u32) {
        let seq = self.message.as_ref().map_or(0, |m| m.seq.wrapping_add(1));
        self.message = Some(Message {
            seq,
            text,
            duration_s,
        });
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
        }
    }
}
