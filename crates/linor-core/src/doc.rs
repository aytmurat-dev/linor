//! Signed documents (D.2) and their payloads (D.3).

use crate::consts::DOC_CONTEXT;
use crate::crypto::{verify, KeyPair, Pk};
use crate::error::{Error, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PermitDoc {
    #[ts(type = "string")]
    pub serial: Uuid,
    pub holder_pk: Pk,
    pub holder_name: String,
    pub roles: Vec<Role>,
    /// Room ids, or `["*"]` for every room.
    pub rooms: Vec<String>,
    #[ts(type = "number")]
    pub not_before_ms: i64,
    #[ts(type = "number")]
    pub not_after_ms: i64,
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
