//! Signed documents (D.2) and their payloads (D.3).

use crate::consts::{DOC_CONTEXT, SERIAL_FIRST_MAX, SERIAL_JUMP_MAX, SERIAL_MAX};
use crate::crypto::{verify, KeyPair, Pk};
use crate::error::{Error, Result};
use crate::policy::Layer;
use crate::time::now_ms;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum DocKind {
    Room,
    Permit,
    Membership,
    PolicyBase,
    Template,
    Roster,
    Grant,
    UpdateManifest,
    Revocations,
    Takeover,
    OrgTransfer,
    SoftJob,
    InstallGrant,
}

impl DocKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Room => "room",
            Self::Permit => "permit",
            Self::Membership => "membership",
            Self::PolicyBase => "policy_base",
            Self::Template => "template",
            Self::Roster => "roster",
            Self::Grant => "grant",
            Self::UpdateManifest => "update_manifest",
            Self::Revocations => "revocations",
            Self::Takeover => "takeover",
            Self::OrgTransfer => "org_transfer",
            Self::SoftJob => "soft_job",
            Self::InstallGrant => "install_grant",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SignedDoc {
    pub v: u32,
    pub kind: DocKind,
    pub payload_b64: String,
    pub signer: Pk,
    pub sig: String,
    #[serde(default)]
    pub chain: Vec<SignedDoc>,
}

fn signed_bytes(kind: DocKind, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(DOC_CONTEXT.len() + payload.len() + 20);
    out.extend_from_slice(DOC_CONTEXT);
    out.push(b'\n');
    out.extend_from_slice(kind.as_str().as_bytes());
    out.push(b'\n');
    out.extend_from_slice(payload);
    out
}

/// Serializes `payload` once and signs exactly those bytes.
pub fn sign_doc<T: Serialize>(
    kind: DocKind,
    payload: &T,
    keypair: &KeyPair,
    chain: Option<SignedDoc>,
) -> Result<SignedDoc> {
    let bytes = serde_json::to_vec(payload)?;
    Ok(SignedDoc {
        v: 1,
        kind,
        sig: keypair.sign(&signed_bytes(kind, &bytes)),
        payload_b64: STANDARD.encode(&bytes),
        signer: keypair.public(),
        chain: chain.into_iter().collect(),
    })
}

impl SignedDoc {
    /// Tells two documents with the same serial apart; proves nothing.
    pub fn short_id(&self) -> String {
        self.sig.chars().take(16).collect()
    }

    fn payload_bytes(&self) -> Result<Vec<u8>> {
        STANDARD
            .decode(&self.payload_b64)
            .map_err(|_| Error::InvalidDoc("payload is not base64"))
    }

    /// Checks the version, the chain shape and the signature over the payload bytes.
    pub fn verify_sig(&self) -> bool {
        if self.v != 1 || self.chain.len() > 1 {
            return false;
        }
        match self.payload_bytes() {
            Ok(bytes) => verify(&self.signer, &signed_bytes(self.kind, &bytes), &self.sig),
            Err(_) => false,
        }
    }

    /// Parses the payload. Does not check the signature.
    pub fn payload<T: DeserializeOwned>(&self) -> Result<T> {
        if self.v != 1 {
            return Err(Error::InvalidDoc("unsupported version"));
        }
        Ok(serde_json::from_slice(&self.payload_bytes()?)?)
    }

    /// Verifies a room document against the organization key inside it and returns the payload.
    /// This is how an agent or the installer first learns `org_pk`.
    pub fn verified_room(&self) -> Result<RoomDoc> {
        if self.kind != DocKind::Room {
            return Err(Error::InvalidDoc("not a room document"));
        }
        if !self.verify_sig() {
            return Err(Error::InvalidDoc("bad signature"));
        }
        let room: RoomDoc = self.payload()?;
        if room.org_pk != self.signer {
            return Err(Error::InvalidDoc("signer is not the organization"));
        }
        Ok(room)
    }

