//! The roster of the students (7.1.7, F.7).

use crate::app::{lock, App};
use crate::commands::{blocking, data, log_admin, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::login::state_of;
use crate::policy::room;
use crate::state::{load_or_mark_bad, state_file};
use anyhow::{bail, Result};
use linor_core::consts::{ROSTER_FILE, ROSTER_MAX};
use linor_core::doc::{check_serial, DocKind, RoomDoc, RosterDoc, SerialError, SignedDoc};
use linor_core::permit::SignerCheck;
use linor_core::proto::{DocArgs, ErrCode, RosterGetData, SerialData};
use linor_core::state::{atomic_write, read_json_opt};
use serde_json::Value;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// The accepted roster; the lock is held while it changes.
#[derive(Default)]
pub struct Roster(Mutex<Option<Arc<RosterDoc>>>);

impl Roster {
    pub fn new(roster: Option<RosterDoc>) -> Self {
        Self(Mutex::new(roster.map(Arc::new)))
    }

    pub fn get(&self) -> Option<Arc<RosterDoc>> {
        lock(&self.0).clone()
    }
}

fn bad(msg: impl Into<String>) -> CmdError {
    CmdError::new(ErrCode::BadRequest, msg)
}

/// Rule 4 of F.7.
fn check_size(roster: &RosterDoc) -> Result<(), CmdError> {
    if roster.students.len() > ROSTER_MAX {
        return Err(CmdError::new(ErrCode::TooLarge, "too many students"));
    }
    Ok(())
}

/// The roster is for the whole organization, not for one room.
fn signer<'a>(room: &'a RoomDoc, revoked: &'a [Uuid]) -> SignerCheck<'a> {
    SignerCheck {
        org_pk: &room.org_pk,
        room_id: None,
        revoked,
    }
}

/// Reads the stored roster and checks it again. A damaged file is set aside.
pub fn load_roster(data_dir: &Path, room: &RoomDoc) -> Option<RosterDoc> {
    load_or_mark_bad(&state_file(data_dir, ROSTER_FILE), |path| {
        let Some(doc) = read_json_opt::<SignedDoc>(path)? else {
            return Ok(None);
        };
        if doc.kind != DocKind::Roster {
            bail!("not a roster");
        }
        let roster: RosterDoc = doc.payload()?;
        signer(room, &[]).stored_admin(&doc, roster.issued_ms)?;
        if check_size(&roster).is_err() {
            bail!("too many students");
        }
        Ok(Some(roster))
    })
}

pub async fn put(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    let doc = parse::<DocArgs>(args)?.doc;
    let room = room(app)?;
    if doc.kind != DocKind::Roster {
        return Err(bad("not a roster"));
    }
    if !doc.verify_sig() {
        return Err(bad("bad_signature"));
    }
    let roster: RosterDoc = doc.payload().map_err(|e| bad(e.to_string()))?;
    signer(&room, &app.revoked().revoked)
        .new_admin(&doc, roster.issued_ms, app.clock.now_ms())
        .map_err(|e| CmdError::new(ErrCode::Forbidden, e.code()))?;
    check_size(&roster)?;
    let by_org = doc.signer == room.org_pk;
    let serial = roster.serial;
    let state = app.clone();
    blocking(move || Ok::<_, String>(accept(&state, &doc, roster, by_org))).await??;
    // After the lock of the roster: the login takes the two locks in the other order.
    app.roster_changed();
    log_admin(app, ctx, "roster", None);
    data(&SerialData { serial })
}

pub fn get(app: &App) -> RosterGetData {
    let Some(roster) = app.roster.get() else {
        return RosterGetData::default();
    };
    RosterGetData {
        serial: roster.serial,
        students: roster.students.iter().map(state_of).collect(),
        seats: roster.seats.clone(),
    }
}

fn accept(app: &App, doc: &SignedDoc, roster: RosterDoc, by_org: bool) -> Result<(), CmdError> {
    let mut current = lock(&app.roster.0);
    let stored = current.as_ref().map(|r| r.serial);
    check_serial(roster.serial, stored, by_org).map_err(|e| match e {
        SerialError::Conflict => {
            let mut err = CmdError::new(ErrCode::Conflict, "a newer roster is stored");
            err.extra
                .insert("stored_serial".into(), stored.unwrap_or(0).into());
            err
        }
        e => bad(e.to_string()),
    })?;
    let bytes = serde_json::to_vec(doc).map_err(CmdError::internal)?;
    atomic_write(&state_file(&app.cfg.data_dir, ROSTER_FILE), &bytes)
        .map_err(CmdError::internal)?;
    // A damaged one that was set aside is of no use any more.
    let bad = state_file(&app.cfg.data_dir, &format!("{ROSTER_FILE}.bad"));
    match std::fs::remove_file(bad) {
        Err(e) if e.kind() != ErrorKind::NotFound => tracing::warn!("the damaged roster: {e}"),
        _ => {}
    }
    let serial = roster.serial;
    let students = roster.students.len();
    *current = Some(Arc::new(roster));
    tracing::info!(serial, students, "roster accepted");
    Ok(())
}
