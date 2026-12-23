//! State files of the agent and the state derived from them (D.5).

use crate::layer::load_layer;
use crate::login::load_roster;
use crate::policy::{self, ActivePolicy, Revocations};
use anyhow::{bail, Context, Result};
use linor_core::consts::{IDENTITY_FILE, MEMBERSHIP_FILE, ROOM_FILE, STATE_DIR};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::doc::{DocKind, MembershipDoc, RoomDoc, SignedDoc};
use linor_core::permit::{check_admin_signed, PermitError};
use linor_core::policy::StoredLayer;
use linor_core::proto::AgentState;
use linor_core::state::{atomic_write, mark_bad, read_json_opt};
use linor_core::tools::RosterDoc;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Everything read from `state\` at start.
pub struct Loaded {
    pub identity: KeyPair,
    pub room: Option<RoomDoc>,
    pub membership: Option<MembershipDoc>,
    pub policy: Option<ActivePolicy>,
    pub layer: Option<StoredLayer>,
    pub revocations: Revocations,
    pub roster: Option<RosterDoc>,
}

pub fn agent_state(paired: bool, member: bool) -> AgentState {
    match (paired, member) {
        (false, _) => AgentState::Unpaired,
        (true, false) => AgentState::Pending,
        (true, true) => AgentState::Active,
    }
}

pub fn state_file(data_dir: &Path, name: &str) -> PathBuf {
    data_dir.join(STATE_DIR).join(name)
}

pub fn load(data_dir: &Path, now_ms: i64) -> Result<Loaded> {
    let identity = load_identity(&state_file(data_dir, IDENTITY_FILE))?;
    tracing::info!(agent_pk = %identity.public(), "identity");
    let room = load_or_mark_bad(&state_file(data_dir, ROOM_FILE), read_room);
    let membership = room.as_ref().and_then(|room| {
        load_or_mark_bad(&state_file(data_dir, MEMBERSHIP_FILE), |path| {
            read_membership(path, room, &identity.public(), now_ms)
        })
    });
    let policy = room
        .as_ref()
        .and_then(|room| policy::load_policy(data_dir, room));
    let revocations = room
        .as_ref()
        .map(|room| policy::load_revocations(data_dir, &room.org_pk))
        .unwrap_or_default();
    let layer = load_layer(data_dir, now_ms);
    let roster = room.as_ref().and_then(|room| load_roster(data_dir, room));
    Ok(Loaded {
        identity,
        room,
        membership,
        policy,
        layer,
        revocations,
        roster,
    })
}

fn load_identity(path: &Path) -> Result<KeyPair> {
    match std::fs::read_to_string(path) {
        Ok(text) => match KeyPair::from_seed_hex(&text) {
            Ok(key) => return Ok(key),
            Err(e) => {
                tracing::error!("{}: {e}", path.display());
                mark_bad(path)?;
            }
        },
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e).context(path.display().to_string()),
    }
    let key = KeyPair::generate()?;
    atomic_write(path, key.seed_hex().as_bytes())?;
    tracing::info!("new identity created");
    Ok(key)
}

/// A damaged file is renamed to `<name>.bad` and treated as missing.
pub(crate) fn load_or_mark_bad<T>(
    path: &Path,
    read: impl Fn(&Path) -> Result<Option<T>>,
) -> Option<T> {
    match read(path) {
        Ok(value) => value,
        Err(e) => {
            tracing::error!("{}: {e:#}", path.display());
            if let Err(e) = mark_bad(path) {
                tracing::error!("{}: {e}", path.display());
            }
            None
        }
    }
}

fn read_room(path: &Path) -> Result<Option<RoomDoc>> {
    let Some(doc) = read_json_opt::<SignedDoc>(path)? else {
        return Ok(None);
    };
    Ok(Some(doc.verified_room()?))
}

fn read_membership(
    path: &Path,
    room: &RoomDoc,
    agent_pk: &Pk,
    now_ms: i64,
) -> Result<Option<MembershipDoc>> {
    let Some(doc) = read_json_opt::<SignedDoc>(path)? else {
        return Ok(None);
    };
    if doc.kind != DocKind::Membership {
        bail!("not a membership document");
    }
    match check_admin_signed(&doc, &room.org_pk, now_ms, &[]) {
        // The signer's permit was valid when the document was accepted. Its later expiry
        // must not turn an approved computer back into a pending one.
        Ok(()) | Err(PermitError::Expired) => {}
        Err(e) => bail!("signature: {e}"),
    }
    let membership: MembershipDoc = doc.payload()?;
    check_membership(&membership, room, agent_pk)?;
    Ok(Some(membership))
}

/// The document names this room and this computer.
pub fn check_membership(m: &MembershipDoc, room: &RoomDoc, agent_pk: &Pk) -> Result<()> {
    if m.room_id != room.room_id {
        bail!("membership belongs to another room");
    }
    if m.agent_pk != *agent_pk {
        bail!("membership belongs to another computer");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use linor_core::doc::sign_doc;
    use linor_core::time::now_ms;
    use uuid::Uuid;

    struct Fx {
        dir: PathBuf,
        org: KeyPair,
        room: RoomDoc,
    }

    impl Fx {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("linor-agent-{}", Uuid::new_v4()));
            std::fs::create_dir_all(dir.join(STATE_DIR)).unwrap();
            let org = KeyPair::generate().unwrap();
            let room = RoomDoc {
                org_pk: org.public(),
                org_name: "O".into(),
                room_id: Uuid::new_v4(),
                room_name: "R".into(),
                relay_url: None,
                created_ms: 0,
            };
            Self { dir, org, room }
        }

        fn write(&self, name: &str, doc: &SignedDoc) {
            let bytes = serde_json::to_vec(doc).unwrap();
            std::fs::write(state_file(&self.dir, name), bytes).unwrap();
        }

        fn write_room(&self) {
            self.write(
                ROOM_FILE,
                &sign_doc(DocKind::Room, &self.room, &self.org, None).unwrap(),
            );
        }

        fn write_membership(&self, agent_pk: Pk, signer: &KeyPair) {
            let m = MembershipDoc {
                room_id: self.room.room_id,
                agent_pk,
                pc_name: "PC-1".into(),
                approved_ms: 0,
            };
            self.write(
                MEMBERSHIP_FILE,
                &sign_doc(DocKind::Membership, &m, signer, None).unwrap(),
            );
        }

        fn state(&self) -> AgentState {
            let l = load(&self.dir, now_ms()).unwrap();
            agent_state(l.room.is_some(), l.membership.is_some())
        }

        fn exists(&self, name: &str) -> bool {
            state_file(&self.dir, name).exists()
        }
    }

    impl Drop for Fx {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn three_states_and_a_stable_identity() {
        let f = Fx::new();
        assert_eq!(f.state(), AgentState::Unpaired);
        let pk = load(&f.dir, 0).unwrap().identity.public();
        f.write_room();
        assert_eq!(f.state(), AgentState::Pending);
        f.write_membership(pk.clone(), &f.org);
        assert_eq!(f.state(), AgentState::Active);
        assert_eq!(load(&f.dir, 0).unwrap().identity.public(), pk);
    }

    #[test]
    fn damaged_room_is_set_aside() {
        let f = Fx::new();
        std::fs::write(state_file(&f.dir, ROOM_FILE), "{").unwrap();
        assert_eq!(f.state(), AgentState::Unpaired);
        assert!(f.exists("room.json.bad") && !f.exists(ROOM_FILE));
        // Signed by a key other than the one it names.
        let other = KeyPair::generate().unwrap();
        f.write(
            ROOM_FILE,
            &sign_doc(DocKind::Room, &f.room, &other, None).unwrap(),
        );
        assert_eq!(f.state(), AgentState::Unpaired);
    }

    #[test]
    fn foreign_membership_is_set_aside() {
        let f = Fx::new();
        f.write_room();
        let pk = load(&f.dir, 0).unwrap().identity.public();
        f.write_membership(pk, &KeyPair::generate().unwrap());
        assert_eq!(f.state(), AgentState::Pending);
        assert!(f.exists("membership.json.bad"));
        f.write_membership(KeyPair::generate().unwrap().public(), &f.org);
        assert_eq!(f.state(), AgentState::Pending);
    }
}
