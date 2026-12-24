//! Copy of the logs of the computers and the journal page (2.8.9–2.8.11).

use crate::app::App;
use crate::error::{AppError, Result};
use crate::known;
use linor_core::crypto::Pk;
use linor_core::policy::base::LogsPolicy;
use linor_core::proto::{LogPullArgs, LogPullData};
use linor_core::time::now_ms;
use linor_net::rpc::RpcClient;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

const PULL_ROWS: u32 = 1000;
/// The rest comes with the next pull: one computer must not fill the disk in one go.
const PULL_PAGES: usize = 100;
pub const PAGE_ROWS: usize = 200;
const DAY_MS: i64 = 86_400_000;

/// Copies the new rows of one computer.
pub async fn pull(app: &Arc<App>, pk: &Pk, rpc: &RpcClient) -> Result<()> {
    let mut after_id = app.db.last_log_id(pk)?;
    for _ in 0..PULL_PAGES {
        let args = LogPullArgs {
            after_id,
            limit: PULL_ROWS,
        };
        let page: LogPullData = rpc.call("log.pull", &args).await?;
        // A page may be short; only an empty one ends the log.
        if page.events.is_empty() || page.last_id <= after_id {
            return Ok(());
        }
        after_id = page.last_id;
        let (app, pk) = (app.clone(), pk.clone());
        let store = move || app.db.add_events(&pk, &page.events, page.last_id);
        tokio::task::spawn_blocking(store)
            .await
            .map_err(AppError::internal)??;
    }
    Ok(())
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
    /// First moment of the period.
    pub from_ms: Option<i64>,
    /// First moment after the period.
    pub to_ms: Option<i64>,
    pub group: Option<EventGroup>,
    /// Part of the host name.
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub offset: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JournalRow {
    pub id: i64,
    pub ts_ms: i64,
    pub pc_name: String,
    pub kind: String,
    pub host: Option<String>,
    /// JSON text.
    pub detail: Option<String>,
    /// Name of the student who worked then.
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
    /// Computers of the room for the filter, also the removed ones.
    pub pcs: Vec<JournalPc>,
}

/// Open to the teacher too, so every look is written to the audit.
pub fn query(app: &App, filter: &LogFilter) -> Result<JournalPage> {
    app.db.room(filter.room_id)?;
    let target = match &filter.agent_pk {
        Some(pk) => pk.to_string(),
        None => filter.room_id.to_string(),
    };
    let detail = serde_json::to_string(filter)?;
    app.db.audit("logs_view", Some(&target), Some(&detail))?;
    let mut rows = app.db.events(filter, PAGE_ROWS + 1)?;
    let more = rows.len() > PAGE_ROWS;
    rows.truncate(PAGE_ROWS);
    Ok(JournalPage {
        rows,
        more,
        pcs: app.db.journal_pcs(filter.room_id)?,
    })
}

/// Deletes rows older than `logs.retention_days` of the room (F.9.5).
pub fn prune(app: &App) -> Result<()> {
    let default = LogsPolicy::default().retention_days;
    let before = |days: u16| now_ms() - i64::from(days) * DAY_MS;
    let mut deleted = 0;
    for room in app.db.rooms()? {
        let policy = known::policy(app, room.room_id)?;
        let days = policy.map_or(default, |p| p.settings.logs.retention_days);
        deleted += app.db.prune_events(room.room_id, before(days))?;
    }
    tracing::info!(deleted, "old events");
    Ok(())
}
