#![forbid(unsafe_code)]
//! Agent database (F.5): metadata and the event log.

use linor_core::proto::EventRow;
use linor_core::time::now_ms;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use thiserror::Error;

const SCHEMA_VERSION: &str = "1";
const FLUSH_EVERY: Duration = Duration::from_secs(1);
/// Events waiting for the writer; when the disk stalls longer, new events are dropped.
const QUEUE_LEN: usize = 10_000;
const MAX_ROWS: i64 = 500_000;
const DAY_MS: i64 = 86_400_000;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ts_ms INTEGER NOT NULL,
  kind TEXT NOT NULL,
  host TEXT,
  detail TEXT,
  student_id TEXT
);
CREATE INDEX IF NOT EXISTS events_ts ON events (ts_ms);
";

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("database: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("event writer has stopped")]
    Closed,
}

pub type Result<T> = std::result::Result<T, StoreError>;

struct NewEvent {
    ts_ms: i64,
    kind: String,
    host: Option<String>,
    detail: Option<String>,
    student_id: Option<String>,
}

enum Job {
    Event(NewEvent),
    /// Write everything queued so far, then answer.
    Flush(mpsc::Sender<()>),
}

/// Handle to the database. Events go through one queue and are written once a second.
pub struct Db {
    conn: Mutex<Connection>,
    /// Written with every new event.
    student: Mutex<Option<String>>,
    queue: Option<SyncSender<Job>>,
    writer: Option<JoinHandle<()>>,
}

