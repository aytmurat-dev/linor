//! The teacher uses the mouse and the keyboard of this computer (7.8).

use crate::app::{App, Inner};
use crate::commands::{check, check_caller, empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use linor_core::consts::INPUT_SILENCE_MS;
use linor_core::proto::{ErrCode, HelperMsg, InputEvent, InputMode, InputStartArgs};
use linor_net::frame::read_json;
use linor_net::iroh::endpoint::{RecvStream, SendStream};
use linor_net::rpc::reply_ok;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::timeout;
use uuid::Uuid;

const SILENCE: Duration = Duration::from_millis(INPUT_SILENCE_MS);

/// A control of the computer; the next `input.start` begins a new one.
pub struct Control {
    id: Uuid,
    /// The last event.
    last: Instant,
}

impl App {
    pub(crate) fn stop_input(&self, inner: &mut Inner) {
        if inner.control.take().is_some() {
            let mode = InputMode::None;
            self.helper.send(HelperMsg::InputMode { mode });
            self.send_tray(inner);
            self.db.log_event("input_off", None, None);
        }
    }

    /// Without events the student gets the computer back.
    pub(crate) fn tick_input(&self, inner: &mut Inner) {
        let old = |c: &Control| c.last.elapsed() >= SILENCE;
        if inner.control.as_ref().is_some_and(old) {
            self.stop_input(inner);
        }
    }

    /// `false`: this control is over.
    fn input_event(&self, id: Uuid, event: InputEvent) -> bool {
        let mut inner = self.inner();
        let Some(control) = inner.control.as_mut().filter(|c| c.id == id) else {
            return false;
        };
        control.last = Instant::now();
        self.helper.send(HelperMsg::InputEv(event))
    }
}

pub fn start(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: InputStartArgs = parse(args)?;
    check(args.check())?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "input.start")?;
    if !app.helper.send(HelperMsg::InputMode { mode: args.mode }) {
        return Err(CmdError::new(ErrCode::NotFound, "nobody is logged on"));
    }
    inner.control = Some(Control {
        id: Uuid::new_v4(),
        last: Instant::now(),
    });
    app.send_tray(&inner);
    let by = json!({"by": ctx.holder_name, "permit": ctx.serial});
    app.db.log_event("input_on", None, Some(&by));
    empty()
}

pub fn stop(app: &App, ctx: &ConnCtx) -> Reply {
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "input.stop")?;
    app.stop_input(&mut inner);
    empty()
}

/// Runs `input.events`: carries out the events of the control that `input.start` has begun.
pub async fn events(
    app: &Arc<App>,
    ctx: &ConnCtx,
    id: Uuid,
    send: &mut SendStream,
    recv: &mut RecvStream,
) -> Result<(), CmdError> {
    const OP: &str = "input.events";
    check_caller(app, ctx, OP)?;
    let control = {
        let mut inner = app.inner();
        owned_lesson(app, &mut inner, ctx, OP)?;
        let control = inner.control.as_ref().map(|c| c.id);
        control.ok_or_else(|| CmdError::new(ErrCode::NotFound, "no input.start"))?
    };
    if reply_ok(send, id, &json!({})).await.is_ok() {
        while let Ok(Ok(event)) = timeout(SILENCE, read_json::<_, InputEvent>(recv)).await {
            if event.check().is_err() || !app.input_event(control, event) {
                break;
            }
        }
    }
    let mut inner = app.inner();
    if inner.control.as_ref().is_some_and(|c| c.id == control) {
        app.stop_input(&mut inner);
    }
    Ok(())
}
