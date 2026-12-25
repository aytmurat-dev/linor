#![forbid(unsafe_code)]
//! Agent database (F.5): metadata and the event log.

use linor_core::proto::EventRow;
use linor_core::time::{may_prune, now_ms, Prune};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use thiserror::Error;

/// Columns are only added, so that a version before still finds its own. Anything else needs
/// a higher number: the version before then begins a new file.
const SCHEMA_VERSION: i64 = 1;
const FLUSH_EVERY: Duration = Duration::from_secs(1);
/// Events waiting for the writer; when the disk stalls longer, new events are dropped.
const QUEUE_LEN: usize = 10_000;
const MAX_ROWS: i64 = 500_000;
/// The size is checked after so many new rows, not only once a day.
const CHECK_ROWS: usize = 10_000;
const META_SCHEMA: &str = "schema_version";
/// Names this log. A new one tells the teacher application to begin from the first row.
const META_EPOCH: &str = "log_epoch";
const META_PRUNED: &str = "pruned_ms";
const META_PRUNE_WAIT: &str = "prune_wait_ms";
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
    #[error("events cannot be written now")]
    Lost,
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
    /// Write everything queued so far, then answer whether it is stored.
    Flush(mpsc::Sender<bool>),
}

/// Handle to the database. Events go through one queue and are written once a second.
pub struct Db {
    conn: Arc<Shared>,
    /// Written into every new event.
    student: Mutex<Option<String>>,
    queue: Option<SyncSender<Job>>,
    writer: Option<JoinHandle<()>>,
    /// The last events could not be written.
    failing: Arc<AtomicBool>,
}

/// The only connection; the writer uses it too.
struct Shared {
    path: PathBuf,
    conn: Mutex<Connection>,
}

fn is_damaged(e: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
    matches!(e.sqlite_error_code(), Some(DatabaseCorrupt | NotADatabase))
}

fn set_meta(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        [key, value],
    )
}

fn meta(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
        .optional()
}

fn meta_ms(conn: &Connection, key: &str) -> rusqlite::Result<Option<i64>> {
    Ok(meta(conn, key)?.and_then(|v| v.parse().ok()))
}

/// `Ok(false)`: a later version has written it.
fn prepare(conn: &Connection) -> rusqlite::Result<bool> {
    // FULL: rows that the teacher has got already must not disappear with the power.
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA busy_timeout=5000;",
    )?;
    conn.execute_batch(SCHEMA)?;
    let version = meta_ms(conn, META_SCHEMA)?;
    if version.is_some_and(|v| v > SCHEMA_VERSION) {
        return Ok(false);
    }
    set_meta(conn, META_SCHEMA, &SCHEMA_VERSION.to_string())?;
    if meta(conn, META_EPOCH)?.is_none() {
        // `randomblob` is good enough: nobody gains from guessing it.
        conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, hex(randomblob(8)))",
            [META_EPOCH],
        )?;
    }
    Ok(true)
}

fn open_conn(path: &Path) -> rusqlite::Result<(Connection, bool)> {
    let conn = Connection::open(path)?;
    let known = prepare(&conn)?;
    Ok((conn, known))
}

/// The log is a help for the teacher; without it the lock and the policy still work. So the
/// agent always gets a database: the file, a new file, or one in the memory.
fn open_any(path: &Path) -> rusqlite::Result<Connection> {
    match open_conn(path) {
        Ok((conn, true)) => return Ok(conn),
        Ok((conn, false)) => {
            tracing::error!("the database is of a newer version");
            drop(conn);
        }
        Err(e) => {
            tracing::error!("database: {e}");
            if !is_damaged(&e) {
                return in_memory();
            }
        }
    }
    move_aside(path);
    match open_conn(path) {
        Ok((conn, _)) => Ok(conn),
        Err(e) => {
            tracing::error!("new database: {e}");
            in_memory()
        }
    }
}