    /// The document of `old` under another key of the organization. Whoever steals the old key
    /// cannot make one: the recovery key, kept apart, has to sign the change as well (H01-04).
    pub fn moved_room(&self, old: &RoomDoc) -> Result<RoomDoc> {
        let refused = Err(Error::InvalidDoc("not moved by the recovery key"));
        let new = self.verified_room()?;
        let Some(transfer) = self.chain.first() else {
            return refused;
        };
        let Some(by_old) = transfer.chain.first() else {
            return refused;
        };
        let signed = |doc: &SignedDoc, by: Option<&Pk>| {
            doc.kind == DocKind::OrgTransfer && Some(&doc.signer) == by && doc.verify_sig()
        };
        let same = by_old.payload_b64 == transfer.payload_b64;
        if !same
            || !signed(transfer, old.recovery_pk.as_ref())
            || !signed(by_old, Some(&old.org_pk))
        {
            return refused;
        }
        let change: OrgTransferDoc = transfer.payload()?;
        if change.from != old.org_pk || change.to != new.org_pk || new.room_id != old.room_id {
            return refused;
        }
        Ok(new)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RoomDoc {
    pub org_pk: Pk,
    pub org_name: String,
    #[ts(type = "string")]
    pub room_id: Uuid,
    pub room_name: String,
    #[serde(default)]
    pub relay_url: Option<String>,
    #[ts(type = "number")]
    pub created_ms: i64,
    /// Time of this version: a computer refuses an older one. 0 in the first versions.
    #[serde(default)]
    #[ts(type = "number")]
    pub issued_ms: i64,
    /// The computers keep the first one: only its owner may give them another organization key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub recovery_pk: Option<Pk>,
}

/// The organization gets another key. Signed by the old key and then by the recovery key, over
/// the same bytes; travels in the chain of the room documents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgTransferDoc {
    pub from: Pk,
    pub to: Pk,
}

pub fn sign_transfer(old: &KeyPair, new: &Pk, recovery: &KeyPair) -> Result<SignedDoc> {
    let change = OrgTransferDoc {
        from: old.public(),
        to: new.clone(),
    };
    let by_old = sign_doc(DocKind::OrgTransfer, &change, old, None)?;
    sign_doc(DocKind::OrgTransfer, &change, recovery, Some(by_old))
}

impl RoomDoc {
    /// The computer already knows another recovery key: a thief of the organization key must not
    /// put an own one in its place.
    pub fn keeps_recovery(&self, old: &Self) -> bool {
        old.recovery_pk.is_none() || old.recovery_pk == self.recovery_pk
    }

    /// Always later than the version before, whatever the clock says.
    pub fn renew(&mut self) {
        self.issued_ms = now_ms().max(self.issued_ms + 1);
    }
}

/// `.lnrroom` and `room.json`: the room and what a new computer has to know before anybody can
/// approve it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomFileDoc {
    #[serde(flatten)]
    pub room: SignedDoc,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revocations: Option<SignedDoc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Teacher,
    Admin,
    /// A role added by a later version; it grants nothing here.
    #[serde(other)]
    Unknown,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PermitDoc {
    #[ts(type = "string")]
    pub serial: Uuid,
    pub holder_pk: Pk,
    pub holder_name: String,
    pub roles: Vec<Role>,
    /// Key of a deputy administrator: only it has the role `admin`, and the application keeps
    /// it encrypted with a password.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub admin_pk: Option<Pk>,
    /// Room ids, or `["*"]` for every room.
    pub rooms: Vec<String>,
    /// Works also over the internet. The permits of the first versions do.
    #[serde(default = "yes")]
    pub net: bool,
    #[ts(type = "number")]
    pub not_before_ms: i64,
    #[ts(type = "number")]
    pub not_after_ms: i64,
}

/// An administrator lets a teacher take the lesson of another one (8.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TakeoverDoc {
    /// The new lesson.
    #[ts(type = "string")]
    pub lesson_id: Uuid,
    pub teacher_pk: Pk,
    #[ts(type = "number")]
    pub issued_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MembershipDoc {
    #[ts(type = "string")]
    pub room_id: Uuid,
    pub agent_pk: Pk,
    pub pc_name: String,
    #[ts(type = "number")]
    pub approved_ms: i64,
}

/// Saved lesson layer of a teacher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TemplateDoc {
    #[ts(type = "string")]
    pub template_id: Uuid,
    pub name: String,
    pub owner_pk: Pk,
    pub layer: Layer,
}

