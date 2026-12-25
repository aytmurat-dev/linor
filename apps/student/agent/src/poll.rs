//! A question for the class (7.6). The answer goes to the teacher only once, so the agent
//! remembers it until the next question or the end of the lesson.

use crate::app::{App, Inner};
use crate::commands::{check, empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::events::Event;
use linor_core::proto::{ErrCode, PollAnswer, PollStartArgs, PollStopArgs, UiMsg, LOCKED, NO_UI};
use serde_json::Value;
use std::time::{Duration, Instant};

pub struct Poll {
    args: PollStartArgs,
    until: Instant,
    /// The window is open.
    open: bool,
    answer: Option<u32>,
}

impl Poll {
    fn message(&self) -> UiMsg {
        let left = self.until.saturating_duration_since(Instant::now());
        let mut args = self.args.clone();
        args.duration_s = u32::try_from(left.as_secs()).unwrap_or(0).max(1);
        UiMsg::PollShow(args)
    }

    fn answered(&self) -> Option<PollAnswer> {
        Some(PollAnswer {
            poll_id: self.args.poll_id,
            option: self.answer?,
        })
    }
}

impl App {
    fn close_poll(&self, inner: &mut Inner) {
        if let Some(poll) = inner.poll.as_mut().filter(|p| p.open) {
            poll.open = false;
            let poll_id = poll.args.poll_id;
            self.ui.send(UiMsg::PollStop { poll_id });
        }
    }

    pub(crate) fn tick_poll(&self, inner: &mut Inner) {
        if inner
            .poll
            .as_ref()
            .is_some_and(|p| Instant::now() >= p.until)
        {
            self.close_poll(inner);
        }
    }

    pub(crate) fn poll_after_lesson(&self, inner: &mut Inner) {
        self.close_poll(inner);
        inner.poll = None;
    }

    /// A new student UI shows the open question again.
    pub(crate) fn resend_poll(&self, inner: &Inner) {
        if let Some(poll) = inner.poll.as_ref().filter(|p| p.open) {
            self.ui.send(poll.message());
        }
    }

    /// For a teacher who may have missed the event.
    pub(crate) fn poll_answered(&self) -> Option<PollAnswer> {
        self.inner().poll.as_ref()?.answered()
    }

    /// The student has chosen. Only the first answer to the open question counts.
    pub fn poll_answer(&self, answer: PollAnswer) {
        let mut inner = self.inner();
        let Some(poll) = inner.poll.as_mut() else {
            return;
        };
        let known = usize::try_from(answer.option).is_ok_and(|n| n < poll.args.options.len());
        if !poll.open || poll.args.poll_id != answer.poll_id || !known {
            return;
        }
        poll.open = false;
        poll.answer = Some(answer.option);
        self.send_event(Event::PollAnswer(answer));
    }
}

pub fn start(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: PollStartArgs = parse(args)?;
    check(args.check())?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "poll.start")?;
    if let Some(poll) = &inner.poll {
        // The teacher application asks again after the network was away.
        if poll.args.poll_id == args.poll_id {
            app.resend_poll(&inner);
            return empty();
        }
    }
    if inner.locked {
        return Err(CmdError::new(ErrCode::Conflict, LOCKED));
    }
    let poll = Poll {
        until: Instant::now() + Duration::from_secs(args.duration_s.into()),
        args,
        open: true,
        answer: None,
    };
    if !app.ui.send(poll.message()) {
        return Err(CmdError::new(ErrCode::NotFound, NO_UI));
    }
    inner.poll = Some(poll);
    empty()
}

/// Nothing happens when another question is open.
pub fn stop(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: PollStopArgs = parse(args)?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "poll.stop")?;
    let same = |p: &Poll| p.args.poll_id == args.poll_id;
    if inner.poll.as_ref().is_some_and(same) {
        app.close_poll(&mut inner);
    }
    empty()
}
