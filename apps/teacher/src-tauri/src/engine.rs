//! Live state of the network: computers seen, connections and the lesson.
//!
//! The mutex is held only for short moments and never across an `await`.

use crate::app::App;
use crate::db::{AgentRow, ACTIVE};
use crate::error::{AppError, Result};
use linor_core::consts::{AGENT_OFFLINE_AFTER_MS, LESSON_RENEW_MS, STATUS_POLL_MS};
use linor_core::crypto::Pk;
use linor_core::proto::{LessonState, LockSetArgs};
use linor_net::iroh::Endpoint;
use linor_net::rpc::RpcClient;
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::task::AbortHandle;
use uuid::Uuid;

/// Periods; tests shorten them.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub status: Duration,
    pub renew: Duration,
    pub retry: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            status: Duration::from_millis(STATUS_POLL_MS),
            renew: Duration::from_millis(LESSON_RENEW_MS),
            retry: Duration::from_secs(3),
        }
    }
}

/// Last discovery reply of a computer.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    pub addr: SocketAddr,
    pub at: Instant,
}

impl Seen {
    pub fn online(&self) -> bool {
        self.at.elapsed() < Duration::from_millis(AGENT_OFFLINE_AFTER_MS.unsigned_abs())
    }
}

/// What every computer of the lesson must look like (1.9.8). Later phases add fields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesiredState {
    pub locked: bool,
    pub lock_text: String,
}

impl DesiredState {
    pub fn lock_args(&self) -> LockSetArgs {
        LockSetArgs {
            on: self.locked,
            text: self.lock_text.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Lesson {
    pub lesson_id: Uuid,
    pub started_ms: i64,
    pub desired: DesiredState,
}

/// Connection to one computer of the selected room.
#[derive(Default)]
pub struct Link {
    pub task: Option<AbortHandle>,
    /// Present while connected.
    pub rpc: Option<RpcClient>,
    pub retry_at: Option<Instant>,
    /// Lesson that this computer accepted, and the time of the last renewal.
    pub claimed: Option<(Uuid, Instant)>,
    /// Lesson of another teacher.
    pub busy: Option<LessonState>,
    pub user: Option<String>,
    pub locked: bool,
    pub clock_bad: bool,
    /// Refused by the computer; stays until a `hello` succeeds.
    pub error: Option<String>,
    /// Start of the first attempt that did not reach the computer, and its error.
    pub unreachable: Option<(Instant, String)>,
    /// Held while the lock state is sent, so that the newest one always arrives last.
    pub lock_gate: Arc<tokio::sync::Mutex<()>>,
    /// Makes the connection task look at the state now.
    pub wake: Arc<Notify>,
}

impl Link {
    pub fn disconnect(&mut self) {
        if let Some(rpc) = self.rpc.take() {
            rpc.close();
        }
        self.claimed = None;
        self.busy = None;
        self.user = None;
        self.locked = false;
    }

    /// Stops everything, also a connection attempt.
    pub fn stop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.disconnect();
    }

    /// An unreachable computer that is just switched off gives no replies either. Only a
    /// reply after the failed attempt shows that it runs and cannot be reached.
    fn shown_error(&self, seen: Option<&Seen>) -> Option<String> {
        let unreachable = || {
            let (since, code) = self.unreachable.as_ref()?;
            seen.is_some_and(|s| s.at > *since).then(|| code.clone())
        };
        self.error.clone().or_else(unreachable)
    }
}

/// A computer refused the policy with this serial; it is not sent there again (2.7.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub serial: u64,
    pub code: String,
}

#[derive(Default)]
pub struct State {
    pub selected: Option<Uuid>,
    pub seen: HashMap<Pk, Seen>,
    pub links: HashMap<Pk, Link>,
    pub lesson: Option<Lesson>,
    /// Connections must be opened again when the lesson ends.
    pub reopen: bool,
    pub refused: HashMap<Pk, Refusal>,
}

impl State {
    /// Closes every connection; `manage` opens the needed ones again.
    pub fn drop_links(&mut self) {
        for link in self.links.values_mut() {
            link.stop();
        }
        self.links.clear();
        self.reopen = false;
    }
}

#[derive(Default)]
pub struct Engine {
    state: Mutex<State>,
    pub endpoint: OnceLock<Endpoint>,
    pub timing: Timing,
    /// Start and end of a lesson never overlap.
    pub lesson_gate: tokio::sync::Mutex<()>,
    /// Two publications never take the same serial.
    pub publish_gate: Mutex<()>,
}

impl Engine {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn endpoint(&self) -> Result<&Endpoint> {
        self.endpoint.get().ok_or_else(|| AppError::new("offline"))
    }