/// Lets one computer of the room pass the screen of the teacher on (6.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GrantDoc {
    #[ts(type = "string")]
    pub demo_id: Uuid,
    #[ts(type = "string")]
    pub room_id: Uuid,
    pub distributor_pk: Pk,
    #[ts(type = "number")]
    pub not_after_ms: i64,
}

/// List of revoked permits (D.8), signed by the organization key only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RevocationsDoc {
    #[ts(type = "number")]
    pub serial: u64,
    #[ts(type = "number")]
    pub issued_ms: i64,
    #[ts(type = "Array<string>")]
    pub revoked: Vec<Uuid>,
}

/// Students of the organization (F.7), signed by an administrator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterDoc {
    pub serial: u64,
    pub issued_ms: i64,
    pub students: Vec<RosterStudent>,
    /// Class, then computer, then the student who sits there.
    pub seats: BTreeMap<String, BTreeMap<Pk, Uuid>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterStudent {
    pub id: Uuid,
    pub name: String,
    pub class: String,
    pub pin: Option<RosterPin>,
}

/// Salt and Argon2id hash of a PIN, hex (B.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterPin {
    pub salt: String,
    pub hash: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SerialError {
    /// Not greater than the stored serial.
    #[error("conflict")]
    Conflict,
    #[error("serial is out of range")]
    Range,
    #[error("serial_jump")]
    Jump,
}

