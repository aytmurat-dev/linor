//! The profile of a frozen computer: automatic updates are off (3.5.6).

use serde::{Deserialize, Serialize};

/// Start type of a service that never starts.
const DISABLED: u32 = 4;
const NO_AUTO_UPDATE: u32 = 1;
const STORE_OFF: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub path: String,
    pub name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Service {
    pub name: String,
    pub start: u32,
    pub delayed: bool,
}

/// State of the updaters: the current one, or the one before the first change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Updaters {
    pub windows: Option<u32>,
    pub store: Option<u32>,
    pub tasks: Vec<Task>,
    pub services: Vec<Service>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePolicy {
    Windows,
    Store,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// `None` deletes the value.
    Policy(UpdatePolicy, Option<u32>),
    Task {
        path: String,
        name: String,
        enabled: bool,
    },
    Service {
        name: String,
        start: u32,
        delayed: bool,
    },
}

impl Updaters {
    /// Adds what is not recorded yet; recorded entries stay as they are.
    pub fn record(before: Option<Self>, now: &Self) -> Self {
        let Some(mut before) = before else {
            return now.clone();
        };
        for task in &now.tasks {
            let same = |t: &Task| (&t.path, &t.name) == (&task.path, &task.name);
            if !before.tasks.iter().any(same) {
                before.tasks.push(task.clone());
            }
        }
        for service in &now.services {
            if !before.services.iter().any(|s| s.name == service.name) {
                before.services.push(service.clone());
            }
        }
        before
    }

    /// Changes that turn the updates off.
    pub fn turn_off(&self) -> Vec<Change> {
        let mut changes = Vec::new();
        for (policy, value, wanted) in [
            (UpdatePolicy::Windows, self.windows, NO_AUTO_UPDATE),
            (UpdatePolicy::Store, self.store, STORE_OFF),
        ] {
            if value != Some(wanted) {
                changes.push(Change::Policy(policy, Some(wanted)));
            }
        }
        let tasks = self.tasks.iter().filter(|t| t.enabled);
        changes.extend(tasks.map(|t| Change::Task {
            path: t.path.clone(),
            name: t.name.clone(),
            enabled: false,
        }));
        let services = self.services.iter().filter(|s| s.start != DISABLED);
        changes.extend(services.map(|s| Change::Service {
            name: s.name.clone(),
            start: DISABLED,
            delayed: false,
        }));
        changes
    }

    /// Changes that let Windows update itself in the maintenance session.
    pub fn allow_windows(&self) -> Vec<Change> {
        let set = [
            (UpdatePolicy::Windows, self.windows),
            (UpdatePolicy::Store, self.store),
        ];
        set.into_iter()
            .filter(|(_, value)| value.is_some())
            .map(|(policy, _)| Change::Policy(policy, None))
            .collect()
    }

    /// Changes that lead from this state back to `before`. What does not exist any more is
    /// left out.
    pub fn restore(&self, before: &Self) -> Vec<Change> {
        let mut changes = Vec::new();
        for (policy, now, old) in [
            (UpdatePolicy::Windows, self.windows, before.windows),
            (UpdatePolicy::Store, self.store, before.store),
        ] {
            if now != old {
                changes.push(Change::Policy(policy, old));
            }
        }
        for old in &before.tasks {
            let now = self.tasks.iter();
            let mut same = now.filter(|t| (&t.path, &t.name) == (&old.path, &old.name));
            if same.any(|t| t.enabled != old.enabled) {
                changes.push(Change::Task {
                    path: old.path.clone(),
                    name: old.name.clone(),
                    enabled: old.enabled,
                });
            }
        }
        for old in &before.services {
            let mut same = self.services.iter().filter(|s| s.name == old.name);
            if same.any(|s| (s.start, s.delayed) != (old.start, old.delayed)) {
                changes.push(Change::Service {
                    name: old.name.clone(),
                    start: old.start,
                    delayed: old.delayed,
                });
            }
        }
        changes
    }

    /// The state after a change; for tests with a simulated computer.
    pub fn apply(&mut self, change: &Change) {
        match change {
            Change::Policy(UpdatePolicy::Windows, value) => self.windows = *value,
            Change::Policy(UpdatePolicy::Store, value) => self.store = *value,
            Change::Task {
                path,
                name,
                enabled,
            } => {
                let mut tasks = self.tasks.iter_mut();
                if let Some(t) = tasks.find(|t| (&t.path, &t.name) == (path, name)) {
                    t.enabled = *enabled;
                }
            }
            Change::Service {
                name,
                start,
                delayed,
            } => {
                if let Some(s) = self.services.iter_mut().find(|s| s.name == *name) {
                    (s.start, s.delayed) = (*start, *delayed);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(name: &str, enabled: bool) -> Task {
        Task {
            path: "\\".into(),
            name: name.into(),
            enabled,
        }
    }

    fn service(name: &str, start: u32, delayed: bool) -> Service {
        Service {
            name: name.into(),
            start,
            delayed,
        }
    }

    #[test]
    fn off_and_back() {
        let first = Updaters {
            windows: None,
            store: Some(4),
            tasks: vec![task("GoogleUpdateA", true), task("GoogleUpdateB", false)],
            services: vec![
                service("gupdate", 2, true),
                service("edgeupdatem", 3, false),
            ],
        };
        let mut pc = first.clone();
        let mut saved = Updaters::record(None, &pc);
        let changes = pc.turn_off();
        assert_eq!(changes.len(), 5);
        changes.iter().for_each(|c| pc.apply(c));
        assert!(pc.turn_off().is_empty());

        // A browser installed later is added; the old records stay.
        pc.tasks.push(task("MicrosoftEdgeUpdateX", true));
        saved = Updaters::record(Some(saved), &pc);
        assert_eq!(saved.tasks.len(), 3);
        assert!(saved.tasks[0].enabled && saved.windows.is_none());
        pc.turn_off().iter().for_each(|c| pc.apply(c));

        // The maintenance session changes only the two values.
        let allowed = pc.allow_windows();
        assert_eq!(allowed.len(), 2);
        allowed.iter().for_each(|c| pc.apply(c));
        assert_eq!((pc.windows, pc.store), (None, None));
        assert!(pc.allow_windows().is_empty());

        pc.turn_off().iter().for_each(|c| pc.apply(c));
        pc.services.retain(|s| s.name != "gupdate");
        pc.restore(&saved).iter().for_each(|c| pc.apply(c));
        assert_eq!((pc.windows, pc.store), (None, Some(4)));
        assert_eq!(pc.tasks[..2], first.tasks[..]);
        assert!(pc.tasks[2].enabled);
        assert_eq!(pc.services, first.services[1..]);
        assert!(pc.restore(&saved).is_empty());
    }
}
