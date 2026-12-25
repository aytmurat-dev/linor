//! Mouse and keyboard of a student's computer in the window of its screen (7.8).

use crate::app::App;
use crate::error::{AppError, Result};
use crate::lesson::{checked, rpc_of};
use crate::screens::lock;
use linor_core::consts::INPUT_ALIVE_MS;
use linor_core::crypto::Pk;
use linor_core::proto::{InputEvent, InputMode, InputStartArgs};
use linor_net::frame::write_json;
use linor_net::rpc::RpcError;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

/// The open controls. The end of a sender ends its control.
#[derive(Default)]
pub struct Inputs(Mutex<HashMap<Pk, mpsc::UnboundedSender<InputEvent>>>);

impl Inputs {
    pub fn stop(&self, pk: &Pk) {
        lock(&self.0).remove(pk);
    }

    pub fn send(&self, pk: &Pk, events: Vec<InputEvent>) -> Result<()> {
        events.iter().try_for_each(|e| checked(e.check()))?;
        if let Some(sender) = lock(&self.0).get(pk) {
            for event in events {
                // Fails when the control has ended; the page is told about it.
                let _ = sender.send(event);
            }
        }
        Ok(())
    }
}

fn refused(e: RpcError) -> AppError {
    let e = AppError::from(e);
    if ["not_found", "no_student_ui"].contains(&e.code.as_str()) {
        AppError::new("view_no_user")
    } else {
        e
    }
}

/// `open`: the window is still there. `ended` is called when the control stops by itself.
pub async fn start(
    app: &App,
    pk: &Pk,
    mode: InputMode,
    open: impl Fn() -> bool,
    ended: impl FnOnce() + Send + 'static,
) -> Result<()> {
    let args = InputStartArgs { mode };
    checked(args.check())?;
    let rpc = rpc_of(app, pk)?;
    app.inputs.stop(pk);
    rpc.call::<Value>("input.start", &args)
        .await
        .map_err(refused)?;
    let (_, mut send, mut recv) = rpc
        .open_stream::<Value>("input.events", &json!({}))
        .await
        .map_err(refused)?;
    let (events, mut wanted) = mpsc::unbounded_channel();
    // The window may have been closed while the computer was answering: without it nobody would
    // give the mouse and the keyboard back.
    let mut inputs = lock(&app.inputs.0);
    if !open() {
        drop(inputs);
        let _ = send.finish();
        return Ok(());
    }
    inputs.insert(pk.clone(), events);
    drop(inputs);
    tokio::spawn(async move {
        let mut alive = tokio::time::interval(Duration::from_millis(INPUT_ALIVE_MS));
        alive.set_missed_tick_behavior(MissedTickBehavior::Delay);
        // The computer sends nothing, so this is the end of its side. Started once: a read that
        // is dropped and started again fails.
        let over = recv.read_to_end(1);
        tokio::pin!(over);
        loop {
            let event = tokio::select! {
                event = wanted.recv() => event,
                _ = &mut over => return ended(),
                _ = alive.tick() => Some(InputEvent::Wheel { dy: 0 }),
            };
            let Some(event) = event else {
                // The end of the stream ends the control on the computer.
                let _ = send.finish();
                return;
            };
            if write_json(&mut send, &event).await.is_err() {
                return ended();
            }
        }
    });
    Ok(())
}