fn open_conn(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA busy_timeout=5000;",
    )?;
    Ok(conn)
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = open_conn(path)?;
        conn.execute_batch(SCHEMA)?;
        conn.execute(
            "INSERT OR IGNORE INTO meta (key, value) VALUES ('schema_version', ?1)",
            [SCHEMA_VERSION],
        )?;
        let (queue, jobs) = mpsc::sync_channel(QUEUE_LEN);
        let writer_path: PathBuf = path.to_owned();
        let writer_conn = open_conn(&writer_path)?;
        let writer = std::thread::Builder::new()
            .name("db-writer".into())
            .spawn(move || write_loop(writer_conn, &jobs))?;
        Ok(Self {
            conn: Mutex::new(conn),
            student: Mutex::default(),
            queue: Some(queue),
            writer: Some(writer),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The student whose identifier every later event gets.
    pub fn set_student(&self, id: Option<String>) {
        *self.student.lock().unwrap_or_else(PoisonError::into_inner) = id;
    }

    /// Queues an event. Never blocks the caller.
    pub fn log_event(&self, kind: &str, host: Option<&str>, detail: Option<&Value>) {
        let event = NewEvent {
            ts_ms: now_ms(),
            kind: kind.to_owned(),
            host: host.map(str::to_owned),
            detail: detail.map(Value::to_string),
            student_id: self
                .student
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        };
        if let Some(queue) = &self.queue {
            if queue.try_send(Job::Event(event)).is_err() {
                tracing::error!(kind, "event queue is full or closed, event lost");
            }
        }
    }

    /// Waits until every event queued so far is on disk.
    pub fn flush(&self) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let queue = self.queue.as_ref().ok_or(StoreError::Closed)?;
        queue.send(Job::Flush(tx)).map_err(|_| StoreError::Closed)?;
        rx.recv().map_err(|_| StoreError::Closed)
    }

    pub fn events_after(&self, after_id: i64, limit: u32) -> Result<Vec<EventRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare_cached(
            "SELECT id, ts_ms, kind, host, detail, student_id FROM events
             WHERE id > ?1 ORDER BY id LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![after_id, limit], |r| {
            Ok(EventRow {
                id: r.get(0)?,
                ts_ms: r.get(1)?,
                kind: r.get(2)?,
                host: r.get(3)?,
                detail: r.get(4)?,
                student_id: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn meta_get(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn();
        Ok(conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn meta_set(&self, key: &str, value: &str) -> Result<()> {
        self.conn().execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// Deletes events older than `retention_days` and the oldest rows above the size limit.
    /// Returns the number of deleted rows.
    pub fn prune(&self, retention_days: u32) -> Result<usize> {
        self.prune_at(now_ms(), retention_days, MAX_ROWS)
    }

    fn prune_at(&self, now: i64, retention_days: u32, max_rows: i64) -> Result<usize> {
        let conn = self.conn();
        let oldest = now - i64::from(retention_days) * DAY_MS;
        let mut deleted = conn.execute("DELETE FROM events WHERE ts_ms < ?1", [oldest])?;
        deleted += conn.execute(
            "DELETE FROM events WHERE id <=
               (SELECT id FROM events ORDER BY id DESC LIMIT 1 OFFSET ?1)",
            [max_rows],
        )?;
        Ok(deleted)
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        // Closing the queue makes the writer store the rest and stop.
        drop(self.queue.take());
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

fn write_batch(conn: &mut Connection, batch: &[NewEvent]) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO events (ts_ms, kind, host, detail, student_id)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for e in batch {
            stmt.execute(params![e.ts_ms, e.kind, e.host, e.detail, e.student_id])?;
        }
    }
    tx.commit()
}

fn write_loop(mut conn: Connection, jobs: &mpsc::Receiver<Job>) {
    let mut batch = Vec::new();
    let mut store = |batch: &mut Vec<NewEvent>| {
        if !batch.is_empty() {
            if let Err(e) = write_batch(&mut conn, batch) {
                tracing::error!("cannot store {} events: {e}", batch.len());
            }
            batch.clear();
        }
    };
    loop {
        // Sleep until something arrives, then collect for up to one second.
        let Ok(first) = jobs.recv() else {
            return;
        };
        let deadline = Instant::now() + FLUSH_EVERY;
        let mut next = Some(first);
        loop {
            match next.take() {
                Some(Job::Event(e)) => batch.push(e),
                Some(Job::Flush(done)) => {
                    store(&mut batch);
                    let _ = done.send(());
                    break;
                }
                None => {}
            }
            let left = deadline.saturating_duration_since(Instant::now());
            match jobs.recv_timeout(left) {
                Ok(job) => next = Some(job),
                Err(RecvTimeoutError::Timeout) => {
                    store(&mut batch);
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    store(&mut batch);
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use uuid::Uuid;

    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("linor-store-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn db(&self) -> Db {
            Db::open(&self.0.join("t.sqlite")).unwrap()
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn events_survive_reopen_in_order() {
        let tmp = Tmp::new();
        let db = tmp.db();
        db.log_event("boot", None, Some(&json!({"ver": "0.1.0"})));
        db.log_event("dns_ok", Some("example.com"), None);
        db.flush().unwrap();
        let rows = db.events_after(0, 10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].detail.as_deref(), Some(r#"{"ver":"0.1.0"}"#));
        assert_eq!(rows[1].host.as_deref(), Some("example.com"));
        assert_eq!(db.events_after(rows[0].id, 10).unwrap(), rows[1..]);
        assert_eq!(db.events_after(0, 1).unwrap().len(), 1);
        db.log_event("late", None, None);
        drop(db);
        assert_eq!(tmp.db().events_after(0, 10).unwrap().len(), 3);
    }

    #[test]
    fn events_are_written_within_about_a_second() {
        let tmp = Tmp::new();
        let db = tmp.db();
        db.log_event("a", None, None);
        std::thread::sleep(Duration::from_millis(1600));
        assert_eq!(db.events_after(0, 10).unwrap().len(), 1);
    }

    #[test]
    fn meta_values() {
        let tmp = Tmp::new();
        let db = tmp.db();
        assert_eq!(db.meta_get("schema_version").unwrap().as_deref(), Some("1"));
        assert_eq!(db.meta_get("pc_name").unwrap(), None);
        db.meta_set("pc_name", "PC-1").unwrap();
        db.meta_set("pc_name", "PC-2").unwrap();
        assert_eq!(db.meta_get("pc_name").unwrap().as_deref(), Some("PC-2"));
    }

    #[test]
    fn prune_by_age_and_count() {
        let tmp = Tmp::new();
        let db = tmp.db();
        for i in 0..10 {
            db.log_event(&format!("k{i}"), None, None);
        }
        db.flush().unwrap();
        assert_eq!(db.prune(30).unwrap(), 0);
        assert_eq!(db.prune_at(now_ms(), 30, 4).unwrap(), 6);
        assert_eq!(db.events_after(0, 100).unwrap()[0].kind, "k6");
        assert_eq!(db.prune_at(now_ms() + 31 * DAY_MS, 30, 4).unwrap(), 4);
    }
}
