//! Room file: validation and installation into `state\`.

use crate::fail::{Fail, OrFail, Result, OTHER, ROOM_CONFLICT};
use linor_core::consts::{IDENTITY_FILE, MEMBERSHIP_FILE, ROOM_FILE};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::doc::{MembershipDoc, RoomDoc, SignedDoc};
use linor_core::proto::AgentState;
use linor_core::state::{atomic_write, read_json_opt};
use std::path::Path;

/// A room file that passed every check.
#[derive(Debug)]
pub struct RoomFile {
    bytes: Vec<u8>,
    pub room: RoomDoc,
}

fn read_room(path: &Path) -> Option<RoomDoc> {
    let doc = read_json_opt::<SignedDoc>(path).ok()??;
    doc.verified_room().ok()
}

pub fn load(path: &Path) -> Result<RoomFile> {
    let invalid = || {
        let shown = path.display().to_string();
        Fail::new(OTHER, "setup.room_invalid", &[("path", &shown)])
    };
    let bytes = std::fs::read(path).map_err(|_| invalid())?;
    parse(bytes).ok_or_else(invalid)
}

/// Checks the kind, the signer and the signature of a room document.
pub fn parse(bytes: Vec<u8>) -> Option<RoomFile> {
    let doc: SignedDoc = serde_json::from_slice(&bytes).ok()?;
    let room = doc.verified_room().ok()?;
    Some(RoomFile { bytes, room })
}

/// The computer must not belong to another organization.
pub fn check_conflict(state_dir: &Path, new: &RoomFile) -> Result<()> {
    match read_room(&state_dir.join(ROOM_FILE)) {
        Some(old) if old.org_pk != new.room.org_pk => Err(Fail::new(
            ROOM_CONFLICT,
            "setup.room_conflict",
            &[("org", &old.org_name)],
        )),
        _ => Ok(()),
    }
}

/// Writes `room.json`. The approval is deleted when the room changes.
pub fn install(state_dir: &Path, new: &RoomFile) -> Result<()> {
    check_conflict(state_dir, new)?;
    let target = state_dir.join(ROOM_FILE);
    let same_room = read_room(&target).is_some_and(|old| old.room_id == new.room.room_id);
    if !same_room {
        // First the approval: an interruption must not leave it next to a foreign room.
        match std::fs::remove_file(state_dir.join(MEMBERSHIP_FILE)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(e).or_fail(MEMBERSHIP_FILE)
            }
            _ => {}
        }
    }
    atomic_write(&target, &new.bytes).or_fail(ROOM_FILE)
}

/// Public key of the agent, when it has already created one.
pub fn agent_pk(state_dir: &Path) -> Option<Pk> {
    let seed = std::fs::read_to_string(state_dir.join(IDENTITY_FILE)).ok()?;
    Some(KeyPair::from_seed_hex(&seed).ok()?.public())
}

/// The state that the agent derives from the same files.
pub fn agent_state(state_dir: &Path) -> AgentState {
    let Some(room) = read_room(&state_dir.join(ROOM_FILE)) else {
        return AgentState::Unpaired;
    };
    let member = read_json_opt::<SignedDoc>(&state_dir.join(MEMBERSHIP_FILE))
        .ok()
        .flatten()
        .and_then(|doc| doc.payload::<MembershipDoc>().ok())
        .is_some_and(|m| m.room_id == room.room_id);
    if member {
        AgentState::Active
    } else {
        AgentState::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linor_core::doc::{sign_doc, DocKind};
    use std::path::PathBuf;
    use uuid::Uuid;

    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("linor-setup-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn room_file(&self, org: &KeyPair, signer: &KeyPair) -> PathBuf {
            let room = RoomDoc {
                org_pk: org.public(),
                org_name: "Org".into(),
                room_id: Uuid::new_v4(),
                room_name: "Room".into(),
                relay_url: None,
                created_ms: 0,
            };
            let doc = sign_doc(DocKind::Room, &room, signer, None).unwrap();
            let path = self.0.join(format!("{}.lnrroom", room.room_id));
            std::fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
            path
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_correctly_signed_rooms() {
        let dir = Dir::new();
        let org = KeyPair::generate().unwrap();
        load(&dir.room_file(&org, &org)).unwrap();
        let forged = dir.room_file(&org, &KeyPair::generate().unwrap());
        assert_eq!(load(&forged).unwrap_err().code, OTHER);
        let garbage = dir.0.join("x.lnrroom");
        std::fs::write(&garbage, "{}").unwrap();
        assert_eq!(load(&garbage).unwrap_err().code, OTHER);
        assert_eq!(load(&dir.0.join("missing")).unwrap_err().code, OTHER);
    }

    #[test]
    fn changing_the_room() {
        let dir = Dir::new();
        let org = KeyPair::generate().unwrap();
        let member = dir.0.join(MEMBERSHIP_FILE);
        assert_eq!(agent_state(&dir.0), AgentState::Unpaired);
        let first = load(&dir.room_file(&org, &org)).unwrap();
        install(&dir.0, &first).unwrap();
        assert_eq!(agent_state(&dir.0), AgentState::Pending);

        let approval = MembershipDoc {
            room_id: first.room.room_id,
            agent_pk: org.public(),
            pc_name: "PC".into(),
            approved_ms: 0,
        };
        let doc = sign_doc(DocKind::Membership, &approval, &org, None).unwrap();
        std::fs::write(&member, serde_json::to_vec(&doc).unwrap()).unwrap();
        // The same room again keeps the approval.
        install(&dir.0, &first).unwrap();
        assert_eq!(agent_state(&dir.0), AgentState::Active);

        // Another organization changes nothing.
        let foreign = KeyPair::generate().unwrap();
        let other = load(&dir.room_file(&foreign, &foreign)).unwrap();
        assert_eq!(install(&dir.0, &other).unwrap_err().code, ROOM_CONFLICT);
        assert_eq!(agent_state(&dir.0), AgentState::Active);

        // Another room of the same organization needs a new approval.
        let second = load(&dir.room_file(&org, &org)).unwrap();
        install(&dir.0, &second).unwrap();
        assert!(!member.exists());
        assert_eq!(agent_state(&dir.0), AgentState::Pending);
    }
}