    pub fn lesson_active(&self) -> bool {
        self.state().lesson.is_some()
    }

    /// Address of a computer that answered lately.
    pub fn address(&self, pk: &Pk) -> Result<SocketAddr> {
        self.state()
            .seen
            .get(pk)
            .filter(|s| s.online())
            .map(|s| s.addr)
            .ok_or_else(|| AppError::new("offline"))
    }
}

// ---- snapshot for the pages (1.9.5) ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LessonInfo {
    pub lesson_id: Uuid,
    pub mine: bool,
    pub owner_name: Option<String>,
    /// Unknown for the lesson of another teacher.
    pub started_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[expect(clippy::struct_excessive_bools)]
pub struct PcInfo {
    pub agent_pk: Pk,
    pub pc_name: String,
    pub state: String,
    pub online: bool,
    pub connected: bool,
    pub user: Option<String>,
    pub locked: bool,
    pub agent_ver: Option<String>,
    pub busy_owner: Option<String>,
    pub clock_bad: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoomSnapshot {
    pub room_id: Uuid,
    pub lesson: Option<LessonInfo>,
    pub pcs: Vec<PcInfo>,
}

/// `PC-2` comes before `PC-10`; letter case does not matter.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let (Some(x), Some(y)) = (a.peek().copied(), b.peek().copied()) else {
            return a.peek().is_some().cmp(&b.peek().is_some());
        };
        let order = if x.is_ascii_digit() && y.is_ascii_digit() {
            let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                let mut digits = String::new();
                while let Some(d) = it.next_if(char::is_ascii_digit) {
                    digits.push(d);
                }
                digits.trim_start_matches('0').to_owned()
            };
            let (x, y) = (number(&mut a), number(&mut b));
            x.len().cmp(&y.len()).then_with(|| x.cmp(&y))
        } else {
            a.next();
            b.next();
            x.to_lowercase().cmp(y.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

pub fn by_name(a: &AgentRow, b: &AgentRow) -> Ordering {
    natural_cmp(&a.pc_name, &b.pc_name).then_with(|| a.agent_pk.as_str().cmp(b.agent_pk.as_str()))
}

/// Active computers of a room in display order.
pub fn active_rows(app: &App, room_id: Uuid) -> Result<Vec<AgentRow>> {
    let mut rows = app.db.agents()?;
    rows.retain(|r| r.room_id == room_id && r.state == ACTIVE);
    rows.sort_by(by_name);
    Ok(rows)
}

/// State of the selected room; `None` when no room is selected.
pub fn snapshot(app: &App) -> Result<Option<RoomSnapshot>> {
    let Some(room_id) = app.engine.state().selected else {
        return Ok(None);
    };
    let rows = active_rows(app, room_id)?;
    let state = app.engine.state();
    let none = Link::default();
    let mut foreign = None;
    let pcs = rows
        .into_iter()
        .map(|row| {
            let link = state.links.get(&row.agent_pk).unwrap_or(&none);
            let connected = link.rpc.is_some();
            let seen = state.seen.get(&row.agent_pk);
            if foreign.is_none() {
                foreign = link.busy.as_ref();
            }
            PcInfo {
                online: connected || seen.is_some_and(Seen::online),
                connected,
                user: link.user.clone(),
                locked: link.locked,
                busy_owner: link.busy.as_ref().map(|l| l.owner_name.clone()),
                clock_bad: link.clock_bad,
                error: link.shown_error(seen),
                agent_pk: row.agent_pk,
                pc_name: row.pc_name,
                state: row.state,
                agent_ver: row.agent_ver,
            }
        })
        .collect();
    let lesson = match (&state.lesson, foreign) {
        (Some(l), _) => Some(LessonInfo {
            lesson_id: l.lesson_id,
            mine: true,
            owner_name: None,
            started_ms: Some(l.started_ms),
        }),
        (None, Some(l)) => Some(LessonInfo {
            lesson_id: l.lesson_id,
            mine: false,
            owner_name: Some(l.owner_name.clone()),
            started_ms: None,
        }),
        (None, None) => None,
    };
    Ok(Some(RoomSnapshot {
        room_id,
        lesson,
        pcs,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut names = [
            "PC-10", "pc-2", "PC-1", "A", "PC", "PC-02a", "PC-100", "PC-9",
        ];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            ["A", "PC", "PC-1", "pc-2", "PC-02a", "PC-9", "PC-10", "PC-100"]
        );
        assert_eq!(natural_cmp("PC-007", "PC-7"), Ordering::Equal);
        assert_eq!(
            natural_cmp("1", "99999999999999999999999999999999"),
            Ordering::Less
        );
    }
}
