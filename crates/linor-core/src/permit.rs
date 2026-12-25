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
    /// The time of the signature is outside of the signer's permit: a wrong clock there.
    #[error("clock")]
    Clock,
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
            Self::Clock => "clock",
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
        let mut permit: PermitDoc = doc.payload().map_err(|_| PermitError::BadKind)?;
        if permit.holder_pk != *self.holder_pk {
            if permit.admin_pk.as_ref() != Some(self.holder_pk) {
                return Err(PermitError::HolderMismatch);
            }
            permit.roles = vec![Role::Admin];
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

/// The end of an open connection. A clock that is certainly wrong ends nothing.
pub fn ended(not_after_ms: i64, now_ms: i64) -> bool {
    now_ms >= BUILD_TIME_MS && now_ms.saturating_sub(PERMIT_SKEW_MS) > not_after_ms
}

/// A clock that is certainly wrong cannot say that a permit has ended, but a signed document of
/// `seen_ms` can: the time is not before it.
pub fn outlived(permit: &PermitDoc, now_ms: i64, seen_ms: i64) -> bool {
    now_ms < BUILD_TIME_MS && seen_ms.saturating_sub(PERMIT_SKEW_MS) > permit.not_after_ms
}

/// Authority of the signer of a document (D.3).
pub struct SignerCheck<'a> {
    pub org_pk: &'a Pk,
    /// Room of the document; `None` when it is for the whole organization.
    pub room_id: Option<Uuid>,
    pub revoked: &'a [Uuid],
}

