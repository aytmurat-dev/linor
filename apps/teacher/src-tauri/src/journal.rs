//! Copy of the logs of the computers and the journal page (2.8.9–2.8.11).

use crate::app::App;
use crate::db;
use crate::error::{AppError, Result};
use crate::known;
use crate::link::CLOCK_LIMIT_MS;
use crate::reports::NOBODY;
use linor_core::crypto::Pk;
use linor_core::logging::short_text;
use linor_core::policy::base::LogsPolicy;
use linor_core::proto::{EventRow, LogPullArgs, LogPullData};
use linor_core::time::{may_prune, now_ms, Prune};
use linor_net::rpc::RpcClient;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

const PULL_ROWS: u32 = 1000;
/// The rest comes with the next pull: one computer must not fill the disk in one go.
const PULL_PAGES: usize = 100;
pub const PAGE_ROWS: usize = 200;
const DAY_MS: i64 = 86_400_000;
/// A school year and the summer after it.
const HISTORY_DAYS: i64 = 400;
const PRUNE_EVERY: Duration = Duration::from_secs(6 * 3600);
const M_PRUNED: &str = "pruned_ms";
const M_PRUNE_WAIT: &str = "prune_wait_ms";

/// Copies the new rows of one computer.
pub async fn pull(app: &Arc<App>, pk: &Pk, rpc: &RpcClient) -> Result<()> {
    let (mut after_id, mut epoch) = app.db.log_cursor(pk)?;
    for _ in 0..PULL_PAGES {
        let args = LogPullArgs {
            after_id,
            limit: PULL_ROWS,
        };
        let mut page: LogPullData = rpc.call("log.pull", &args).await?;
        // An older program does not name its log.
        if !page.epoch.is_empty() && (page.epoch != epoch || page.newest_id < after_id) {
            // The first name of a log that has been copied all the time changes nothing.
            let begins = !epoch.is_empty() || page.newest_id < after_id;
            tracing::info!(agent = %pk, begins, "log of the computer");
            epoch = short_text(&page.epoch);
            if begins {
                after_id = 0;
            }
            app.db.set_log_cursor(pk, after_id, &epoch)?;
            if begins {
                continue;
            }
        }
        // A page may be short; only an empty one ends the log.
        if page.events.is_empty() || page.last_id <= after_id {
            break;
        }
        right_times(&mut page.events, page.now_ms, now_ms());
        after_id = page.last_id;
        let (app, pk) = (app.clone(), pk.clone());
        let store = move || app.db.add_events(&pk, &page.events, page.last_id);
        tokio::task::spawn_blocking(store)
            .await
            .map_err(AppError::internal)??;
    }
    app.db.limit_events(pk)
}

