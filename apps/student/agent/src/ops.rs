//! Command table (E.5) and the checks made before a handler runs (1.4.4).

use linor_core::consts::{ALPN_ADMIN, ALPN_PEER, ALPN_SESSION};
use linor_core::doc::Role;
use linor_core::proto::{AgentState, ErrCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    Lan,
    Net,
}

pub struct Op {
    pub alpn: &'static [u8],
    pub op: &'static str,
    /// `None`: any role.
    pub role: Option<Role>,
    /// The caller must own the running lesson.
    pub owner: bool,
    /// Allowed over the internet endpoint.
    pub net: bool,
    pub min_state: AgentState,
}

const fn session(op: &'static str, owner: bool, min_state: AgentState) -> Op {
    Op {
        alpn: ALPN_SESSION,
        op,
        role: Some(Role::Teacher),
        owner,
        net: true,
        min_state,
    }
}

const fn admin(op: &'static str, min_state: AgentState) -> Op {
    Op {
        alpn: ALPN_ADMIN,
        op,
        role: Some(Role::Admin),
        owner: false,
        net: false,
        min_state,
    }
}

/// Sent by the distributor in the name of the lesson's owner (6.6.2).
const fn peer(op: &'static str) -> Op {
    Op {
        alpn: ALPN_PEER,
        net: false,
        ..session(op, true, AgentState::Active)
    }
}

const fn lan(op: Op) -> Op {
    Op { net: false, ..op }
}

/// Any application may carry the list: only its signature matters (D.8). It comes before the
/// approval, so that a revoked administrator cannot approve a new computer. Over the internet
/// too: it is the way to cut off a stolen application (H01-05).
const fn revocations(op: &'static str) -> Op {
    Op {
        role: None,
        ..session(op, false, AgentState::Pending)
    }
}

/// Checked by their own signatures: the application of a teacher brings them also while the
/// administration section is closed.
const fn delivery(op: &'static str) -> Op {
    lan(session(op, false, AgentState::Active))
}

pub static OPS: &[Op] = &[
    Op {
        role: None,
        ..session("hello", false, AgentState::Pending)
    },
    session("status.get", false, AgentState::Pending),
    session("lesson.claim", false, AgentState::Active),
    session("lesson.renew", true, AgentState::Active),
    session("lesson.release", true, AgentState::Active),
    session("lock.set", true, AgentState::Active),
    session("msg.show", true, AgentState::Active),
    session("power", true, AgentState::Active),
    session("events.sub", false, AgentState::Active),
    session("guard.lesson.apply", true, AgentState::Active),
    session("guard.lesson.clear", true, AgentState::Active),
    session("guard.now", false, AgentState::Active),
    lan(session("template.put", false, AgentState::Active)),
    session("template.list", false, AgentState::Active),
    lan(session("template.delete", false, AgentState::Active)),
    session("log.pull", false, AgentState::Active),
    session("screen.thumb", true, AgentState::Active),
    session("screen.view", true, AgentState::Active),
    session("demo.start", true, AgentState::Active),
    session("demo.stop", true, AgentState::Active),
    session("demo.frames", true, AgentState::Active),
    session("audio.start", true, AgentState::Active),
    session("audio.stop", true, AgentState::Active),
    session("audio.frames", true, AgentState::Active),
    session("relay.start", true, AgentState::Active),
    session("relay.stop", true, AgentState::Active),
    session("student.assign", true, AgentState::Active),
    session("student.logout", true, AgentState::Active),
    session("site.open", true, AgentState::Active),
    session("app.run", true, AgentState::Active),
    session("app.close", true, AgentState::Active),
    session("sound.mute", true, AgentState::Active),
    session("poll.start", true, AgentState::Active),
    session("poll.stop", true, AgentState::Active),
    session("input.start", true, AgentState::Active),
    session("input.stop", true, AgentState::Active),
    session("input.events", true, AgentState::Active),
    lan(session("files.push", true, AgentState::Active)),
    lan(session("files.collect", true, AgentState::Active)),
    // The only lasting setting that a teacher may change (B.1).
    lan(session("wallpaper.set", true, AgentState::Active)),
    lan(session("wallpaper.get", false, AgentState::Active)),
    peer("hello"),
    peer("demo.start"),
    peer("demo.stop"),
    peer("demo.frames"),
    revocations("revocations.get"),
    revocations("revocations.put"),
    delivery("policy.put"),
    // A teacher needs both to know what is allowed and who sits where.
    session("policy.get", false, AgentState::Active),
    session("roster.get", false, AgentState::Active),
    delivery("room.put"),
    // The recovery key has signed it.
    lan(session("org.transfer", false, AgentState::Pending)),
    delivery("roster.put"),
    delivery("lists.put"),
    delivery("update.put"),
    admin("hello", AgentState::Pending),
    admin("membership.put", AgentState::Pending),
    admin("agent.rename", AgentState::Active),
    admin("policy.put", AgentState::Active),
    admin("policy.get", AgentState::Active),
    admin("room.put", AgentState::Active),
    admin("update.put", AgentState::Active),
    admin("lists.put", AgentState::Active),
    // Also of a computer that waits for its approval: something may be wrong with it.
    admin("diag.get", AgentState::Pending),
    admin("freeze.get", AgentState::Active),
    admin("freeze.set", AgentState::Active),
    admin("roster.put", AgentState::Active),
    admin("agent.unpair", AgentState::Active),
    admin("soft.list", AgentState::Active),
    admin("soft.put", AgentState::Active),
    // Only an order signed by the organization key itself does anything.
    admin("soft.run", AgentState::Active),
    admin("soft.jobs", AgentState::Active),
    admin("soft.cancel", AgentState::Active),
    admin("installs.get", AgentState::Active),
    // Signed like the orders.
    admin("installs.answer", AgentState::Active),
];

