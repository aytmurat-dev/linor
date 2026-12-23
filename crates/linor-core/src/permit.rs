//! Permit verification (D.4) and signer authority checks (D.3).

use crate::consts::{BUILD_TIME_MS, PERMIT_SKEW_MS};
use crate::crypto::Pk;
use crate::doc::{DocKind, GrantDoc, PermitDoc, Role, SignedDoc};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PermitError {
    #[error("bad_kind")]
    BadKind,
    #[error("wrong_signer")]
    WrongSigner,
    #[error("bad_signature")]
    BadSignature,
    #[error("holder_mismatch")]
    HolderMismatch,
    #[error("revoked")]
    Revoked,
    #[error("room_denied")]
    RoomDenied,
    #[error("expired")]
    Expired,
}

impl PermitError {
    pub fn code(self) -> &'static str {
        match self {
            Self::BadKind => "bad_kind",
            Self::WrongSigner => "wrong_signer",
            Self::BadSignature => "bad_signature",
            Self::HolderMismatch => "holder_mismatch",
            Self::Revoked => "revoked",
            Self::RoomDenied => "room_denied",
            Self::Expired => "expired",
        }
    }
}

struct PermitCheck<'a> {
    org_pk: &'a Pk,
    holder_pk: &'a Pk,
    /// `None` skips the room step (authority of a document signer, D.3).
    room_id: Option<Uuid>,
    now_ms: i64,
    revoked: &'a [Uuid],
    build_time_ms: i64,
}

impl PermitCheck<'_> {
    fn run(&self, doc: &SignedDoc) -> Result<PermitDoc, PermitError> {
        if doc.kind != DocKind::Permit {
            return Err(PermitError::BadKind);
        }
        if doc.signer != *self.org_pk {
            return Err(PermitError::WrongSigner);
        }
        if !doc.verify_sig() {
            return Err(PermitError::BadSignature);
        }
        // Correctly signed by the organization but not shaped like a permit.
        let permit: PermitDoc = doc.payload().map_err(|_| PermitError::BadKind)?;
        if permit.holder_pk != *self.holder_pk {
            return Err(PermitError::HolderMismatch);
        }
        if self.revoked.contains(&permit.serial) {
            return Err(PermitError::Revoked);
        }
        if let Some(room_id) = self.room_id {
            let id = room_id.to_string();
            if !permit.rooms.iter().any(|r| r == "*" || *r == id) {
                return Err(PermitError::RoomDenied);
            }
        }
        self.check_time(&permit)?;
        Ok(permit)
    }

    fn check_time(&self, permit: &PermitDoc) -> Result<(), PermitError> {
        if self.now_ms < self.build_time_ms {
            // The clock is certainly wrong (for example a dead BIOS battery).
            tracing::warn!(now_ms = self.now_ms, "clock_invalid");
            if self.build_time_ms.saturating_sub(PERMIT_SKEW_MS) > permit.not_after_ms {
                return Err(PermitError::Expired);
            }
            return Ok(());
        }
        let started = self.now_ms.saturating_add(PERMIT_SKEW_MS) >= permit.not_before_ms;
        let ended = self.now_ms.saturating_sub(PERMIT_SKEW_MS) > permit.not_after_ms;
        if !started || ended {
            return Err(PermitError::Expired);
        }
        Ok(())
    }
}

/// Checks a permit presented by `peer_pk` for `room_id`, in the order of D.4.
pub fn verify_permit(
    doc: &SignedDoc,
    org_pk: &Pk,
    peer_pk: &Pk,
    room_id: Uuid,
    now_ms: i64,
    revoked: &[Uuid],
) -> Result<PermitDoc, PermitError> {
    PermitCheck {
        org_pk,
        holder_pk: peer_pk,
        room_id: Some(room_id),
        now_ms,
        revoked,
        build_time_ms: BUILD_TIME_MS,
    }
    .run(doc)
}

fn check_chain(
    doc: &SignedDoc,
    role: Role,
    org_pk: &Pk,
    now_ms: i64,
    revoked: &[Uuid],
    build_time_ms: i64,
) -> Result<(), PermitError> {
    if !doc.verify_sig() {
        return Err(PermitError::BadSignature);
    }
    let permit_doc = doc.chain.first().ok_or(PermitError::WrongSigner)?;
    let permit = PermitCheck {
        org_pk,
        holder_pk: &doc.signer,
        room_id: None,
        now_ms,
        revoked,
        build_time_ms,
    }
    .run(permit_doc)?;
    if permit.roles.contains(&role) {
        Ok(())
    } else {
        Err(PermitError::WrongSigner)
    }
}

