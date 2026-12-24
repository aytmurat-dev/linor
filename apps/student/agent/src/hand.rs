//! The student calls the teacher (7.7.3).

use crate::activity::within;
use crate::app::{App, Inner};
use crate::events::Event;
use linor_core::proto::{HandEvent, UiMsg};

const HAND_PAUSE_MS: i64 = 1000;

impl App {
    /// The student UI shows what comes back from here, not what was clicked.
    fn set_hand(&self, inner: &mut Inner, on: bool) {
        if std::mem::replace(&mut inner.hand, on) != on {
            self.ui.send(UiMsg::Hand { on });
            self.send_event(Event::Hand(HandEvent { on }));
        }
    }

    /// Only during a lesson: nobody would see the hand without a teacher.
    pub fn hand(&self, on: bool) {
        let mut inner = self.inner();
        let now = self.clock.now_ms();
        // Every change goes to the teacher; a flood would push other events out.
        let on = on && self.current_lesson(&mut inner).is_some();
        if inner.hand == on || within(inner.hand_ms, now, HAND_PAUSE_MS) {
            return;
        }
        inner.hand_ms = now;
        self.set_hand(&mut inner, on);
    }

    pub(crate) fn hand_after_lesson(&self, inner: &mut Inner) {
        self.set_hand(inner, false);
    }
}
