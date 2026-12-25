//! The freeze sheet of the administration section (3.7).

use crate::agents::admin_ask;
use crate::app::App;
use crate::engine::active_rows;
use crate::error::{AppError, Result};
use crate::lesson::{checked, ActionResult, Targets};
use crate::policy::published;
use futures_util::future::join_all;
use linor_core::crypto::Pk;
use linor_core::proto::{FreezeGetData, FreezeMode, FreezeSetArgs, FreezeState};
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;
use uuid::Uuid;

/// The computer starts PowerShell to answer.
const GET_WAIT: Duration = Duration::from_secs(30);
/// The first freeze runs many commands on the computer.
const SET_WAIT: Duration = Duration::from_secs(180);

/// One row of the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PcFreeze {
    pub agent_pk: Pk,
    pub pc_name: String,
    pub online: bool,
    pub data: Option<FreezeGetData>,
    pub error: Option<String>,
    /// Not frozen yet: the checklist comes first (3.7.3).
    pub first: bool,
}

/// Asks every online computer of the room.
pub async fn status(app: &App, room_id: Uuid) -> Result<Vec<PcFreeze>> {
    app.admin.check()?;
    let rows = active_rows(app, room_id)?;
    let args = &json!({});
    let answers = join_all(rows.iter().map(|row| async {
        let online = app.engine.address(&row.agent_pk).is_ok();
        let answer = if online || app.engine.over_internet(&row.agent_pk) {
            // Without the local network this only gives the reason.
            Some(admin_ask(app, &row.agent_pk, "freeze.get", args, GET_WAIT).await)
        } else {
            None
        };
        (online, answer)
    }))
    .await;
    let known = app.db.frozen_before()?;
    let limits = published(app, room_id)?.map_or_else(Default::default, |p| p.settings.freeze);
    let mut state = app.engine.state();
    let pcs = rows
        .into_iter()
        .zip(answers)
        .map(|(row, (online, answer))| {
            let (data, error) = match answer.transpose() {
                Ok(data) => (data, None),
                Err(e) => (None, Some(e.code)),
            };
            if let (Some(data), Some(link)) = (&data, state.links.get_mut(&row.agent_pk)) {
                link.measured(data, &limits);
            }
            let frozen = |d: &FreezeGetData| [d.current, d.next].contains(&FreezeState::Frozen);
            PcFreeze {
                first: !known.contains(&row.agent_pk) && !data.as_ref().is_some_and(frozen),
                agent_pk: row.agent_pk,
                pc_name: row.pc_name,
                online,
                data,
                error,
            }
        });
    Ok(pcs.collect())
}

/// Freezes or thaws computers of one room. Returns when all of them have answered.
pub async fn set(
    app: &App,
    room_id: Uuid,
    targets: &Targets,
    args: &FreezeSetArgs,
) -> Result<Vec<ActionResult>> {
    app.admin.touch()?;
    targets.check()?;
    checked(args.check())?;
    if args.mode == FreezeMode::Frozen && !app.freeze_ok {
        return Err(AppError::new("freeze_off"));
    }
    let mut rows = active_rows(app, room_id)?;
    if let Targets::Some(pks) = targets {
        rows.retain(|r| pks.contains(&r.agent_pk));
    }
    let calls = rows.into_iter().map(|row| async move {
        let error = set_one(app, &row.agent_pk, args).await.err();
        ActionResult {
            agent_pk: row.agent_pk,
            error: error.map(|e| e.code),
        }
    });
    Ok(join_all(calls).await)
}

async fn set_one(app: &App, pk: &Pk, args: &FreezeSetArgs) -> Result<()> {
    let detail = serde_json::to_string(args)?;
    let audit = |action: &str, detail: &str| app.db.audit(action, Some(pk.as_str()), Some(detail));
    app.engine.address(pk)?;
    // The computer may do it although its answer never comes (V12C-12).
    audit("freeze_ask", &detail)?;
    let answer = admin_ask::<Value>(app, pk, "freeze.set", args, SET_WAIT).await;
    let answer = match answer {
        Err(e) if e.is_network() && is_done(app, pk, args.mode).await => Ok(()),
        Err(e) => Err(match e.code.as_str() {
            // The arguments were checked here, so the feature of Windows is off there.
            "bad_request" => AppError::new("freeze_unavailable"),
            "too_large" => AppError::new("update_no_space"),
            "busy" => AppError::new("lesson_active"),
            _ => e,
        }),
        Ok(_) => Ok(()),
    };
    match answer {
        Ok(()) => audit("freeze_set", &detail),
        Err(e) => {
            audit("freeze_failed", &e.code)?;
            Err(e)
        }
    }
}

/// The computer has the wanted state after its next start.
async fn is_done(app: &App, pk: &Pk, mode: FreezeMode) -> bool {
    let answer = admin_ask::<FreezeGetData>(app, pk, "freeze.get", &json!({}), GET_WAIT).await;
    let wanted = match mode {
        FreezeMode::Frozen => FreezeState::Frozen,
        FreezeMode::Thawed => FreezeState::Thawed,
    };
    answer.is_ok_and(|data| data.next == wanted)
}