/// What a distributor must prove to another computer of the room.
pub struct GrantCheck<'a> {
    pub org_pk: &'a Pk,
    /// Owner of the running lesson.
    pub owner_pk: Option<&'a Pk>,
    /// Key of the connection.
    pub peer_pk: &'a Pk,
    pub room_id: Uuid,
    pub now_ms: i64,
    pub revoked: &'a [Uuid],
}

impl GrantCheck<'_> {
    /// The conditions of 6.6.1 in their order. Also returns the serial of the permit.
    pub fn run(&self, doc: &SignedDoc) -> Result<(GrantDoc, Uuid), &'static str> {
        if doc.kind != DocKind::Grant {
            return Err("bad_kind");
        }
        check_teacher_signed(doc, self.org_pk, self.now_ms, self.revoked).map_err(|e| e.code())?;
        if Some(&doc.signer) != self.owner_pk {
            return Err("not_owner");
        }
        let grant: GrantDoc = doc.payload().map_err(|_| "bad_kind")?;
        if grant.distributor_pk != *self.peer_pk {
            return Err("holder_mismatch");
        }
        if grant.room_id != self.room_id {
            return Err("room_denied");
        }
        if grant.not_after_ms <= self.now_ms {
            return Err("expired");
        }
        let permit = doc.chain.first().map(SignedDoc::payload::<PermitDoc>);
        let permit = permit.and_then(Result::ok).ok_or("wrong_signer")?;
        Ok((grant, permit.serial))
    }
}

/// The document is signed by the organization key or by an admin with a valid permit.
pub fn check_admin_signed(
    doc: &SignedDoc,
    org_pk: &Pk,
    now_ms: i64,
    revoked: &[Uuid],
) -> Result<(), PermitError> {
    if doc.signer == *org_pk {
        return if doc.verify_sig() {
            Ok(())
        } else {
            Err(PermitError::BadSignature)
        };
    }
    check_chain(doc, Role::Admin, org_pk, now_ms, revoked, BUILD_TIME_MS)
}

/// The same check for a document that was accepted earlier and is read back from disk: the
/// permit must have been valid at `issued_ms`. The clock and a newer build do not matter.
pub fn check_stored_admin_signed(
    doc: &SignedDoc,
    org_pk: &Pk,
    issued_ms: i64,
) -> Result<(), PermitError> {
    if doc.signer == *org_pk {
        return check_admin_signed(doc, org_pk, issued_ms, &[]);
    }
    check_chain(doc, Role::Admin, org_pk, issued_ms, &[], i64::MIN)
}