fn in_memory() -> rusqlite::Result<Connection> {
    let conn = Connection::open_in_memory()?;
    prepare(&conn)?;
    Ok(conn)
}

/// `<name>`, `<name>-wal` and `<name>-shm` get `.bad` at the end; older ones are replaced.
fn move_aside(path: &Path) {
    for part in ["", "-wal", "-shm"] {
        let name = |end: &str| {
            let mut name = path.as_os_str().to_owned();
            name.push(part);
            name.push(end);
            PathBuf::from(name)
        };
        if let Err(e) = std::fs::rename(name(""), name(".bad")) {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::error!("{}: {e}", name("").display());
            }
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `f`. A damaged file gives way to a new one with the same settings; the caller
    /// still gets the error.
    fn run<T>(&self, f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Result<T> {
        let mut conn = self.lock();
        let result = f(&mut conn);
        if result.as_ref().is_err_and(is_damaged) {
            tracing::error!("the database is damaged, a new one begins");
            let old: Vec<(String, String)> = conn
                .prepare("SELECT key, value FROM meta WHERE key <> ?1")
                .and_then(|mut stmt| {
                    stmt.query_map([META_EPOCH], |r| Ok((r.get(0)?, r.get(1)?)))?
                        .collect()
                })
                .unwrap_or_default();
            // Windows does not rename an open file.
            *conn = Connection::open_in_memory()?;
            move_aside(&self.path);
            *conn = open_any(&self.path)?;
            for (key, value) in old {
                set_meta(&conn, &key, &value)?;
            }
        }
        Ok(result?)
    }
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Arc::new(Shared {
            path: path.to_owned(),
            conn: Mutex::new(open_any(path)?),
        });
        let (queue, jobs) = mpsc::sync_channel(QUEUE_LEN);
        let shared = conn.clone();
        let failing = Arc::new(AtomicBool::new(false));
        let state = failing.clone();
        let writer = std::thread::Builder::new()
            .name("db-writer".into())
            .spawn(move || write_loop(&shared, &jobs, &state))?;
        Ok(Self {
            conn,
            student: Mutex::default(),
            queue: Some(queue),
            writer: Some(writer),
            failing,
        })
    }

    fn student(&self) -> MutexGuard<'_, Option<String>> {
        self.student.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Events are being lost.
    pub fn is_failing(&self) -> bool {
        self.failing.load(Ordering::SeqCst)
    }

    /// The student of the events that follow (7.3.1).
    pub fn set_student(&self, id: Option<String>) {
        *self.student() = id;
    }

    /// Queues an event. Never blocks the caller.
    pub fn log_event(&self, kind: &str, host: Option<&str>, detail: Option<&Value>) {
        let event = NewEvent {
            ts_ms: now_ms(),
            kind: kind.to_owned(),
            host: host.map(str::to_owned),
            detail: detail.map(Value::to_string),
            student_id: self.student().clone(),
        };
        if let Some(queue) = &self.queue {
            if queue.try_send(Job::Event(event)).is_err() {
                tracing::error!(kind, "event queue is full or closed, event lost");
            }
        }
    }

    /// Name of this log; it changes when the rows begin again.
    pub fn log_epoch(&self) -> Result<String> {
        let epoch = self.meta_get(META_EPOCH)?;
        Ok(epoch.unwrap_or_default())
    }

    /// Number of the newest row.
    pub fn last_event_id(&self) -> Result<i64> {
        self.conn
            .run(|conn| conn.query_row("SELECT COALESCE(MAX(id), 0) FROM events", [], |r| r.get(0)))
    }

    /// Waits until every event queued so far is on disk.
    pub fn flush(&self) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let queue = self.queue.as_ref().ok_or(StoreError::Closed)?;
        queue.send(Job::Flush(tx)).map_err(|_| StoreError::Closed)?;
        match rx.recv() {
            Ok(true) => Ok(()),
            Ok(false) => Err(StoreError::Lost),
            Err(_) => Err(StoreError::Closed),
        }
    }

    pub fn events_after(&self, after_id: i64, limit: u32) -> Result<Vec<EventRow>> {
        self.conn.run(|conn| {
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
            rows.collect()
        })
    }

    /// Deletes every event so that nothing of them stays on the disk. The log gets a new name.
    pub fn clear_events(&self) -> Result<()> {
        self.flush()?;
        for part in ["", "-wal", "-shm"] {
            let mut bad = self.conn.path.as_os_str().to_owned();
            bad.push(part);
            bad.push(".bad");
            match std::fs::remove_file(PathBuf::from(bad)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    tracing::error!("old database: {e}");
                }
                _ => {}
            }
        }
        self.conn.run(|conn| {
            if conn.execute("DELETE FROM events", [])? == 0 {
                return Ok(());
            }
            conn.execute(
                "UPDATE meta SET value = hex(randomblob(8)) WHERE key = ?1",
                [META_EPOCH],
            )?;
            conn.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
        })
    }

    pub fn meta_get(&self, key: &str) -> Result<Option<String>> {
        self.conn.run(|conn| meta(conn, key))
    }

    pub fn meta_set(&self, key: &str, value: &str) -> Result<()> {
        self.conn.run(|conn| set_meta(conn, key, value).map(|_| ()))
    }

    /// Deletes events older than `retention_days` and the oldest rows above the size limit.
    /// Returns the number of deleted rows.
    pub fn prune(&self, retention_days: u32) -> Result<usize> {
        self.prune_at(now_ms(), retention_days, MAX_ROWS)
    }

    fn prune_at(&self, now: i64, retention_days: u32, max_rows: i64) -> Result<usize> {
        let limit = i64::from(retention_days) * DAY_MS;
        self.conn.run(|conn| {
            let (last, wait) = (meta_ms(conn, META_PRUNED)?, meta_ms(conn, META_PRUNE_WAIT)?);
            let mut deleted = limit_rows(conn, max_rows)?;
            match may_prune(last, wait, now, limit) {
                Prune::Now => {
                    deleted +=
                        conn.execute("DELETE FROM events WHERE ts_ms < ?1", [now - limit])?;
                    set_meta(conn, META_PRUNED, &now.to_string())?;
                    set_meta(conn, META_PRUNE_WAIT, "")?;
                }
                Prune::Wait(since) => {
                    tracing::warn!(now, "the clock has jumped, old events stay for a day");
                    set_meta(conn, META_PRUNE_WAIT, &since.to_string())?;
                }
            }
            Ok(deleted)
        })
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

fn limit_rows(conn: &Connection, max_rows: i64) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM events WHERE id <=
           (SELECT id FROM events ORDER BY id DESC LIMIT 1 OFFSET ?1)",
        [max_rows],
    )
}

