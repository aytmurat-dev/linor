//! Sites, programs, sound, polls, the raised hand, remote control and the clipboard
//! (7.5–7.9).

use crate::app::{App, Inner};
use crate::commands::{check, check_caller, empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::events::Event;
use linor_core::proto::{ErrCode, HelperMsg, UiMsg};
use linor_core::tools::{
    AppCloseArgs, AppRunArgs, HandEvent, InputEvent, InputMode, InputStartArgs, Poll, PollAnswer,
    PollArgs, SiteOpenArgs, SoundMuteArgs, INPUT_SILENCE_MS,
};
use linor_net::frame::read_json;
use linor_net::iroh::endpoint::RecvStream;
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The UI closes the window of a poll itself; the agent waits a little longer.
const POLL_GRACE: Duration = Duration::from_secs(2);

struct RunningPoll {
    poll: Poll,
    until: Instant,
    answer: Option<u32>,
}

struct Input {
    id: Uuid,
    mode: InputMode,
    last: Instant,
}

/// Part of [`Inner`].
#[derive(Default)]
pub struct Tools {
    hand: bool,
    muted: bool,
    poll: Option<RunningPoll>,
    input: Option<Input>,
}

fn to_ui(app: &App, msg: UiMsg) -> Reply {
    if app.ui.send(msg) {
        return empty();
    }
    Err(CmdError::new(
        ErrCode::NotFound,
        "student UI is not running",
    ))
}

// ---- sites, programs, sound ----

pub fn site_open(app: &App, args: Value) -> Reply {
    let args: SiteOpenArgs = parse(args)?;
    check(args.check())?;
    to_ui(app, UiMsg::Open { url: args.url })
}

pub fn app_run(app: &App, args: Value) -> Reply {
    let args: AppRunArgs = parse(args)?;
    let policy = app.guard.policy();
    let launchers = policy.iter().flat_map(|p| &p.base.settings.apps.launchers);
    let found = launchers.into_iter().find(|l| l.id == args.launcher_id);
    let found = found.ok_or_else(|| CmdError::new(ErrCode::NotFound, "launcher"))?;
    let (path, args) = (found.path.clone(), found.args.clone());
    to_ui(app, UiMsg::Run { path, args })
}

pub fn app_close(app: &App, args: Value) -> Reply {
    let args: AppCloseArgs = parse(args)?;
    check(args.check())?;
    if app.helper.send(HelperMsg::AppClose { exe: args.exe }) {
        return empty();
    }
    Err(CmdError::new(ErrCode::NotFound, "helper is not running"))
}

pub fn sound_mute(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: SoundMuteArgs = parse(args)?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "sound.mute")?;
    app.set_mute(&mut inner, args.on);
    empty()
}

// ---- polls ----

pub fn poll_start(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let poll: Poll = parse(args)?;
    check(poll.check())?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "poll.start")?;
    // Another one is replaced.
    let reply = to_ui(app, UiMsg::PollShow(poll.clone()))?;
    inner.tools.poll = Some(RunningPoll {
        until: Instant::now() + Duration::from_secs(poll.duration_s.into()),
        poll,
        answer: None,
    });
    Ok(reply)
}

pub fn poll_stop(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: PollArgs = parse(args)?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "poll.stop")?;
    let current = inner.tools.poll.as_ref().map(|p| p.poll.poll_id);
    // A late message must not end a newer poll.
    if current == Some(args.poll_id) {
        app.end_poll(&mut inner);
    }
    empty()
}

// ---- remote control ----

pub fn input_start(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: InputStartArgs = parse(args)?;
    check(args.check())?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "input.start")?;
    if !app.helper.send(HelperMsg::InputMode { mode: args.mode }) {
        return Err(CmdError::new(ErrCode::NotFound, "helper is not running"));
    }
    inner.tools.input = Some(Input {
        id: Uuid::new_v4(),
        mode: args.mode,
        last: Instant::now(),
    });
    empty()
}

pub fn input_stop(app: &App, ctx: &ConnCtx) -> Reply {
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "input.stop")?;
    app.end_input(&mut inner);
    empty()
}

/// Passes the events on until the stream, the remote control or the lesson ends.
pub async fn input_events(app: &Arc<App>, ctx: &ConnCtx, recv: &mut RecvStream) -> Reply {
    check_caller(app, ctx, "input.events")?;
    let id = app.inner().tools.input.as_ref().map(|i| i.id);
    let id = id.ok_or_else(|| CmdError::new(ErrCode::NotFound, "no remote control"))?;
    let result = loop {
        let limit = Duration::from_millis(INPUT_SILENCE_MS);
        let read = tokio::time::timeout(limit, read_json::<_, InputEvent>(recv));
        let Ok(Ok(event)) = read.await else {
            break empty();
        };
        if let Err(e) = check(event.check()) {
            break Err(e);
        }
        let mut inner = app.inner();
        let Some(input) = inner.tools.input.as_mut().filter(|i| i.id == id) else {
            return empty();
        };
        input.last = Instant::now();
        app.helper.send(HelperMsg::InputEv(event));
    };
    let mut inner = app.inner();
    if inner.tools.input.as_ref().is_some_and(|i| i.id == id) {
        app.end_input(&mut inner);
    }
    result
}