/// The document is signed by a teacher whose valid permit is in the chain.
pub fn check_teacher_signed(
    doc: &SignedDoc,
    org_pk: &Pk,
    now_ms: i64,
    revoked: &[Uuid],
) -> Result<(), PermitError> {
    check_chain(doc, Role::Teacher, org_pk, now_ms, revoked, BUILD_TIME_MS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::KeyPair;
    use crate::doc::{sign_doc, MembershipDoc};

    const DAY: i64 = 86_400_000;

    struct Fx {
        org: KeyPair,
        holder: KeyPair,
        room: Uuid,
        permit: PermitDoc,
        now: i64,
    }

    fn fx() -> Fx {
        let holder = KeyPair::generate().unwrap();
        let room = Uuid::new_v4();
        let now = BUILD_TIME_MS + 10 * DAY;
        Fx {
            org: KeyPair::generate().unwrap(),
            permit: PermitDoc {
                serial: Uuid::new_v4(),
                holder_pk: holder.public(),
                holder_name: "Ustoz".into(),
                roles: vec![Role::Teacher],
                rooms: vec![room.to_string()],
                not_before_ms: now - DAY,
                not_after_ms: now + DAY,
            },
            holder,
            room,
            now,
        }
    }

    impl Fx {
        fn doc(&self) -> SignedDoc {
            sign_doc(DocKind::Permit, &self.permit, &self.org, None).unwrap()
        }

        fn check(&self, doc: &SignedDoc, now: i64, revoked: &[Uuid]) -> Result<(), PermitError> {
            let org = self.org.public();
            verify_permit(doc, &org, &self.holder.public(), self.room, now, revoked).map(|_| ())
        }
    }

    #[test]
    fn valid_permit_passes() {
        let mut f = fx();
        assert_eq!(f.check(&f.doc(), f.now, &[]), Ok(()));
        f.permit.rooms = vec!["*".into()];
        assert_eq!(f.check(&f.doc(), f.now, &[Uuid::new_v4()]), Ok(()));
    }

    #[test]
    fn step1_kind() {
        let f = fx();
        let doc = sign_doc(DocKind::Roster, &f.permit, &f.org, None).unwrap();
        assert_eq!(f.check(&doc, f.now, &[]), Err(PermitError::BadKind));
    }

    #[test]
    fn step2_signer() {
        let f = fx();
        let other = KeyPair::generate().unwrap();
        let doc = sign_doc(DocKind::Permit, &f.permit, &other, None).unwrap();
        assert_eq!(f.check(&doc, f.now, &[]), Err(PermitError::WrongSigner));
    }

    #[test]
    fn step3_signature() {
        let f = fx();
        let mut doc = f.doc();
        doc.sig = "0".repeat(128);
        assert_eq!(f.check(&doc, f.now, &[]), Err(PermitError::BadSignature));
    }

    #[test]
    fn step4_holder() {
        let mut f = fx();
        let doc = f.doc();
        f.holder = KeyPair::generate().unwrap();
        assert_eq!(f.check(&doc, f.now, &[]), Err(PermitError::HolderMismatch));
    }

    #[test]
    fn step5_revoked() {
        let f = fx();
        let got = f.check(&f.doc(), f.now, &[f.permit.serial]);
        assert_eq!(got, Err(PermitError::Revoked));
    }

    #[test]
    fn step6_room() {
        let mut f = fx();
        f.permit.rooms = vec![Uuid::new_v4().to_string()];
        assert_eq!(f.check(&f.doc(), f.now, &[]), Err(PermitError::RoomDenied));
    }

    #[test]
    fn step7_time_with_skew() {
        let f = fx();
        let doc = f.doc();
        let end = f.permit.not_after_ms + PERMIT_SKEW_MS;
        let start = f.permit.not_before_ms - PERMIT_SKEW_MS;
        assert_eq!(f.check(&doc, end, &[]), Ok(()));
        assert_eq!(f.check(&doc, end + 1, &[]), Err(PermitError::Expired));
        assert_eq!(f.check(&doc, start, &[]), Ok(()));
        assert_eq!(f.check(&doc, start - 1, &[]), Err(PermitError::Expired));
    }

    #[test]
    fn step8_invalid_clock() {
        let mut f = fx();
        // not_before is ignored and not_after is compared with the build time.
        assert_eq!(f.check(&f.doc(), 0, &[]), Ok(()));
        f.permit.not_after_ms = BUILD_TIME_MS - PERMIT_SKEW_MS;
        assert_eq!(f.check(&f.doc(), 0, &[]), Ok(()));
        f.permit.not_after_ms -= 1;
        assert_eq!(f.check(&f.doc(), 0, &[]), Err(PermitError::Expired));
    }

    #[test]
    fn admin_and_teacher_authority() {
        let mut f = fx();
        let org = f.org.public();
        let payload = MembershipDoc {
            room_id: f.room,
            agent_pk: KeyPair::generate().unwrap().public(),
            pc_name: "PC-1".into(),
            approved_ms: f.now,
        };
        let sign = |k: &KeyPair, chain| sign_doc(DocKind::Membership, &payload, k, chain).unwrap();

        let by_org = sign(&f.org, None);
        assert_eq!(check_admin_signed(&by_org, &org, f.now, &[]), Ok(()));

        let no_chain = sign(&f.holder, None);
        assert_eq!(
            check_admin_signed(&no_chain, &org, f.now, &[]),
            Err(PermitError::WrongSigner)
        );

        let teacher = sign(&f.holder, Some(f.doc()));
        assert_eq!(check_teacher_signed(&teacher, &org, f.now, &[]), Ok(()));
        assert_eq!(
            check_admin_signed(&teacher, &org, f.now, &[]),
            Err(PermitError::WrongSigner)
        );

        f.permit.roles = vec![Role::Admin];
        let admin = sign(&f.holder, Some(f.doc()));
        assert_eq!(check_admin_signed(&admin, &org, f.now, &[]), Ok(()));
        assert_eq!(
            check_admin_signed(&admin, &org, f.now, &[f.permit.serial]),
            Err(PermitError::Revoked)
        );

        // A permit that belongs to somebody else proves nothing.
        let thief = sign(&KeyPair::generate().unwrap(), Some(f.doc()));
        assert_eq!(
            check_admin_signed(&thief, &org, f.now, &[]),
            Err(PermitError::HolderMismatch)
        );
    }
}
