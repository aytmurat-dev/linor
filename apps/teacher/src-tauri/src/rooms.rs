//! Rooms (1.8.6, 1.8.7, 1.8.11).

use crate::app::App;
use crate::db::{room_classes_key, ACTIVE, M_ORG_NAME, M_ORG_PK};
use crate::engine::Seen;
use crate::error::{AppError, Result};
use crate::internet::relay_of;
use crate::org::{class_name, room_name};
use crate::revocations;
use crate::rotation;
use crate::wallpaper;
use linor_core::crypto::Pk;
use linor_core::doc::{sign_doc, DocKind, RoomDoc, RoomFileDoc};
use linor_core::state::atomic_write;
use linor_core::time::now_ms;
use serde::Serialize;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct RoomInfo {
    room_id: Uuid,
    name: String,
    active: i64,
    /// Classes that learn here; none: all of them.
    classes: Vec<String>,
    /// Computers that answer in the local network. `None`: none does, but they may be there
    /// over the internet.
    online: Option<usize>,
    /// The teacher who has the room now.
    busy: Option<String>,
}

pub fn list(app: &App) -> Result<Vec<RoomInfo>> {
    let rows = app.db.rooms()?;
    let agents = app.db.agents()?;
    let seen = app.engine.state().seen.clone();
    rows.into_iter()
        .map(|r| {
            let here = agents
                .iter()
                .filter(|a| a.room_id == r.room_id && a.state == ACTIVE)
                .filter_map(|a| seen.get(&a.agent_pk).filter(|s| Seen::online(s)));
            let online = here.clone().count();
            Ok(RoomInfo {
                online: (online > 0 || relay_of(app, r.room_id)?.is_none()).then_some(online),
                busy: here.filter_map(|s| s.lesson_of.clone()).next(),
                room_id: r.room_id,
                name: r.name,
                active: r.active,
                classes: classes(app, r.room_id)?,
            })
        })
        .collect()
}

pub fn classes(app: &App, room_id: Uuid) -> Result<Vec<String>> {
    let text = app.db.meta(&room_classes_key(room_id))?;
    Ok(text.map_or(Ok(Vec::new()), |t| serde_json::from_str(&t))?)
}

/// The computers of the room get only the students of these classes, with the next publication
/// of the roster.
pub fn set_classes(app: &App, room_id: Uuid, classes: &[String]) -> Result<()> {
    app.admin.key()?;
    app.db.room(room_id)?;
    let classes: Result<Vec<_>> = classes.iter().map(|c| class_name(c)).collect();
    let text = serde_json::to_string(&classes?)?;
    app.db.set_meta(&room_classes_key(room_id), &text)?;
    app.db.mark_changed()
}

pub fn create(app: &App, name: &str) -> Result<Uuid> {
    let org = app.admin.key()?;
    let not_configured = || AppError::new("not_configured");
    let mut room = RoomDoc {
        org_pk: Pk::new(app.db.meta(M_ORG_PK)?.ok_or_else(not_configured)?)?,
        org_name: app.db.meta(M_ORG_NAME)?.ok_or_else(not_configured)?,
        room_id: Uuid::new_v4(),
        room_name: room_name(name)?,
        relay_url: None,
        created_ms: now_ms(),
        issued_ms: 0,
        recovery_pk: rotation::recovery_pk(app)?,
    };
    room.renew();
    let doc = sign_doc(DocKind::Room, &room, &org, None)?;
    app.db.insert_room(&room, &doc)?;
    app.db.mark_changed()?;
    Ok(room.room_id)
}

pub fn rename(app: &App, room_id: Uuid, name: &str) -> Result<()> {
    let org = app.admin.key()?;
    let old = app.db.room(room_id)?.doc;
    let mut room = old.verified_room()?;
    room.room_name = room_name(name)?;
    room.renew();
    // A computer that was away may still have to learn the new key of the organization.
    let doc = sign_doc(DocKind::Room, &room, &org, old.chain.into_iter().next())?;
    app.db.update_room(&room, &doc)?;
    app.db.mark_changed()
}

pub fn delete(app: &App, room_id: Uuid) -> Result<()> {
    app.admin.key()?;
    app.db.delete_room(room_id)?;
    wallpaper::forget_room(app, room_id);
    app.db.mark_changed()
}

/// Writes the `.lnrroom` file for the installer.
pub fn export(app: &App, room_id: Uuid, path: &Path) -> Result<()> {
    let file = RoomFileDoc {
        room: app.db.room(room_id)?.doc,
        revocations: revocations::stored_doc(app)?,
    };
    let bytes = serde_json::to_vec_pretty(&file)?;
    atomic_write(path, &bytes).map_err(AppError::file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::org;
    use crate::testing::TempDir;
    use linor_core::crypto::KeyPair;
    use linor_core::doc::SignedDoc;

    #[test]
    fn life_of_a_room() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        let id = create(&app, "A").unwrap();
        assert_eq!(create(&app, &"x".repeat(41)).unwrap_err().code, "bad_name");
        rename(&app, id, "B").unwrap();
        let file = dir.path().join("b.lnrroom");
        export(&app, id, &file).unwrap();
        let doc: SignedDoc = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let room = doc.verified_room().unwrap();
        assert_eq!((room.room_id, room.room_name.as_str()), (id, "B"));

        let pc = KeyPair::generate().unwrap().public();
        app.db.insert_agent(&pc, id, "PC", "active").unwrap();
        assert_eq!(delete(&app, id).unwrap_err().code, "room_in_use");
        app.db.set_agent_state(&pc, "removed").unwrap();
        delete(&app, id).unwrap();
        assert!(list(&app).unwrap().is_empty() && app.db.agents().unwrap().is_empty());
    }

    /// What the list of the rooms tells about a room that is not open.
    #[test]
    fn computers_and_the_teacher_of_every_room() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        let [one, two] = ["A", "B"].map(|name| create(&app, name).unwrap());
        for (room, state, lesson_of) in [
            (one, "active", None),
            (one, "active", Some("Karim")),
            (one, "pending", Some("X")),
        ] {
            let pk = KeyPair::generate().unwrap().public();
            app.db.insert_agent(&pk, room, "PC", state).unwrap();
            let seen = Seen {
                addr: ([127, 0, 0, 1], 1).into(),
                at: std::time::Instant::now(),
                lesson_of: lesson_of.map(Into::into),
                asks_install: false,
            };
            app.engine.state().seen.insert(pk, seen);
        }
        let of = |id| {
            let room = list(&app).unwrap();
            let room = room.into_iter().find(|r| r.room_id == id).unwrap();
            (room.active, room.online, room.busy)
        };
        assert_eq!(of(one), (2, Some(2), Some("Karim".into())));
        assert_eq!(of(two), (0, Some(0), None));
    }
}