impl SignerCheck<'_> {
    fn chain(
        &self,
        doc: &SignedDoc,
        role: Role,
        now_ms: i64,
        build_time_ms: i64,
    ) -> Result<(), PermitError> {
        if !doc.verify_sig() {
            return Err(PermitError::BadSignature);
        }
        let permit_doc = doc.chain.first().ok_or(PermitError::WrongSigner)?;
        let permit = PermitCheck {
            org_pk: self.org_pk,
            holder_pk: &doc.signer,
            room_id: self.room_id,
            now_ms,
            revoked: self.revoked,
            build_time_ms,
        }
        .run(permit_doc)?;
        if permit.roles.contains(&role) {
            Ok(())
        } else {
            Err(PermitError::WrongSigner)
        }
    }

    fn admin(&self, doc: &SignedDoc, now_ms: i64, build_time_ms: i64) -> Result<(), PermitError> {
        if doc.signer != *self.org_pk {
            return self.chain(doc, Role::Admin, now_ms, build_time_ms);
        }
        if doc.verify_sig() {
            Ok(())
        } else {
            Err(PermitError::BadSignature)
        }
    }

    /// A new document is signed by the organization key or by an admin with a valid permit.
    /// It must also pass `stored_admin`, or it would be lost at the next start.
    pub fn new_admin(
        &self,
        doc: &SignedDoc,
        issued_ms: i64,
        now_ms: i64,
    ) -> Result<(), PermitError> {
        self.admin(doc, now_ms, BUILD_TIME_MS)?;
        self.stored_admin(doc, issued_ms).map_err(|e| match e {
            PermitError::Expired => PermitError::Clock,
            e => e,
        })
    }

    /// The same check for a document that was accepted earlier, for example one read back from
    /// disk: the permit must have been valid at `issued_ms`. The clock and a newer build do not
    /// matter.
    pub fn stored_admin(&self, doc: &SignedDoc, issued_ms: i64) -> Result<(), PermitError> {
        self.admin(doc, issued_ms, i64::MIN)
    }

    /// The document is signed by a teacher whose valid permit is in the chain.
    pub fn teacher(&self, doc: &SignedDoc, now_ms: i64) -> Result<(), PermitError> {
        self.chain(doc, Role::Teacher, now_ms, BUILD_TIME_MS)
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
        let signer = SignerCheck {
            org_pk: self.org_pk,
            room_id: Some(self.room_id),
            revoked: self.revoked,
        };
        signer.teacher(doc, self.now_ms).map_err(|e| e.code())?;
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
        // It belongs to this lesson and to one demonstration, so the clock may be as wrong as
        // for a permit.
        if grant.not_after_ms <= self.now_ms.saturating_sub(PERMIT_SKEW_MS) {
            return Err("expired");
        }
        let permit = doc.chain.first().map(SignedDoc::payload::<PermitDoc>);
        let permit = permit.and_then(Result::ok).ok_or("wrong_signer")?;
        Ok((grant, permit.serial))
    }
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
                admin_pk: None,
                rooms: vec![room.to_string()],
                net: true,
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
        let end = f.permit.not_after_ms + PERMIT_SKEW_MS;
        assert!(!outlived(&f.permit, 5, end) && outlived(&f.permit, 5, end + 1));
        assert!(!outlived(&f.permit, BUILD_TIME_MS, end + 1));
        f.permit.not_after_ms -= 1;
        assert_eq!(f.check(&f.doc(), 0, &[]), Err(PermitError::Expired));
    }

    #[test]
    fn admin_and_teacher_authority() {
        let f = fx();
        let org = f.org.public();
        let payload = MembershipDoc {
            room_id: f.room,
            agent_pk: KeyPair::generate().unwrap().public(),
            pc_name: "PC-1".into(),
            approved_ms: f.now,
        };
        let sign = |k: &KeyPair, chain| sign_doc(DocKind::Membership, &payload, k, chain).unwrap();

        let check = |revoked| SignerCheck {
            org_pk: &org,
            room_id: Some(f.room),
            revoked,
        };
        let any = check(&[]);
        let admin = |doc: &SignedDoc| any.new_admin(doc, f.now, f.now);

        assert_eq!(admin(&sign(&f.org, None)), Ok(()));
        let no_chain = sign(&f.holder, None);
        assert_eq!(admin(&no_chain), Err(PermitError::WrongSigner));

        let teacher = sign(&f.holder, Some(f.doc()));
        assert_eq!(any.teacher(&teacher, f.now), Ok(()));
        assert_eq!(admin(&teacher), Err(PermitError::WrongSigner));
        // The end of the permit does not make a teacher an administrator.
        assert_eq!(
            any.stored_admin(&teacher, f.now),
            Err(PermitError::WrongSigner)
        );

        let permit = PermitDoc {
            roles: vec![Role::Admin],
            admin_pk: None,
            rooms: vec![f.room.to_string()],
            net: true,
            ..f.permit.clone()
        };
        let permit_doc = sign_doc(DocKind::Permit, &permit, &f.org, None).unwrap();
        let deputy = sign(&f.holder, Some(permit_doc.clone()));
        assert_eq!(admin(&deputy), Ok(()));
        let revoked = [permit.serial];
        assert_eq!(
            check(&revoked).new_admin(&deputy, f.now, f.now),
            Err(PermitError::Revoked)
        );
        // Accepted earlier: the permit has ended since then.
        let late = permit.not_after_ms + 2 * PERMIT_SKEW_MS;
        assert_eq!(any.stored_admin(&deputy, f.now), Ok(()));
        assert_eq!(
            any.new_admin(&deputy, f.now, late),
            Err(PermitError::Expired)
        );
        // The clock of the signer was wrong: the document would not be read back.
        assert_eq!(any.new_admin(&deputy, late, f.now), Err(PermitError::Clock));

        // Rooms outside the permit, and the whole organization.
        let elsewhere = SignerCheck {
            room_id: Some(Uuid::new_v4()),
            ..check(&[])
        };
        assert_eq!(
            elsewhere.new_admin(&deputy, f.now, f.now),
            Err(PermitError::RoomDenied)
        );

        // A permit that belongs to somebody else proves nothing.
        let thief = sign(&KeyPair::generate().unwrap(), Some(permit_doc));
        assert_eq!(admin(&thief), Err(PermitError::HolderMismatch));
    }

    #[test]
    fn an_open_connection_ends_with_its_permit() {
        let end = BUILD_TIME_MS + 10 * DAY;
        assert!(!ended(end, end + PERMIT_SKEW_MS));
        assert!(ended(end, end + PERMIT_SKEW_MS + 1));
        // A computer whose clock went back to 1970 ends nothing.
        assert!(!ended(-1, 0));
    }
}
