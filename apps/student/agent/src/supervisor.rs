//! Which local processes must run (1.5.4). Pure logic; `win::children` carries it out.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Helper,
    Ui,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Stop(Role),
    Start(Role, u32),
}

/// State of one role.
#[derive(Debug, Clone, Copy, Default)]
pub struct RoleState {
    /// Session of the running process.
    pub running_in: Option<u32>,
    /// The program file is present.
    pub available: bool,
}

/// `session`: the active session, when a user is logged on.
pub fn decide(session: Option<u32>, helper: RoleState, ui: RoleState) -> Vec<Action> {
    let mut actions = Vec::new();
    for (role, state) in [(Role::Helper, helper), (Role::Ui, ui)] {
        if state.running_in.is_some() && state.running_in != session {
            actions.push(Action::Stop(role));
        }
        if let Some(id) = session {
            if state.running_in != session && state.available {
                actions.push(Action::Start(role, id));
            }
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::Action::{Start, Stop};
    use super::Role::{Helper, Ui};
    use super::*;

    fn state(running_in: Option<u32>) -> RoleState {
        RoleState {
            running_in,
            available: true,
        }
    }

    #[test]
    fn decisions() {
        let none = state(None);
        let one = state(Some(1));
        assert_eq!(decide(None, none, none), []);
        assert_eq!(
            decide(Some(1), none, none),
            [Start(Helper, 1), Start(Ui, 1)]
        );
        assert_eq!(decide(Some(1), one, one), []);
        // One of them was killed.
        assert_eq!(decide(Some(1), none, one), [Start(Helper, 1)]);
        // The user logged off.
        assert_eq!(decide(None, one, one), [Stop(Helper), Stop(Ui)]);
        // Another session became active.
        assert_eq!(
            decide(Some(2), one, one),
            [Stop(Helper), Start(Helper, 2), Stop(Ui), Start(Ui, 2)]
        );
        // The UI program is not installed.
        assert_eq!(decide(Some(1), one, RoleState::default()), []);
    }
}