impl App {
    fn set_mute(&self, inner: &mut Inner, on: bool) {
        if inner.tools.muted || on {
            inner.tools.muted = on;
            self.helper.send(HelperMsg::SoundMute { on });
        }
    }

    fn end_input(&self, inner: &mut Inner) {
        if inner.tools.input.take().is_some() {
            let mode = InputMode::None;
            self.helper.send(HelperMsg::InputMode { mode });
        }
    }

    fn end_poll(&self, inner: &mut Inner) {
        if let Some(run) = inner.tools.poll.take() {
            let poll_id = run.poll.poll_id;
            self.ui.send(UiMsg::PollStop(PollArgs { poll_id }));
        }
    }

    fn set_hand(&self, inner: &mut Inner, on: bool) {
        if std::mem::replace(&mut inner.tools.hand, on) != on {
            self.send_event(Event::Hand(HandEvent { on }));
        }
    }

    /// The student raised or lowered the hand. Without a lesson nobody would see it.
    pub(crate) fn hand(&self, on: bool) {
        let mut inner = self.inner();
        let lesson = self.current_lesson(&mut inner).is_some();
        self.set_hand(&mut inner, on && lesson);
    }

    /// Only the first answer to the running poll counts.
    pub(crate) fn poll_answer(&self, answer: PollAnswer) {
        let mut inner = self.inner();
        let run = inner.tools.poll.as_mut().filter(|run| {
            run.poll.poll_id == answer.poll_id
                && run.answer.is_none()
                && (answer.option as usize) < run.poll.options.len()
                && Instant::now() < run.until + POLL_GRACE
        });
        if let Some(run) = run {
            run.answer = Some(answer.option);
            self.send_event(Event::Poll(answer));
        }
    }

    pub(crate) fn tools_after_lesson(&self, inner: &mut Inner) {
        self.end_input(inner);
        self.end_poll(inner);
        self.set_mute(inner, false);
        self.set_hand(inner, false);
    }

    /// Called once a second.
    pub(crate) fn tools_tick(&self, inner: &mut Inner) {
        let silence = Duration::from_millis(INPUT_SILENCE_MS);
        let input = inner.tools.input.as_ref();
        if input.is_some_and(|i| i.last.elapsed() >= silence) {
            self.end_input(inner);
        }
        let poll = inner.tools.poll.as_ref();
        if poll.is_some_and(|p| Instant::now() >= p.until + POLL_GRACE) {
            self.end_poll(inner);
        }
    }

    /// The clipboard stays empty while a layer of an exam is in force (7.9.4).
    pub(crate) fn guard_clipboard(&self) {
        let on = self.guard.layer().is_some_and(|l| l.layer.sticky);
        self.helper.send(HelperMsg::ClipboardGuard { on });
    }

    /// A new helper knows nothing yet.
    pub(crate) fn tools_helper_ready(&self, inner: &Inner) {
        if self.guard.layer().is_some_and(|l| l.layer.sticky) {
            self.guard_clipboard();
        }
        if inner.tools.muted {
            self.helper.send(HelperMsg::SoundMute { on: true });
        }
        if let Some(input) = &inner.tools.input {
            let mode = input.mode;
            self.helper.send(HelperMsg::InputMode { mode });
        }
    }

    /// A new student UI has lost the window of the poll.
    pub(crate) fn tools_ui_ready(&self) {
        let inner = self.inner();
        let Some(run) = &inner.tools.poll else { return };
        let left = run.until.saturating_duration_since(Instant::now());
        if run.answer.is_none() && !left.is_zero() {
            let duration_s = u32::try_from(left.as_secs()).unwrap_or(0).max(1);
            let poll = Poll {
                duration_s,
                ..run.poll.clone()
            };
            self.ui.send(UiMsg::PollShow(poll));
        }
    }

    /// What a new listener of the events has missed.
    pub(crate) fn tools_now(&self) -> Vec<Event> {
        let inner = self.inner();
        let hand = inner
            .tools
            .hand
            .then_some(Event::Hand(HandEvent { on: true }));
        let answer = inner.tools.poll.as_ref().and_then(|run| {
            let poll_id = run.poll.poll_id;
            let option = run.answer?;
            Some(Event::Poll(PollAnswer { poll_id, option }))
        });
        hand.into_iter().chain(answer).collect()
    }
}