/// A computer with an empty battery writes the wrong year. The rows since its last start get
/// the right time; older ones were perhaps written with another clock (V01C-06).
fn right_times(events: &mut [EventRow], their_now: i64, now: i64) {
    let shift = now.saturating_sub(their_now);
    if their_now == 0 || shift.unsigned_abs() <= CLOCK_LIMIT_MS {
        return;
    }
    let recent = their_now.saturating_sub(DAY_MS / 2)..=their_now;
    for event in events.iter_mut().filter(|e| recent.contains(&e.ts_ms)) {
        event.ts_ms = event.ts_ms.saturating_add(shift);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventGroup {
    Sites,
    Blocks,
    Apps,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogFilter {
    pub room_id: Uuid,
    pub agent_pk: Option<Pk>,
    /// One student, or [`crate::reports::NOBODY`].
    #[serde(default)]
    pub student: Option<String>,
    /// First moment of the period.
    pub from_ms: Option<i64>,
    /// First moment after the period.
    pub to_ms: Option<i64>,
    pub group: Option<EventGroup>,
    /// Part of the name of a site or a program, or of the title of its window.
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub offset: u32,
    /// [`JournalPage::max_id`] of the first page: rows that came later do not move the others.
    #[serde(default)]
    pub max_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JournalRow {
    pub id: i64,
    pub ts_ms: i64,
    pub agent_pk: String,
    pub pc_name: String,
    pub kind: String,
    pub host: Option<String>,
    /// JSON text.
    pub detail: Option<String>,
    /// The student who worked then; the name is not there when the student was deleted.
    pub student_id: Option<String>,
    pub student: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JournalPc {
    pub agent_pk: Pk,
    pub pc_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JournalPage {
    /// Newest first.
    pub rows: Vec<JournalRow>,
    /// There is another page behind this one.
    pub more: bool,
    /// The newest row at the time of the first page.
    pub max_id: i64,
}

/// Open to the teacher too, so every look is written to the audit.
pub fn query(app: &App, filter: &LogFilter) -> Result<JournalPage> {
    app.db.room(filter.room_id)?;
    let student = filter.student.as_ref().filter(|s| *s != NOBODY);
    let target = match (student, &filter.agent_pk) {
        (Some(student), _) => student.clone(),
        (None, Some(pk)) => pk.to_string(),
        (None, None) => filter.room_id.to_string(),
    };
    let detail = serde_json::to_string(filter)?;
    app.db.audit("logs_view", Some(&target), Some(&detail))?;
    let max_id = match filter.max_id {
        Some(id) => id,
        None => app.db.last_event()?,
    };
    let still = LogFilter {
        max_id: Some(max_id),
        ..filter.clone()
    };
    let mut rows = app.db.events(&still, PAGE_ROWS + 1)?;
    let more = rows.len() > PAGE_ROWS;
    rows.truncate(PAGE_ROWS);
    Ok(JournalPage { rows, more, max_id })
}

/// Checks the database once and deletes the old rows now and then, also when the application is
/// never closed.
pub async fn keep_loop(app: Arc<App>) {
    let checked = app.clone();
    let checked = tokio::task::spawn_blocking(move || checked.db.check()).await;
    if let Ok(Err(e)) = checked {
        tracing::error!("check of the database: {e}");
    }
    let mut every = tokio::time::interval(PRUNE_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if db::is_damaged() {
            // Whatever can still be read stays.
            continue;
        }
        let app = app.clone();
        let done = tokio::task::spawn_blocking(move || prune(&app)).await;
        if let Ok(Err(e)) = done {
            tracing::error!("old events: {e}");
        }
    }
}

/// Deletes rows older than `logs.retention_days` of the room (F.9.5), and lessons with their
/// attendance and tests after a school year.
pub fn prune(app: &App) -> Result<()> {
    let default = LogsPolicy::default().retention_days;
    let now = now_ms();
    let before = |days: u16| now - i64::from(days) * DAY_MS;
    let ms = |key| -> Result<Option<i64>> { Ok(app.db.meta(key)?.and_then(|v| v.parse().ok())) };
    let limit = i64::from(default) * DAY_MS;
    if let Prune::Wait(since) = may_prune(ms(M_PRUNED)?, ms(M_PRUNE_WAIT)?, now, limit) {
        tracing::warn!("the clock has jumped, old events stay for a day");
        return app.db.set_meta(M_PRUNE_WAIT, &since.to_string());
    }
    let mut deleted = 0;
    for room in app.db.rooms()? {
        let policy = known::policy(app, room.room_id)?;
        let days = policy.map_or(default, |p| p.settings.logs.retention_days);
        deleted += app.db.prune_events(room.room_id, before(days))?;
    }
    for room_id in app.db.hidden_rooms()? {
        deleted += app.db.prune_events(room_id, before(default))?;
    }
    deleted += app.db.prune_history(now - HISTORY_DAYS * DAY_MS)?;
    tracing::info!(deleted, "old rows");
    let lesson = app.engine.state().lesson.is_some();
    app.db.shrink(!lesson)?;
    app.db.set_meta(M_PRUNE_WAIT, "")?;
    app.db.set_meta(M_PRUNED, &now.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_of_a_wrong_clock_get_the_right_time() {
        let row = |ts_ms| EventRow {
            id: 1,
            ts_ms,
            kind: "boot".into(),
            host: None,
            detail: None,
            student_id: None,
        };
        let times = |their_now, now| {
            let mut rows = [row(100 * DAY_MS), row(100 * DAY_MS - DAY_MS), row(7)];
            right_times(&mut rows, their_now, now);
            rows.map(|r| r.ts_ms)
        };
        let same = [100 * DAY_MS, 99 * DAY_MS, 7];
        assert_eq!(times(0, 900 * DAY_MS), same);
        assert_eq!(times(100 * DAY_MS, 100 * DAY_MS + 60_000), same);
        let shifted = [900 * DAY_MS, 99 * DAY_MS, 7];
        assert_eq!(times(100 * DAY_MS, 900 * DAY_MS), shifted);
    }
}