/// Rule 1 of D.8 for policies and rosters. `by_org`: signed by the organization key itself.
pub fn check_serial(
    serial: u64,
    stored: Option<u64>,
    by_org: bool,
) -> std::result::Result<(), SerialError> {
    if !(1..=SERIAL_MAX).contains(&serial) {
        return Err(SerialError::Range);
    }
    if stored.is_some_and(|stored| serial <= stored) {
        return Err(SerialError::Conflict);
    }
    let limit = stored.map_or(SERIAL_FIRST_MAX, |s| s.saturating_add(SERIAL_JUMP_MAX));
    if !by_org && serial > limit {
        return Err(SerialError::Jump);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn room(org: &KeyPair) -> RoomDoc {
        RoomDoc {
            org_pk: org.public(),
            org_name: "Maktab".into(),
            room_id: Uuid::new_v4(),
            room_name: "1-xona".into(),
            relay_url: None,
            created_ms: 1,
            issued_ms: 0,
            recovery_pk: None,
        }
    }

    #[test]
    fn another_key_of_the_organization() {
        let [old, new, recovery, thief] = [(); 4].map(|()| KeyPair::generate().unwrap());
        let mut before = room(&old);
        let after = RoomDoc {
            org_pk: new.public(),
            ..before.clone()
        };
        let sign = |room: &RoomDoc, key: &KeyPair, chain| {
            sign_doc(DocKind::Room, room, key, chain).unwrap()
        };
        let transfer = sign_transfer(&old, &new.public(), &recovery).unwrap();
        let good = sign(&after, &new, Some(transfer.clone()));
        // No recovery key was made in time.
        assert!(good.moved_room(&before).is_err());
        before.recovery_pk = Some(recovery.public());
        assert_eq!(good.moved_room(&before).unwrap(), after);

        assert!(sign(&after, &new, None).moved_room(&before).is_err());
        // The thief has the old key, but not the recovery key.
        let own = sign_transfer(&old, &new.public(), &thief).unwrap();
        assert!(sign(&after, &new, Some(own)).moved_room(&before).is_err());
        // Only the recovery key.
        let own = sign_transfer(&thief, &new.public(), &recovery).unwrap();
        assert!(sign(&after, &new, Some(own)).moved_room(&before).is_err());
        // The transfer names another new key.
        let stolen = RoomDoc {
            org_pk: thief.public(),
            ..after.clone()
        };
        let stolen = sign(&stolen, &thief, Some(transfer.clone()));
        assert!(stolen.moved_room(&before).is_err());
        let other = sign(&room(&new), &new, Some(transfer));
        assert!(other.moved_room(&before).is_err());

        assert!(before.keeps_recovery(&after) && !after.keeps_recovery(&before));
    }

    #[test]
    fn serial_rules() {
        use SerialError::{Conflict, Jump, Range};
        let first = SERIAL_FIRST_MAX;
        for (serial, stored, by_org, expected) in [
            (1, None, true, Ok(())),
            (0, None, true, Err(Range)),
            (SERIAL_MAX, None, true, Ok(())),
            (SERIAL_MAX + 1, None, true, Err(Range)),
            (6, Some(5), true, Ok(())),
            (5, Some(5), true, Err(Conflict)),
            (4, Some(5), false, Err(Conflict)),
            (5000, Some(5), true, Ok(())),
            (1005, Some(5), false, Ok(())),
            (1006, Some(5), false, Err(Jump)),
            (first, None, false, Ok(())),
            (first + 1, None, false, Err(Jump)),
        ] {
            let got = check_serial(serial, stored, by_org);
            assert_eq!(got, expected, "{serial} after {stored:?}");
        }
    }

    #[test]
    fn sign_and_verify() {
        let org = KeyPair::generate().unwrap();
        let payload = room(&org);
        let doc = sign_doc(DocKind::Room, &payload, &org, None).unwrap();
        let doc: SignedDoc = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert!(doc.verify_sig());
        assert_eq!(doc.verified_room().unwrap(), payload);
    }

    #[test]
    fn changed_payload_byte_breaks_signature() {
        let org = KeyPair::generate().unwrap();
        let mut doc = sign_doc(DocKind::Room, &room(&org), &org, None).unwrap();
        let mut bytes = doc.payload_bytes().unwrap();
        bytes[20] ^= 1;
        doc.payload_b64 = STANDARD.encode(bytes);
        assert!(!doc.verify_sig());
    }

    #[test]
    fn kind_is_part_of_the_signature() {
        let org = KeyPair::generate().unwrap();
        let mut doc = sign_doc(DocKind::Room, &room(&org), &org, None).unwrap();
        doc.kind = DocKind::Membership;
        assert!(!doc.verify_sig());
    }

    #[test]
    fn version_two_is_rejected() {
        let org = KeyPair::generate().unwrap();
        let mut doc = sign_doc(DocKind::Room, &room(&org), &org, None).unwrap();
        doc.v = 2;
        assert!(!doc.verify_sig());
        assert!(doc.payload::<RoomDoc>().is_err());
    }

    #[test]
    fn unknown_payload_fields_are_ignored() {
        let org = KeyPair::generate().unwrap();
        let mut value = serde_json::to_value(room(&org)).unwrap();
        value["future"] = json!({"a": 1});
        value.as_object_mut().unwrap().remove("relay_url");
        let doc = sign_doc(DocKind::Room, &value, &org, None).unwrap();
        assert_eq!(doc.verified_room().unwrap().room_name, "1-xona");
    }

    #[test]
    fn room_signed_by_another_key_is_rejected() {
        let org = KeyPair::generate().unwrap();
        let other = KeyPair::generate().unwrap();
        let doc = sign_doc(DocKind::Room, &room(&org), &other, None).unwrap();
        assert!(doc.verify_sig());
        assert!(doc.verified_room().is_err());
    }
}
