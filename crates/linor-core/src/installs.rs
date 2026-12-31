//! An installer that a student has chosen, and the answer of the administrator (Phase 12).

use crate::consts::INSTALL_REASON_MAX;
use crate::crypto::{sha256_hex, Pk};
use crate::doc::{DocKind, SignedDoc};
use crate::soft::{
    is_recent, signed_by_org, valid_args, valid_sha256, InstallerExt, InstallerKind, OrderError,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum InstallAnswer {
    Allow,
    Refuse {
        /// For the student; may be empty.
        reason: String,
    },
    /// The student has to type a code; `sha256` is its `code_hash`.
    Code {
        sha256: String,
    },
}

/// Signed by the organization key itself, like an order: it starts a program as SYSTEM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallGrant {
    pub request_id: Uuid,
    pub agent_pk: Pk,
    /// Of the installer.
    pub sha256: String,
    pub issued_ms: i64,
    pub args: String,
    pub answer: InstallAnswer,
}

/// A code opens only the request that it was made for.
pub fn code_hash(request_id: Uuid, code: &str) -> String {
    sha256_hex(format!("{request_id}:{code}").as_bytes())
}

/// Checks an answer. The caller still has to look whether the request is there.
pub fn check_grant(
    doc: &SignedDoc,
    org_pk: &Pk,
    agent_pk: &Pk,
    now_ms: i64,
) -> Result<InstallGrant, OrderError> {
    signed_by_org(doc, DocKind::InstallGrant, org_pk)?;
    let grant: InstallGrant = doc.payload().map_err(|_| OrderError::BadDoc)?;
    let answer = match &grant.answer {
        InstallAnswer::Allow => true,
        InstallAnswer::Refuse { reason } => {
            reason.chars().count() <= INSTALL_REASON_MAX && !reason.chars().any(char::is_control)
        }
        InstallAnswer::Code { sha256 } => valid_sha256(sha256),
    };
    if !answer || !valid_args(&grant.args) {
        return Err(OrderError::BadDoc);
    }
    if grant.agent_pk != *agent_pk {
        return Err(OrderError::OtherComputer);
    }
    if !is_recent(grant.issued_ms, now_ms) {
        return Err(OrderError::Clock);
    }
    Ok(grant)
}

/// What the file of an installer says about itself.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileInfo {
    /// `None`: nobody has signed the file or the signature is wrong.
    pub signer: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub publisher: Option<String>,
}

/// Reply of `installs.get`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallsData {
    pub request: Option<InstallRequest>,
}

/// The request that waits on a computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallRequest {
    pub request_id: Uuid,
    /// Name of the file.
    pub file: String,
    pub size: u64,
    pub sha256: String,
    pub ext: InstallerExt,
    pub kind: InstallerKind,
    #[serde(flatten)]
    pub info: FileInfo,
    pub student: Option<String>,
    /// Seconds until it is forgotten.
    pub left_s: u32,
    /// A code was given out and still works.
    pub code: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum InstallStep {
    /// For the administrator.
    Waiting,
    /// There is a code; `left_s` is its time and `tries` what is left of the attempts.
    Code,
    Installing,
    Done,
    /// Done, but Windows has to be restarted.
    Reboot,
    /// `text`: one of the `FAIL_` codes.
    Failed,
    /// `text`: the words of the administrator; `left_s`: until the next request.
    Refused,
    /// Nobody has answered.
    Expired,
    /// Too many wrong codes; `left_s` as after a refusal.
    Tries,
    /// Taken back.
    Cancelled,
}

/// For the window of the student.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct InstallState {
    pub step: InstallStep,
    pub file: String,
    #[ts(type = "number")]
    pub size: u64,
    pub left_s: u32,
    pub tries: u32,
    pub text: String,
    /// Exit code of a failed installer.
    pub exit: Option<i32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consts::PERMIT_SKEW_MS;
    use crate::crypto::KeyPair;
    use crate::doc::sign_doc;
    use crate::time::now_ms;

    #[test]
    fn answers_are_checked() {
        let org = KeyPair::generate().unwrap();
        let pc = KeyPair::generate().unwrap().public();
        let now = now_ms();
        let good = InstallGrant {
            request_id: Uuid::new_v4(),
            agent_pk: pc.clone(),
            sha256: sha256_hex(b"a"),
            issued_ms: now,
            args: "/S".into(),
            answer: InstallAnswer::Allow,
        };
        let check = |grant: &InstallGrant, kind, key: &KeyPair| {
            let doc = sign_doc(kind, grant, key, None).unwrap();
            check_grant(&doc, &org.public(), &pc, now).map(|_| ())
        };
        let kind = DocKind::InstallGrant;
        assert_eq!(check(&good, kind, &org), Ok(()));
        assert_eq!(
            check(&good, DocKind::SoftJob, &org),
            Err(OrderError::NotOrg)
        );
        let stranger = KeyPair::generate().unwrap();
        assert_eq!(check(&good, kind, &stranger), Err(OrderError::NotOrg));
        let with = |change: fn(&mut InstallGrant)| {
            let mut grant = good.clone();
            change(&mut grant);
            check(&grant, kind, &org)
        };
        assert_eq!(with(|g| g.args = "a\nb".into()), Err(OrderError::BadDoc));
        assert_eq!(
            with(|g| {
                g.answer = InstallAnswer::Refuse {
                    reason: "x".repeat(INSTALL_REASON_MAX + 1),
                }
            }),
            Err(OrderError::BadDoc)
        );
        assert_eq!(
            with(|g| g.answer = InstallAnswer::Code { sha256: "1".into() }),
            Err(OrderError::BadDoc)
        );
        assert_eq!(
            with(|g| g.issued_ms -= PERMIT_SKEW_MS + 1),
            Err(OrderError::Clock)
        );
        assert_eq!(
            with(|g| g.agent_pk = KeyPair::generate().unwrap().public()),
            Err(OrderError::OtherComputer)
        );
    }

    #[test]
    fn a_code_belongs_to_one_request() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        assert_ne!(code_hash(a, "ABCD2345"), code_hash(b, "ABCD2345"));
        assert_ne!(code_hash(a, "ABCD2345"), code_hash(a, "ABCD2346"));
    }
}
