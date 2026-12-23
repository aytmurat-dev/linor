//! What the agent told the UI.

use crate::demo::Demo;
use linor_core::consts::DEFAULT_LANG;
use linor_core::proto::{AgentState, DemoMode, TrayState, UiConfig};
use serde::Serialize;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub seq: u32,
    pub text: String,
    pub duration_s: u32,
}

pub struct Inner {
    pub config: Option<UiConfig>,
    pub tray: TrayState,
    pub demo: Option<Demo>,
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
        });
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
