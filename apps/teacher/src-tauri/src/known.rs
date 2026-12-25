//! The policy of a room and the students, as the computers of the room keep them. The
//! application of an ordinary teacher has no other source of them; that of an administrator
//! learns here what another administrator has published.

use crate::app::App;
use crate::error::{AppError, Result};
use crate::org::{access, Access};
use crate::policy::{foreign, published};
use linor_core::consts::SERIAL_MAX;
use linor_core::policy::BasePolicy;
use linor_core::proto::{PolicyGetData, RosterGetData};
use linor_net::rpc::RpcClient;
use serde_json::json;
use uuid::Uuid;

/// The policy that works in the room: the own one or a newer one from a computer.
pub fn policy(app: &App, room_id: Uuid) -> Result<Option<BasePolicy>> {
    if app.db.known_serial(room_id)? <= app.db.published_serial(room_id)? {
        return published(app, room_id);
    }
    let doc = app.db.known_policy(room_id)?;
    Ok(doc.map(|doc| doc.payload()).transpose()?)
}

pub fn policy_serial(app: &App, room_id: Uuid) -> Result<u64> {
    let own = app.db.published_serial(room_id)?;
    Ok(own.max(app.db.known_serial(room_id)?))
}

/// An administrator has the list with the PINs; a list without them must not replace it.
fn wants_roster(app: &App, room_id: Uuid, serial: u64) -> Result<bool> {
    Ok(access(app)? == Access::None && serial > app.db.mirror_serial(room_id)?)
}

/// Takes what is newer on a computer. `Err` that is not about the network: do not ask again.
pub async fn learn(
    app: &App,
    room_id: Uuid,
    rpc: &RpcClient,
    policy: u64,
    roster: u64,
) -> Result<()> {
    if policy <= policy_serial(app, room_id)? && !wants_roster(app, room_id, roster)? {
        return Ok(());
    }
    // One computer is enough; the others look again a moment later.
    let Ok(_one) = app.engine.learning.try_lock() else {
        return Ok(());
    };
    if policy > policy_serial(app, room_id)? {
        let data: PolicyGetData = rpc.call("policy.get", &json!({})).await?;
        let doc = data.doc.ok_or_else(|| AppError::new("not_found"))?;
        let theirs = foreign(app, room_id, &doc)?;
        let theirs = theirs.ok_or_else(|| AppError::new("bad_signature"))?;
        app.db.set_known_policy(room_id, theirs.serial, &doc)?;
        tracing::info!(serial = theirs.serial, "policy of the room is learned");
    }
    if wants_roster(app, room_id, roster)? {
        let data: RosterGetData = rpc.call("roster.get", &json!({})).await?;
        if data.serial > SERIAL_MAX {
            return Err(AppError::new("bad_request"));
        }
        app.db.mirror_roster(room_id, &data)?;
        tracing::info!(serial = data.serial, "students are learned");
    }
    app.engine.changed.send_replace(());
    Ok(())
}