/// Caller data needed for the checks.
pub struct Caller<'a> {
    pub alpn: &'a [u8],
    pub roles: &'a [Role],
    pub via: Via,
}

/// Over the internet these tell about the students only to the owner of the lesson, not to
/// every permit of the room (V05S-11).
pub fn owner_only(op: &Op, via: Via) -> bool {
    op.owner || (via == Via::Net && matches!(op.op, "log.pull" | "guard.now"))
}

pub type OpError = (ErrCode, &'static str);

/// Checks 1–4 of 1.4.4. Ownership and arguments are checked by the dispatcher.
pub fn authorize(caller: &Caller, op: &str, state: AgentState) -> Result<&'static Op, OpError> {
    let entry = OPS
        .iter()
        .find(|o| o.alpn == caller.alpn && o.op == op)
        .ok_or((ErrCode::Unsupported, "unknown command"))?;
    if state < entry.min_state {
        return Err((ErrCode::NotPaired, "the computer is not approved yet"));
    }
    if entry.role.is_some_and(|r| !caller.roles.contains(&r)) {
        return Err((ErrCode::Forbidden, "role is not sufficient"));
    }
    if !entry.net && caller.via == Via::Net {
        return Err((ErrCode::LanOnly, "allowed only on the local network"));
    }
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(alpn: &[u8], roles: &[Role], via: Via, op: &str, state: AgentState) -> ErrCode {
        match authorize(&Caller { alpn, roles, via }, op, state) {
            Ok(_) => panic!("{op} must be rejected"),
            Err((code, _)) => code,
        }
    }

    #[test]
    fn checks_in_order() {
        use AgentState::{Active, Pending};
        let teacher = [Role::Teacher];
        let bad = check(ALPN_SESSION, &teacher, Via::Lan, "membership.put", Active);
        assert_eq!(bad, ErrCode::Unsupported);
        // Not paired is reported before the missing role.
        let bad = check(ALPN_SESSION, &[], Via::Lan, "lock.set", Pending);
        assert_eq!(bad, ErrCode::NotPaired);
        let bad = check(ALPN_SESSION, &[Role::Admin], Via::Lan, "lock.set", Active);
        assert_eq!(bad, ErrCode::Forbidden);
        let bad = check(ALPN_ADMIN, &[Role::Admin], Via::Net, "agent.rename", Active);
        assert_eq!(bad, ErrCode::LanOnly);
        for op in [
            "soft.list",
            "soft.put",
            "soft.run",
            "soft.jobs",
            "soft.cancel",
            "installs.get",
            "installs.answer",
        ] {
            let bad = check(ALPN_ADMIN, &teacher, Via::Lan, op, Active);
            assert_eq!(bad, ErrCode::Forbidden, "{op}");
            let bad = check(ALPN_ADMIN, &[Role::Admin], Via::Net, op, Active);
            assert_eq!(bad, ErrCode::LanOnly, "{op}");
            let bad = check(ALPN_SESSION, &teacher, Via::Lan, op, Active);
            assert_eq!(bad, ErrCode::Unsupported, "{op}");
        }
        let caller = Caller {
            alpn: ALPN_SESSION,
            roles: &teacher,
            via: Via::Net,
        };
        assert!(authorize(&caller, "lock.set", Active).unwrap().owner);
    }
}