fn write_batch(conn: &mut Connection, batch: &[NewEvent]) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO events (ts_ms, kind, host, detail, student_id) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for e in batch {
            stmt.execute(params![e.ts_ms, e.kind, e.host, e.detail, e.student_id])?;
        }
    }
    tx.commit()
}

fn write_loop(shared: &Shared, jobs: &mpsc::Receiver<Job>, failing: &AtomicBool) {
    let mut batch = Vec::new();
    let mut since_check = 0;
    // What cannot be stored waits for the next turn.
    let mut store = |batch: &mut Vec<NewEvent>| {
        if batch.is_empty() {
            return true;
        }
        let done = shared.run(|conn| write_batch(conn, batch));
        failing.store(done.is_err(), Ordering::SeqCst);
        if let Err(e) = done {
            tracing::error!("cannot store {} events: {e}", batch.len());
            let extra = batch.len().saturating_sub(QUEUE_LEN);
            batch.drain(..extra);
            return false;
        }
        since_check += batch.len();
        batch.clear();
        if since_check >= CHECK_ROWS {
            since_check = 0;
            if let Err(e) = shared.run(|conn| limit_rows(conn, MAX_ROWS)) {
                tracing::error!("size of the log: {e}");
            }
        }
        true
    };
    loop {
        // Sleep until something arrives, then collect for up to one second.
        let first = if batch.is_empty() {
            jobs.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            jobs.recv_timeout(FLUSH_EVERY)
        };
        let mut next = match first {
            Ok(first) => Some(first),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => {
                store(&mut batch);
                return;
            }
        };
        let deadline = Instant::now() + FLUSH_EVERY;
        loop {
            match next.take() {
                Some(Job::Event(e)) => batch.push(e),
                Some(Job::Flush(done)) => {
                    let _ = done.send(store(&mut batch));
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
    fn a_cleared_log_leaves_nothing_on_the_disk() {
        let tmp = Tmp::new();
        std::fs::write(tmp.0.join("t.sqlite.bad"), "Halima").unwrap();
        let db = tmp.db();
        db.meta_set("pc_name", "PC-1").unwrap();
        db.log_event("login", None, Some(&json!({"name": "Halima"})));
        db.flush().unwrap();
        let epoch = db.log_epoch().unwrap();
        db.clear_events().unwrap();
        assert_eq!(db.events_after(0, 10).unwrap(), []);
        assert_ne!(db.log_epoch().unwrap(), epoch);
        assert_eq!(db.meta_get("pc_name").unwrap().as_deref(), Some("PC-1"));
        drop(db);
        for file in std::fs::read_dir(&tmp.0).unwrap() {
            let bytes = std::fs::read(file.unwrap().path()).unwrap();
            assert!(!bytes.windows(6).any(|w| w == b"Halima"));
        }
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
        // The clock jumps by a month: perhaps it is wrong, so the rows stay for a day.
        let later = now_ms() + 31 * DAY_MS;
        assert_eq!(db.prune_at(later, 30, 4).unwrap(), 0);
        assert_eq!(db.prune_at(later + DAY_MS, 30, 4).unwrap(), 4);
    }

    #[test]
    fn a_damaged_file_gives_way_to_a_new_one() {
        let tmp = Tmp::new();
        let file = tmp.0.join("t.sqlite");
        let db = tmp.db();
        let epoch = db.log_epoch().unwrap();
        db.log_event("a", None, None);
        drop(db);
        assert_eq!(tmp.db().log_epoch().unwrap(), epoch);
        std::fs::write(&file, vec![0; 20_000]).unwrap();
        let db = tmp.db();
        assert!(tmp.0.join("t.sqlite.bad").exists());
        assert_ne!(db.log_epoch().unwrap(), epoch);
        db.log_event("b", None, None);
        db.flush().unwrap();
        assert_eq!(db.last_event_id().unwrap(), 1);
        // A version that this one does not know.
        db.meta_set(META_SCHEMA, "2").unwrap();
        drop(db);
        let db = tmp.db();
        assert_eq!(db.last_event_id().unwrap(), 0);
        drop(db);
        // No file is possible at all: the agent works without a log on the disk.
        let db = Db::open(&tmp.0.join("none").join("t.sqlite")).unwrap();
        db.log_event("c", None, None);
        db.flush().unwrap();
        assert_eq!(db.last_event_id().unwrap(), 1);
    }

    #[test]
    fn damage_during_the_work_keeps_the_settings() {
        let tmp = Tmp::new();
        let db = tmp.db();
        db.meta_set("pc_name", "PC-7").unwrap();
        let epoch = db.log_epoch().unwrap();
        let failed = db.conn.run(|_| -> rusqlite::Result<()> {
            Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                None,
            ))
        });
        assert!(failed.is_err());
        assert_eq!(db.meta_get("pc_name").unwrap().as_deref(), Some("PC-7"));
        assert_ne!(db.log_epoch().unwrap(), epoch);
    }
}
