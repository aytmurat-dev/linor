//! Teacher database (F.9).

use crate::engine::natural_cmp;
use crate::error::{AppError, Result};
use crate::exam::ExamExtra;
use crate::journal::{EventGroup, JournalPc, JournalRow, LogFilter};
use crate::policy::new_draft;
use crate::quiz;
use linor_core::consts::SERIAL_MAX;
use linor_core::crypto::Pk;
use linor_core::doc::{PermitDoc, RoomDoc, SignedDoc};
use linor_core::logging::short_text;
use linor_core::policy::base::PolicySettings;
use linor_core::policy::Layer;
use linor_core::proto::{EventRow, Kept, RosterGetData};
use linor_core::time::now_ms;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use uuid::Uuid;

/// One block per schema version, applied in order.
const MIGRATIONS: &[&str] = &[
    "
CREATE TABLE rooms (
  room_id TEXT PRIMARY KEY, name TEXT NOT NULL, doc TEXT NOT NULL,
  sort INTEGER NOT NULL DEFAULT 0, created_ms INTEGER NOT NULL
);
CREATE TABLE agents (
  agent_pk TEXT PRIMARY KEY, room_id TEXT NOT NULL, pc_name TEXT NOT NULL,
  state TEXT NOT NULL,
  membership_doc TEXT, last_ip TEXT, first_seen_ms INTEGER, last_seen_ms INTEGER, agent_ver TEXT,
  seat_x INTEGER, seat_y INTEGER,
  base_serial INTEGER NOT NULL DEFAULT 0, last_log_id INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE permits (
  serial TEXT PRIMARY KEY, holder_pk TEXT NOT NULL, holder_name TEXT NOT NULL,
  roles TEXT NOT NULL, rooms TEXT NOT NULL,
  not_before_ms INTEGER NOT NULL, not_after_ms INTEGER NOT NULL,
  doc TEXT NOT NULL, mine INTEGER NOT NULL DEFAULT 0, revoked INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE lessons (
  lesson_id TEXT PRIMARY KEY, room_id TEXT NOT NULL,
  started_ms INTEGER NOT NULL, ended_ms INTEGER
);
CREATE TABLE audit (
  id INTEGER PRIMARY KEY AUTOINCREMENT, ts_ms INTEGER NOT NULL,
  action TEXT NOT NULL, target TEXT, detail TEXT
);
",
    "
CREATE TABLE policies (
  room_id TEXT PRIMARY KEY, draft TEXT NOT NULL,
  published_serial INTEGER NOT NULL DEFAULT 0, published_doc TEXT, updated_ms INTEGER NOT NULL
);
CREATE TABLE templates (
  template_id TEXT PRIMARY KEY, name TEXT NOT NULL, layer TEXT NOT NULL, doc TEXT,
  updated_ms INTEGER NOT NULL
);
CREATE TABLE template_sync (
  template_id TEXT NOT NULL, agent_pk TEXT NOT NULL, updated_ms INTEGER NOT NULL,
  PRIMARY KEY (template_id, agent_pk)
);
CREATE TABLE events (
  id INTEGER PRIMARY KEY AUTOINCREMENT, agent_pk TEXT NOT NULL, src_id INTEGER NOT NULL,
  ts_ms INTEGER NOT NULL, kind TEXT NOT NULL, host TEXT, detail TEXT, student_id TEXT,
  UNIQUE (agent_pk, src_id)
);
CREATE INDEX events_ts ON events (ts_ms);
CREATE INDEX events_host ON events (host);
",
    "
CREATE TABLE students (
  student_id TEXT PRIMARY KEY, name TEXT NOT NULL, class TEXT NOT NULL,
  pin_salt TEXT, pin_hash TEXT, active INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE seats (
  class TEXT NOT NULL, agent_pk TEXT NOT NULL, student_id TEXT NOT NULL,
  PRIMARY KEY (class, agent_pk)
);
CREATE TABLE attendance (
  lesson_id TEXT NOT NULL, student_id TEXT NOT NULL, agent_pk TEXT NOT NULL,
  ts_ms INTEGER NOT NULL, PRIMARY KEY (lesson_id, student_id)
);
",
    // `present` = 0: the student is absent (7.7.2).
    "
ALTER TABLE lessons ADD COLUMN class TEXT;
ALTER TABLE attendance ADD COLUMN present INTEGER NOT NULL DEFAULT 1;
",
    // The class of a lesson is written down at its start: later changes of the students do not
    // change it. `marked`: the teacher has said so. An event stays in the room where it was.
    "
ALTER TABLE attendance ADD COLUMN marked INTEGER NOT NULL DEFAULT 0;
UPDATE attendance SET marked = 1 WHERE agent_pk = '' OR present = 0;
INSERT OR IGNORE INTO attendance (lesson_id, student_id, agent_pk, ts_ms, present)
  SELECT l.lesson_id, s.student_id, '', l.started_ms, 0
  FROM lessons l JOIN students s ON s.active AND s.class = l.class;
CREATE TABLE quiz_runs (
  run_id TEXT PRIMARY KEY, lesson_id TEXT NOT NULL, title TEXT NOT NULL,
  started_ms INTEGER NOT NULL, doc TEXT NOT NULL
);
ALTER TABLE events ADD COLUMN room_id TEXT;
UPDATE events SET room_id = (SELECT a.room_id FROM agents a WHERE a.agent_pk = events.agent_pk);
DROP INDEX events_host;
DROP INDEX events_ts;
CREATE INDEX events_room_ts ON events (room_id, ts_ms);
",
    "
ALTER TABLE agents ADD COLUMN log_epoch TEXT NOT NULL DEFAULT '';
CREATE TABLE new_events (
  id INTEGER PRIMARY KEY AUTOINCREMENT, agent_pk TEXT NOT NULL, src_id INTEGER NOT NULL,
  ts_ms INTEGER NOT NULL, kind TEXT NOT NULL, host TEXT, detail TEXT, student_id TEXT,
  room_id TEXT, UNIQUE (agent_pk, src_id, ts_ms)
);
INSERT INTO new_events (id, agent_pk, src_id, ts_ms, kind, host, detail, student_id, room_id)
  SELECT id, agent_pk, src_id, ts_ms, kind, host, detail, student_id, room_id FROM events;
DROP TABLE events;
ALTER TABLE new_events RENAME TO events;
CREATE INDEX events_room_ts ON events (room_id, ts_ms);
CREATE INDEX events_agent ON events (agent_pk);
",
    // A room that the permit of this application does not open any more: its journal stays.
    "
ALTER TABLE rooms ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;
",
    // What an exam needs besides the rules.
    "
ALTER TABLE templates ADD COLUMN extra TEXT NOT NULL DEFAULT '{}';
",
    // Who used the application then: the name can change.
    "
ALTER TABLE audit ADD COLUMN who TEXT;
",
    // Programs of the student computers (Phase 10). `doc` is JSON of `soft.rs`. `soft_links`:
    // which package of winget an installed program is.
    "
CREATE TABLE soft_items (item_id TEXT PRIMARY KEY, doc TEXT NOT NULL);
CREATE TABLE soft_links (
  name TEXT NOT NULL, publisher TEXT NOT NULL, winget_id TEXT NOT NULL,
  latest TEXT, checked_ms INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (name, publisher)
);
CREATE TABLE soft_jobs (
  order_id TEXT NOT NULL, agent_pk TEXT NOT NULL, created_ms INTEGER NOT NULL,
  open INTEGER NOT NULL, doc TEXT NOT NULL, PRIMARY KEY (order_id, agent_pk)
);
CREATE INDEX soft_jobs_open ON soft_jobs (open);
",
];

const BACKUP_DAYS: i64 = 30;

pub const M_ORG_PK: &str = "org_pk";
pub const M_ORG_NAME: &str = "org_name";
pub const M_MY_NAME: &str = "my_name";
pub const M_LANG: &str = "lang";
/// Largest speed of the demonstration in Mbit/s; without it the usual one.
pub const M_DEMO_MBPS: &str = "demo_mbps";
/// The running lesson, JSON of `saved`; empty without one.
pub const M_LESSON: &str = "lesson";
pub const M_BACKUP_MS: &str = "backup_ms";
pub const M_CHANGED_MS: &str = "changed_ms";
/// Hashes of the category lists sent to the computers (5.4.8).
const M_LIST_SYNC: &str = "list_sync";
const M_ROOM_SYNC: &str = "room_sync";
pub const M_RELAY_URL: &str = "relay_url";
/// Limit of the pictures over the internet in Mbit/s (6.5.3).
pub const M_NET_MBPS: &str = "net_mbps";
/// The class chosen for the last lesson in the room, may be empty (7.2.4).
pub fn last_class_key(room_id: Uuid) -> String {
    format!("last_class_{room_id}")
}
/// JSON: the picture of the room on the desktops and the one before it (11.6).
pub fn wallpaper_key(room_id: Uuid) -> String {
    format!("wallpaper_{room_id}")
}
/// JSON: the classes that learn in the room; none: all of them.
pub fn room_classes_key(room_id: Uuid) -> String {
    format!("room_classes_{room_id}")
}
/// The signed roster of a room that has its own classes.
pub fn room_roster_key(room_id: Uuid) -> String {
    format!("roster_doc_{room_id}")
}
/// `true` while the stored package goes to every computer by itself (3.3.5).
pub const M_UPDATE_AUTO: &str = "update_auto";
/// JSON: the broken package and the computers that took it back (3.3.6).
pub const M_UPDATE_BAD: &str = "update_rolled_back";
const M_SCHEMA: &str = "schema_version";
/// Serial of the last roster of this application (F.9).
pub const M_ROSTER_SERIAL: &str = "roster_serial";
/// Room and serial of the list of the students that a computer told.
const M_ROSTER_MIRROR: &str = "roster_mirror";
/// The last signed roster, JSON (7.1.5).
pub const M_ROSTER_DOC: &str = "roster_doc";
/// Serial of the roster that every computer keeps (7.1.6).
const M_ROSTER_SYNC: &str = "roster_sync";
/// Public half of the recovery key of the organization (H01-04).
pub const M_RECOVERY_PK: &str = "recovery_pk";
/// When it was made.
pub const M_RECOVERY_MS: &str = "recovery_ms";
/// JSON of `rotation::Former`; empty when every computer has the new key.
pub const M_FORMER_ORG: &str = "former_org";
/// Permit of the computer whose backup was restored, until somebody decides about it.
pub const M_FORMER_PERMIT: &str = "former_permit";
pub const M_REVOCATIONS_SERIAL: &str = "revocations_serial";
pub const M_REVOCATIONS_DOC: &str = "revocations_doc";
/// Revoked permits that the table does not know (8.2.2).
pub const M_REVOCATIONS_EXTRA: &str = "revocations_extra";
const M_REVOCATIONS_SYNC: &str = "revocations_sync";

pub const PENDING: &str = "pending";
pub const ACTIVE: &str = "active";
pub const REMOVED: &str = "removed";
pub const IGNORED: &str = "ignored";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomRow {
    pub room_id: Uuid,
    pub name: String,
    pub doc: SignedDoc,
    /// Computers in the `active` state.
    pub active: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRow {
    pub agent_pk: Pk,
    pub room_id: Uuid,
    pub pc_name: String,
    pub state: String,
    pub membership_doc: Option<SignedDoc>,
    pub last_ip: Option<Ipv4Addr>,
    pub first_seen_ms: Option<i64>,
    pub last_seen_ms: Option<i64>,
    pub agent_ver: Option<String>,
    /// Serial of the policy that the computer is known to have; 0 when unknown.
    pub base_serial: u64,
    /// Place of the card in the layout of the room (7.2.1).
    pub seat: Option<(i64, i64)>,
}

/// Class, then computer, then the student who sits there.
pub type Seats = BTreeMap<String, BTreeMap<Pk, Uuid>>;

/// A student of the organization (7.1.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudentRow {
    pub student_id: Uuid,
    pub name: String,
    pub class: String,
    /// Salt and hash of the PIN, hex.
    pub pin: Option<(String, String)>,
    pub active: bool,
}

/// Policy of a room: what the administrator edits and what the computers get.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyRow {
    pub draft: PolicySettings,
    pub published: Option<Published>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub serial: u64,
    pub doc: SignedDoc,
}

/// A saved lesson layer and its document for the computers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateRow {
    pub template_id: Uuid,
    pub name: String,
    pub layer: Layer,
    pub doc: SignedDoc,
    pub updated_ms: i64,
    pub extra: ExamExtra,
}

/// What a person did in this application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuditRow {
    pub id: i64,
    pub ts_ms: i64,
    /// `None`: a row from before version 9 of the database.
    pub who: Option<String>,
    pub action: String,
    pub target: Option<String>,
    /// JSON or a name.
    pub detail: Option<String>,
}

/// Which rows of the audit are asked for.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct AuditFilter {
    /// Rows older than this one.
    pub before: Option<i64>,
    pub who: Option<String>,
    pub action: Option<String>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
}

/// A page of the audit, and what its filters can choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuditPage {
    pub rows: Vec<AuditRow>,
    pub people: Vec<String>,
    pub actions: Vec<String>,
}

/// What the last backup does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupInfo {
    /// `None`: there was no backup.
    pub saved_ms: Option<i64>,
    pub changed: bool,
    /// Rooms whose rules were published since.
    pub policies: i64,
    pub permits: i64,
}

/// SQLite has found damage in the file. There is one database in the application.
static DAMAGED: AtomicBool = AtomicBool::new(false);

pub fn is_damaged() -> bool {
    DAMAGED.load(Ordering::Relaxed)
}

pub fn damaged(what: &str) {
    if !DAMAGED.swap(true, Ordering::Relaxed) {
        tracing::error!("the database is damaged: {what}");
    }
}

pub struct Db {
    write: Mutex<Connection>,
    read: Mutex<Connection>,
}

/// Values stored as text are written by this program; damage is reported as an SQL error.
pub fn text<T, E>(
    row: &Row,
    index: usize,
    parse: impl Fn(&str) -> std::result::Result<T, E>,
) -> rusqlite::Result<T>
where
    E: std::error::Error + Send + Sync + 'static,
{
    let value: String = row.get(index)?;
    parse(&value).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, Box::new(e))
    })
}

/// SQLite has signed integers only; serials are at most `SERIAL_MAX`.
fn read_serial(row: &Row, index: usize) -> rusqlite::Result<u64> {
    let value: i64 = row.get(index)?;
    u64::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(index, value))
}

fn sql_serial(serial: u64) -> Result<i64> {
    i64::try_from(serial).map_err(AppError::internal)
}

const AGENT_COLUMNS: &str =
    "agent_pk, room_id, pc_name, state, membership_doc, last_ip, first_seen_ms, agent_ver, \
     base_serial, seat_x, seat_y, last_seen_ms";

fn agent_row(row: &Row) -> rusqlite::Result<AgentRow> {
    let doc: Option<String> = row.get(4)?;
    let ip: Option<String> = row.get(5)?;
    Ok(AgentRow {
        agent_pk: text(row, 0, |s| Pk::new(s))?,
        room_id: text(row, 1, Uuid::parse_str)?,
        pc_name: row.get(2)?,
        state: row.get(3)?,
        membership_doc: doc.and_then(|d| serde_json::from_str(&d).ok()),
        last_ip: ip.and_then(|ip| ip.parse().ok()),
        first_seen_ms: row.get(6)?,
        last_seen_ms: row.get(11)?,
        agent_ver: row.get(7)?,
        base_serial: read_serial(row, 8)?,
        seat: row.get::<_, Option<i64>>(9)?.zip(row.get(10)?),
    })
}

fn insert_room(c: &Connection, room: &RoomDoc, doc: &SignedDoc) -> Result<()> {
    c.execute(
        "INSERT INTO rooms (room_id, name, doc, created_ms) VALUES (?1, ?2, ?3, ?4)",
        params![
            room.room_id.to_string(),
            room.room_name,
            serde_json::to_string(doc)?,
            room.created_ms
        ],
    )?;
    insert_policy(c, room.room_id, &new_draft())
}

fn update_room(c: &Connection, room: &RoomDoc, doc: &SignedDoc) -> Result<usize> {
    Ok(c.execute(
        "UPDATE rooms SET name = ?2, doc = ?3, hidden = 0 WHERE room_id = ?1",
        params![
            room.room_id.to_string(),
            room.room_name,
            serde_json::to_string(doc)?
        ],
    )?)
}

/// Every room has a draft.
fn insert_policy(c: &Connection, room_id: Uuid, draft: &PolicySettings) -> Result<()> {
    c.execute(
        "INSERT INTO policies (room_id, draft, updated_ms) VALUES (?1, ?2, ?3)",
        params![room_id.to_string(), serde_json::to_string(draft)?, now_ms()],
    )?;
    Ok(())
}

fn switch_org(tx: &Connection, new: &Switch) -> Result<()> {
    tx.execute("DELETE FROM permits", [])?;
    for (permit, doc) in new.permits {
        insert_permit(tx, permit, doc, false)?;
    }
    tx.execute(
        "UPDATE policies SET published_serial = 0, published_doc = NULL",
        [],
    )?;
    for (room_id, serial, doc) in new.policies {
        tx.execute(
            "UPDATE policies SET published_serial = ?2, published_doc = ?3 WHERE room_id = ?1",
            params![
                room_id.to_string(),
                sql_serial(*serial)?,
                serde_json::to_string(doc)?
            ],
        )?;
    }
    tx.execute(
        "UPDATE agents SET base_serial = 0, membership_doc = NULL",
        [],
    )?;
    for (pk, doc) in new.memberships {
        tx.execute(
            "UPDATE agents SET membership_doc = ?2 WHERE agent_pk = ?1",
            params![pk.as_str(), serde_json::to_string(doc)?],
        )?;
    }
    // The serials too: whoever has stolen the key may have used up all of them.
    tx.execute(
        "DELETE FROM meta WHERE key LIKE 'roster%' OR key LIKE 'revocations%'
         OR key LIKE 'policy_known%' OR key LIKE 'policy_foreign%'
         OR key IN (?1, ?2)",
        [M_ROOM_SYNC, M_FORMER_PERMIT],
    )?;
    set_meta(tx, M_FORMER_ORG, new.former)?;
    set_meta(tx, M_ORG_PK, new.org_pk.as_str())
}

fn insert_my_permit(tx: &Connection, permit: &PermitDoc, doc: &SignedDoc) -> Result<()> {
    tx.execute("UPDATE permits SET mine = 0", [])?;
    insert_permit(tx, permit, doc, true)
}

fn insert_permit(c: &Connection, permit: &PermitDoc, doc: &SignedDoc, mine: bool) -> Result<()> {
    c.execute(
        "INSERT INTO permits (serial, holder_pk, holder_name, roles, rooms, not_before_ms,
         not_after_ms, doc, mine) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT (serial) DO UPDATE SET mine = excluded.mine",
        params![
            permit.serial.to_string(),
            permit.holder_pk.as_str(),
            permit.holder_name,
            serde_json::to_string(&permit.roles)?,
            serde_json::to_string(&permit.rooms)?,
            permit.not_before_ms,
            permit.not_after_ms,
            serde_json::to_string(doc)?,
            mine,
        ],
    )?;
    Ok(())
}

fn insert_student(c: &Connection, s: &StudentRow) -> Result<()> {
    let (salt, hash) = s.pin.clone().unzip();
    c.execute(
        "INSERT INTO students (student_id, name, class, pin_salt, pin_hash, active)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            s.student_id.to_string(),
            s.name,
            s.class,
            salt,
            hash,
            s.active
        ],
    )?;
    Ok(())
}

fn insert_seat(c: &Connection, class: &str, pk: &Pk, student: Uuid) -> Result<()> {
    c.execute(
        "INSERT INTO seats (class, agent_pk, student_id) VALUES (?1, ?2, ?3)",
        params![class, pk.as_str(), student.to_string()],
    )?;
    Ok(())
}

fn meta(c: &Connection, key: &str) -> Result<Option<String>> {
    Ok(
        c.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?,
    )
}

fn set_meta(c: &Connection, key: &str, value: &str) -> Result<()> {
    c.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}

/// Hash of every list by its name, by computer.
pub type ListSync = BTreeMap<String, BTreeMap<String, String>>;
/// Hash of the last room document that every computer accepted.
pub type RoomSync = BTreeMap<String, String>;
/// Serial of the list of revoked permits that every computer keeps.
pub type RevocationsSync = BTreeMap<String, u64>;
/// Serial of the roster that every computer keeps.
pub type RosterSync = BTreeMap<String, u64>;

/// Everything that `org_create` and `org_restore` write, in one transaction.
pub struct NewOrg<'a> {
    pub org_pk: &'a Pk,
    pub org_name: &'a str,
    pub my_name: &'a str,
    pub permit: (&'a PermitDoc, &'a SignedDoc),
    pub rooms: Vec<(RoomDoc, SignedDoc)>,
    pub agents: Vec<AgentRow>,
    pub extra: Extra,
}

/// The rest of a backup (8.7). The rooms have their policies already.
#[derive(Default)]
pub struct Extra {
    /// The last value: revoked.
    pub permits: Vec<(PermitDoc, SignedDoc, bool)>,
    pub policies: Vec<(Uuid, PolicyRow)>,
    pub templates: Vec<TemplateRow>,
    pub students: Vec<StudentRow>,
    pub seats: Seats,
    pub lessons: Vec<KeptLesson>,
    pub meta: Vec<(String, String)>,
}

impl Extra {
    fn insert(&self, tx: &Connection) -> Result<()> {
        for (permit, doc, revoked) in &self.permits {
            insert_permit(tx, permit, doc, false)?;
            tx.execute(
                "UPDATE permits SET revoked = ?2 WHERE serial = ?1",
                params![permit.serial.to_string(), revoked],
            )?;
        }
        for (room_id, row) in &self.policies {
            let published = row.published.as_ref();
            tx.execute(
                "UPDATE policies SET draft = ?2, published_serial = ?3, published_doc = ?4
                 WHERE room_id = ?1",
                params![
                    room_id.to_string(),
                    serde_json::to_string(&row.draft)?,
                    sql_serial(published.map_or(0, |p| p.serial))?,
                    published
                        .map(|p| serde_json::to_string(&p.doc))
                        .transpose()?
                ],
            )?;
        }
        for t in &self.templates {
            tx.execute(
                "INSERT INTO templates (template_id, name, layer, doc, updated_ms, extra)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    t.template_id.to_string(),
                    t.name,
                    serde_json::to_string(&t.layer)?,
                    serde_json::to_string(&t.doc)?,
                    t.updated_ms,
                    serde_json::to_string(&t.extra)?
                ],
            )?;
        }
        for student in &self.students {
            insert_student(tx, student)?;
        }
        for (class, pcs) in &self.seats {
            for (pk, id) in pcs {
                insert_seat(tx, class, pk, *id)?;
            }
        }
        for (key, value) in &self.meta {
            set_meta(tx, key, value)?;
        }
        for lesson in &self.lessons {
            tx.execute(
                "INSERT INTO lessons (lesson_id, room_id, class, started_ms, ended_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    lesson.lesson_id.to_string(),
                    lesson.room_id.to_string(),
                    lesson.class,
                    lesson.started_ms,
                    lesson.ended_ms
                ],
            )?;
            for a in &lesson.attendance {
                tx.execute(
                    "INSERT INTO attendance
                     (lesson_id, student_id, agent_pk, ts_ms, present, marked)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        lesson.lesson_id.to_string(),
                        a.student_id.to_string(),
                        a.agent_pk,
                        a.ts_ms,
                        a.present,
                        a.marked
                    ],
                )?;
            }
        }
        Ok(())
    }
}

/// A lesson with a class: the history of the attendance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptLesson {
    pub lesson_id: Uuid,
    pub room_id: Uuid,
    pub class: String,
    pub started_ms: i64,
    pub ended_ms: Option<i64>,
    pub attendance: Vec<KeptAttendance>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptAttendance {
    pub student_id: Uuid,
    /// Empty: no computer.
    pub agent_pk: String,
    pub ts_ms: i64,
    pub present: bool,
    pub marked: bool,
}

/// The organization has another key: nothing that the old one has signed is of use any more.
pub struct Switch<'a> {
    pub org_pk: &'a Pk,
    /// The permits of the others.
    pub permits: &'a [(PermitDoc, SignedDoc)],
    /// Published policies with their serials.
    pub policies: &'a [(Uuid, u64, SignedDoc)],
    pub memberships: &'a [(Pk, SignedDoc)],
    /// For [`M_FORMER_ORG`].
    pub former: &'a str,
}

/// What a new permit of this application brings, in one transaction.
pub struct NewPermit<'a> {
    pub permit: (&'a PermitDoc, &'a SignedDoc),
    /// Signed again with the permit.
    pub templates: &'a [(Uuid, SignedDoc)],
    /// Everything that the permit opens. Empty: nothing has changed.
    pub rooms: &'a [(RoomDoc, SignedDoc)],
    pub agents: &'a [AgentRow],
    pub switch: Option<Switch<'a>>,
}

pub struct PermitRow {
    pub doc: SignedDoc,
    pub permit: PermitDoc,
    pub mine: bool,
    pub revoked: bool,
}

/// Highest policy that another administrator published for a room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignPolicy {
    pub serial: u64,
    /// Who signed it.
    pub name: String,
    /// Permit of the signer; `None`: the organization key.
    pub permit: Option<Uuid>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            // FULL: a permit that went out must not be forgotten when the power goes off.
            // What is deleted must not stay in the file: it is about children.
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA busy_timeout=5000;
             PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        let read = Connection::open(path)?;
        read.execute_batch("PRAGMA busy_timeout=5000; PRAGMA query_only=ON;")?;
        let db = Self {
            write: Mutex::new(conn),
            read: Mutex::new(read),
        };
        db.migrate(path)?;
        // Reports ask for one kind of a period (5.8.5).
        db.conn()
            .execute_batch("CREATE INDEX IF NOT EXISTS events_kind_ts ON events (kind, ts_ms);")?;
        Ok(db)
    }

    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.write.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Only for long questions, such as the reports: the lesson does not wait for them.
    pub fn read(&self) -> MutexGuard<'_, Connection> {
        self.read.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the whole file, seconds for a large one, with a connection of its own.
    pub fn check(&self) -> Result<()> {
        let Some(path) = self.read().path().map(PathBuf::from) else {
            return Ok(());
        };
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let found: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        if found != "ok" {
            damaged(&found);
        }
        Ok(())
    }

    /// The deleted rows leave the files. `rebuild`: the application has time to write a file
    /// that is mostly empty again.
    pub fn shrink(&self, rebuild: bool) -> Result<()> {
        let conn = self.conn();
        let pages = |name: &str| {
            let sql = format!("PRAGMA {name}");
            conn.query_row(&sql, [], |r| r.get::<_, i64>(0))
        };
        let free = pages("freelist_count")?;
        if rebuild && free > SHRINK_PAGES && free * 2 > pages("page_count")? {
            conn.execute_batch("VACUUM")?;
        }
        Ok(conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?)
    }

    fn migrate(&self, path: &Path) -> Result<()> {
        let done: usize = match self.meta(M_SCHEMA)? {
            Some(v) => v.parse().map_err(AppError::internal)?,
            None => 0,
        };
        if done > MIGRATIONS.len() {
            // An old application would write into tables whose meaning it does not know.
            return Err(AppError::new("db_newer"));
        }
        let mut conn = self.conn();
        if (1..MIGRATIONS.len()).contains(&done) {
            keep_copy(&conn, path);
        }
        let tx = conn.transaction()?;
        for block in MIGRATIONS.iter().skip(done) {
            tx.execute_batch(block)?;
        }
        if done < 2 {
            let ids: Vec<Uuid> = tx
                .prepare("SELECT room_id FROM rooms")?
                .query_map([], |row| text(row, 0, Uuid::parse_str))?
                .collect::<rusqlite::Result<_>>()?;
            for id in ids {
                insert_policy(&tx, id, &PolicySettings::default())?;
            }
        }
        if done < MIGRATIONS.len() {
            set_meta(&tx, M_SCHEMA, &MIGRATIONS.len().to_string())?;
        }
        Ok(tx.commit()?)
    }

    // ---- meta and audit ----

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        meta(&self.conn(), key)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        set_meta(&self.conn(), key, value)
    }

    fn meta_ms(&self, key: &str) -> Result<i64> {
        Ok(self.meta(key)?.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    /// Rooms or computers changed: the last backup is out of date.
    pub fn mark_changed(&self) -> Result<()> {
        // Strictly after the backup and the last change, even within the same millisecond.
        let before = self.meta_ms(M_BACKUP_MS)?.max(self.changed_ms()?);
        self.set_meta(M_CHANGED_MS, &now_ms().max(before + 1).to_string())
    }

    pub fn changed_ms(&self) -> Result<i64> {
        self.meta_ms(M_CHANGED_MS)
    }

    /// `seen`: `changed_ms` before the content was read. Whatever changed after it may be
    /// missing in the file, so the file is out of date at once.
    pub fn mark_backup(&self, seen: i64) -> Result<()> {
        let conn = self.conn();
        let changed = meta(&conn, M_CHANGED_MS)?.and_then(|v| v.parse().ok());
        let changed: i64 = changed.unwrap_or(0);
        let at = if changed == seen {
            now_ms().max(changed)
        } else {
            changed - 1
        };
        set_meta(&conn, M_BACKUP_MS, &at.to_string())
    }

    /// Also a backup older than 30 days (8.7.3).
    pub fn backup_stale(&self) -> Result<bool> {
        let saved = self.meta_ms(M_BACKUP_MS)?;
        let old = saved > 0 && now_ms() - saved > BACKUP_DAYS * 86_400_000;
        Ok(old || self.meta_ms(M_CHANGED_MS)? > saved)
    }

    pub fn backup_info(&self) -> Result<BackupInfo> {
        let saved = self.meta_ms(M_BACKUP_MS)?;
        let changed = self.meta_ms(M_CHANGED_MS)? > saved;
        let (policies, permits) = self.conn().query_row(
            "SELECT COUNT(DISTINCT CASE WHEN action = 'policy_publish' THEN target END),
               COUNT(DISTINCT CASE WHEN action LIKE 'permit_%' THEN COALESCE(detail, id) END)
             FROM audit WHERE ts_ms > ?1",
            [saved],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(BackupInfo {
            saved_ms: (saved > 0).then_some(saved),
            changed,
            policies,
            permits,
        })
    }

    pub fn audit(&self, action: &str, target: Option<&str>, detail: Option<&str>) -> Result<()> {
        self.conn().execute(
            "INSERT INTO audit (ts_ms, action, target, detail, who)
             VALUES (?1, ?2, ?3, ?4, (SELECT value FROM meta WHERE key = ?5))",
            params![now_ms(), action, target, detail, M_MY_NAME],
        )?;
        Ok(())
    }

    /// The names and the actions that the audit has.
    pub fn audit_choices(&self) -> Result<(Vec<String>, Vec<String>)> {
        let conn = self.conn();
        let all = |column: &str| -> rusqlite::Result<Vec<String>> {
            let sql = format!(
                "SELECT DISTINCT {column} FROM audit WHERE {column} <> '' ORDER BY {column}"
            );
            conn.prepare(&sql)?.query_map([], |r| r.get(0))?.collect()
        };
        Ok((all("who")?, all("action")?))
    }

    /// Newest first. The names of the targets are looked up: the audit has none.
    pub fn audit_page(&self, filter: &AuditFilter, limit: u32) -> Result<Vec<AuditRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT u.id, u.ts_ms, u.action, COALESCE(
               (SELECT pc_name FROM agents WHERE agent_pk = u.target),
               (SELECT name FROM rooms WHERE room_id = u.target),
               (SELECT name FROM students WHERE student_id = u.target),
               (SELECT class FROM lessons WHERE lesson_id = u.target),
               (SELECT title FROM quiz_runs WHERE run_id = u.target), u.target), u.detail, u.who
             FROM audit u WHERE (?1 IS NULL OR u.id < ?1) AND (?2 IS NULL OR u.who = ?2)
               AND (?3 IS NULL OR u.action = ?3) AND (?4 IS NULL OR u.ts_ms >= ?4)
               AND (?5 IS NULL OR u.ts_ms < ?5) ORDER BY u.id DESC LIMIT ?6",
        )?;
        let args = params![
            filter.before,
            filter.who,
            filter.action,
            filter.from_ms,
            filter.to_ms,
            limit
        ];
        let rows = stmt.query_map(args, |row| {
            Ok(AuditRow {
                id: row.get(0)?,
                ts_ms: row.get(1)?,
                action: row.get(2)?,
                target: row.get(3)?,
                detail: row.get(4)?,
                who: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Computers that this application has frozen before.
    pub fn frozen_before(&self) -> Result<HashSet<Pk>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT DISTINCT target FROM audit
             WHERE action = 'freeze_set' AND json_extract(detail, '$.mode') = 'frozen'",
        )?;
        let rows = stmt.query_map([], |row| text(row, 0, |s| Pk::new(s)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    #[cfg(test)]
    pub fn audit_rows(&self, action: &str) -> Vec<(String, String)> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT target, detail FROM audit WHERE action = ?1 ORDER BY id")
            .unwrap();
        let rows = stmt.query_map([action], |r| Ok((r.get(0)?, r.get(1)?)));
        rows.unwrap().map(rusqlite::Result::unwrap).collect()
    }

    #[cfg(test)]
    pub fn audit_actions(&self) -> Vec<String> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT action FROM audit ORDER BY id")
            .unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.map(rusqlite::Result::unwrap).collect()
    }

    // ---- organization ----

    pub fn create_org(&self, org: &NewOrg) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let (permit, doc) = org.permit;
        insert_my_permit(&tx, permit, doc)?;
        for (room, doc) in &org.rooms {
            insert_room(&tx, room, doc)?;
        }
        for a in &org.agents {
            let doc = a.membership_doc.as_ref().map(serde_json::to_string);
            tx.execute(
                "INSERT INTO agents (agent_pk, room_id, pc_name, state, membership_doc,
                 seat_x, seat_y) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    a.agent_pk.as_str(),
                    a.room_id.to_string(),
                    a.pc_name,
                    a.state,
                    doc.transpose()?,
                    a.seat.map(|(x, _)| x),
                    a.seat.map(|(_, y)| y)
                ],
            )?;
        }
        org.extra.insert(&tx)?;
        set_meta(&tx, M_ORG_NAME, org.org_name)?;
        set_meta(&tx, M_MY_NAME, org.my_name)?;
        set_meta(&tx, M_ORG_PK, org.org_pk.as_str())?;
        Ok(tx.commit()?)
    }

    /// Replaces the permit of this application. The templates signed with it go to every
    /// computer again.
    pub fn replace_my_permit(&self, new: &NewPermit) -> Result<()> {
        let (permit, doc) = new.permit;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if let Some(switch) = &new.switch {
            switch_org(&tx, switch)?;
        }
        insert_my_permit(&tx, permit, doc)?;
        for (id, doc) in new.templates {
            tx.execute(
                "UPDATE templates SET doc = ?2, updated_ms = MAX(?3, updated_ms + 1)
                 WHERE template_id = ?1",
                params![id.to_string(), serde_json::to_string(doc)?, now_ms()],
            )?;
        }
        tx.execute("DELETE FROM template_sync", [])?;
        if !new.rooms.is_empty() {
            // What the file does not name any more has been removed there. A computer that was
            // approved after the file was written comes back with its proof.
            tx.execute("UPDATE rooms SET hidden = 1", [])?;
            let named: Vec<&str> = new.agents.iter().map(|a| a.agent_pk.as_str()).collect();
            tx.execute(
                "UPDATE agents SET state = 'removed', membership_doc = NULL
                 WHERE state = 'active'
                 AND agent_pk NOT IN (SELECT value FROM json_each(?1))",
                [serde_json::to_string(&named)?],
            )?;
        }
        for (room, doc) in new.rooms {
            if update_room(&tx, room, doc)? == 0 {
                insert_room(&tx, room, doc)?;
            }
        }
        for a in new.agents {
            tx.execute(
                "INSERT INTO agents (agent_pk, room_id, pc_name, state) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (agent_pk) DO UPDATE SET
                 base_serial = CASE WHEN room_id = excluded.room_id THEN base_serial ELSE 0 END,
                 room_id = excluded.room_id, pc_name = excluded.pc_name, state = excluded.state",
                params![
                    a.agent_pk.as_str(),
                    a.room_id.to_string(),
                    a.pc_name,
                    a.state
                ],
            )?;
        }
        set_meta(&tx, M_MY_NAME, &permit.holder_name)?;
        Ok(tx.commit()?)
    }

    pub fn insert_permit(&self, permit: &PermitDoc, doc: &SignedDoc) -> Result<()> {
        insert_permit(&self.conn(), permit, doc, false)
    }

    pub fn delete_permit(&self, serial: Uuid) -> Result<()> {
        let sql = "DELETE FROM permits WHERE serial = ?1";
        self.conn().execute(sql, [serial.to_string()])?;
        Ok(())
    }

    /// A new list of revoked permits and what it says about the ones we know.
    pub fn set_revocations(
        &self,
        serial: u64,
        doc: &SignedDoc,
        revoked: &[Uuid],
        extra: &[Uuid],
    ) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for id in revoked {
            let sql = "UPDATE permits SET revoked = 1 WHERE serial = ?1";
            tx.execute(sql, [id.to_string()])?;
        }
        set_meta(&tx, M_REVOCATIONS_SERIAL, &serial.to_string())?;
        set_meta(&tx, M_REVOCATIONS_DOC, &serde_json::to_string(doc)?)?;
        set_meta(&tx, M_REVOCATIONS_EXTRA, &serde_json::to_string(extra)?)?;
        Ok(tx.commit()?)
    }

    pub fn revocations_sync(&self) -> Result<RevocationsSync> {
        self.change_map(M_REVOCATIONS_SYNC, |_| {})
    }

    pub fn revocations_seen(&self, pk: &Pk, serial: u64) -> Result<()> {
        self.change_map(M_REVOCATIONS_SYNC, |sync: &mut RevocationsSync| {
            sync.insert(pk.to_string(), serial);
        })?;
        Ok(())
    }

    /// In the order in which they were issued.
    pub fn permits(&self) -> Result<Vec<PermitRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT doc, mine, revoked FROM permits ORDER BY rowid")?;
        let rows = stmt.query_map([], |row| {
            let doc: SignedDoc = text(row, 0, |s| serde_json::from_str(s))?;
            Ok((doc, row.get(1)?, row.get(2)?))
        })?;
        rows.map(|row| {
            let (doc, mine, revoked) = row?;
            Ok(PermitRow {
                permit: doc.payload()?,
                doc,
                mine,
                revoked,
            })
        })
        .collect()
    }

    /// The permit of this application.
    pub fn my_permit(&self) -> Result<Option<SignedDoc>> {
        let doc: Option<String> = self
            .conn()
            .query_row("SELECT doc FROM permits WHERE mine = 1", [], |r| r.get(0))
            .optional()?;
        Ok(doc.map(|d| serde_json::from_str(&d)).transpose()?)
    }

    // ---- rooms ----

    pub fn rooms(&self) -> Result<Vec<RoomRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT room_id, name, doc,
             (SELECT COUNT(*) FROM agents a WHERE a.room_id = r.room_id AND a.state = 'active')
             FROM rooms r WHERE NOT hidden ORDER BY sort, created_ms, room_id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(RoomRow {
                room_id: text(row, 0, Uuid::parse_str)?,
                name: row.get(1)?,
                doc: text(row, 2, |s| serde_json::from_str(s))?,
                active: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn hidden_rooms(&self) -> Result<Vec<Uuid>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT room_id FROM rooms WHERE hidden")?;
        let rows = stmt.query_map([], |row| text(row, 0, Uuid::parse_str))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn room(&self, room_id: Uuid) -> Result<RoomRow> {
        self.rooms()?
            .into_iter()
            .find(|r| r.room_id == room_id)
            .ok_or_else(|| AppError::new("not_found"))
    }

    pub fn insert_room(&self, room: &RoomDoc, doc: &SignedDoc) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        insert_room(&tx, room, doc)?;
        Ok(tx.commit()?)
    }

    /// The recovery key and every room that names it now.
    pub fn set_recovery(&self, pk: &Pk, rooms: &[(RoomDoc, SignedDoc)]) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        set_meta(&tx, M_RECOVERY_PK, pk.as_str())?;
        for (room, doc) in rooms {
            update_room(&tx, room, doc)?;
        }
        Ok(tx.commit()?)
    }

    pub fn update_room(&self, room: &RoomDoc, doc: &SignedDoc) -> Result<()> {
        update_room(&self.conn(), room, doc)?;
        Ok(())
    }

    /// Deletes a room without active computers, together with its other rows.
    pub fn delete_room(&self, room_id: Uuid) -> Result<()> {
        let id = room_id.to_string();
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let active: i64 = tx.query_row(
            "SELECT COUNT(*) FROM agents WHERE room_id = ?1 AND state = 'active'",
            [&id],
            |r| r.get(0),
        )?;
        if active > 0 {
            return Err(AppError::new("room_in_use").with("count", active));
        }
        for table in ["events", "template_sync", "seats"] {
            tx.execute(
                &format!(
                    "DELETE FROM {table} WHERE agent_pk IN
                     (SELECT agent_pk FROM agents WHERE room_id = ?1)"
                ),
                [&id],
            )?;
        }
        for table in ["attendance", "quiz_runs"] {
            tx.execute(
                &format!(
                    "DELETE FROM {table} WHERE lesson_id IN
                     (SELECT lesson_id FROM lessons WHERE room_id = ?1)"
                ),
                [&id],
            )?;
        }
        tx.execute("DELETE FROM events WHERE room_id = ?1", [&id])?;
        tx.execute("DELETE FROM lessons WHERE room_id = ?1", [&id])?;
        tx.execute("DELETE FROM agents WHERE room_id = ?1", [&id])?;
        tx.execute("DELETE FROM policies WHERE room_id = ?1", [&id])?;
        let keys = foreign_keys(room_id).into_iter().chain(known_keys(room_id));
        let own = [
            scan_key,
            last_class_key,
            room_classes_key,
            room_roster_key,
            wallpaper_key,
        ];
        for key in keys.chain(own.map(|key| key(room_id))) {
            tx.execute("DELETE FROM meta WHERE key = ?1", [key])?;
        }
        if tx.execute("DELETE FROM rooms WHERE room_id = ?1", [&id])? == 0 {
            return Err(AppError::new("not_found"));
        }
        Ok(tx.commit()?)
    }

    // ---- agents ----

    pub fn agents(&self) -> Result<Vec<AgentRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!("SELECT {AGENT_COLUMNS} FROM agents"))?;
        let rows = stmt.query_map([], agent_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn agent(&self, pk: &Pk) -> Result<AgentRow> {
        self.find_agent(pk)?
            .ok_or_else(|| AppError::new("not_found"))
    }

    pub fn find_agent(&self, pk: &Pk) -> Result<Option<AgentRow>> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {AGENT_COLUMNS} FROM agents WHERE agent_pk = ?1"),
                [pk.as_str()],
                agent_row,
            )
            .optional()?)
    }

    pub fn insert_agent(&self, pk: &Pk, room_id: Uuid, name: &str, state: &str) -> Result<()> {
        self.conn().execute(
            "INSERT INTO agents (agent_pk, room_id, pc_name, state, first_seen_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![pk.as_str(), room_id.to_string(), name, state, now_ms()],
        )?;
        Ok(())
    }

    pub fn agent_seen(&self, pk: &Pk, ip: Ipv4Addr) -> Result<()> {
        self.conn().execute(
            "UPDATE agents SET last_ip = ?2, last_seen_ms = ?3 WHERE agent_pk = ?1",
            params![pk.as_str(), ip.to_string(), now_ms()],
        )?;
        Ok(())
    }

    /// Only from a connection, which proves the key: updates depend on it (V12S-03).
    pub fn set_agent_ver(&self, pk: &Pk, ver: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE agents SET agent_ver = ?2 WHERE agent_pk = ?1 AND agent_ver IS NOT ?2",
            params![pk.as_str(), ver],
        )?;
        Ok(())
    }

    /// Room, state and name together. The computer may have lost its policy and its lists on
    /// the way.
    pub fn move_agent(&self, pk: &Pk, room_id: Uuid, state: &str, name: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        forget_sync(&tx, pk)?;
        tx.execute(
            "UPDATE agents SET room_id = ?2, state = ?3, pc_name = ?4, base_serial = 0
             WHERE agent_pk = ?1",
            params![pk.as_str(), room_id.to_string(), state, name],
        )?;
        Ok(tx.commit()?)
    }

    pub fn approve_agent(&self, pk: &Pk, name: &str, doc: &SignedDoc) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        forget_sync(&tx, pk)?;
        tx.execute(
            "UPDATE agents SET state = 'active', pc_name = ?2, membership_doc = ?3
             WHERE agent_pk = ?1",
            params![pk.as_str(), name, serde_json::to_string(doc)?],
        )?;
        Ok(tx.commit()?)
    }

    // ---- category lists on the computers (5.4.8) ----

    /// Changes a map that is stored as text; returns it.
    fn change_map<T>(&self, key: &str, change: impl FnOnce(&mut T)) -> Result<T>
    where
        T: Serialize + DeserializeOwned + Default + Clone + PartialEq,
    {
        change_map(&self.conn(), key, change)
    }

    /// Hashes of the lists that every computer has. Computers that `keep` refuses are
    /// forgotten.
    pub fn list_sync(&self, keep: impl Fn(&str) -> bool) -> Result<ListSync> {
        self.change_map(M_LIST_SYNC, |sync: &mut ListSync| {
            sync.retain(|pk, _| keep(pk));
        })
    }

    pub fn list_sent(&self, pk: &Pk, name: &str, sha256: &str) -> Result<()> {
        self.change_map(M_LIST_SYNC, |sync: &mut ListSync| {
            let lists = sync.entry(pk.to_string()).or_default();
            lists.insert(name.to_owned(), sha256.to_owned());
        })?;
        Ok(())
    }

    pub fn room_sync(&self) -> Result<RoomSync> {
        self.change_map(M_ROOM_SYNC, |_| {})
    }

    pub fn room_sent(&self, pk: &Pk, sha256: &str) -> Result<()> {
        self.change_map(M_ROOM_SYNC, |sync: &mut RoomSync| {
            sync.insert(pk.to_string(), sha256.to_owned());
        })?;
        Ok(())
    }

    pub fn roster_sync(&self) -> Result<RosterSync> {
        self.change_map(M_ROSTER_SYNC, |_| {})
    }

    pub fn roster_sent(&self, pk: &Pk, serial: u64) -> Result<()> {
        self.change_map(M_ROSTER_SYNC, |sync: &mut RosterSync| {
            sync.insert(pk.to_string(), serial);
        })?;
        Ok(())
    }

    /// Stores `n` unless the stored number is larger already; in one statement.
    pub fn raise_meta(&self, key: &str, n: u64) -> Result<()> {
        self.conn().execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET
             value = CAST(MAX(CAST(value AS INTEGER), CAST(excluded.value AS INTEGER)) AS TEXT)",
            params![key, n.to_string()],
        )?;
        Ok(())
    }

    /// Another administrator has published a document with the serial of ours.
    fn is_twin(&self, room_id: Uuid, kept: &Kept) -> Result<bool> {
        Ok(self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM policies WHERE room_id = ?1 AND published_serial = ?2
             AND substr(json_extract(published_doc, '$.sig'), 1, length(?3)) <> ?3)",
            params![
                room_id.to_string(),
                sql_serial(kept.policy)?,
                kept.policy_id
            ],
            |row| row.get(0),
        )?)
    }

    /// What the computer says about its documents. One that lost them gets them again.
    pub fn set_kept(&self, pk: &Pk, room_id: Uuid, known: u64, kept: &Kept) -> Result<()> {
        if kept.policy <= SERIAL_MAX {
            // Our serial with another document: the computer still needs ours.
            let twin = !kept.policy_id.is_empty() && self.is_twin(room_id, kept)?;
            let policy = kept.policy - u64::from(twin);
            if known != policy {
                self.set_base_serial(pk, room_id, policy)?;
            }
        }
        self.roster_sent(pk, kept.roster)?;
        // A newer roster of another application: ours has to be published again.
        self.raise_meta(M_ROSTER_SERIAL, kept.roster.min(SERIAL_MAX))?;
        self.revocations_seen(pk, kept.revocations)?;
        if !kept.lists_missing.is_empty() {
            self.change_map(M_LIST_SYNC, |sync: &mut ListSync| {
                if let Some(lists) = sync.get_mut(pk.as_str()) {
                    lists.retain(|name, _| !kept.lists_missing.contains(name));
                }
            })?;
        }
        Ok(())
    }

    pub fn set_agent_state(&self, pk: &Pk, state: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE agents SET state = ?2 WHERE agent_pk = ?1",
            [pk.as_str(), state],
        )?;
        Ok(())
    }

    pub fn set_agent_seat(&self, pk: &Pk, (x, y): (i64, i64)) -> Result<()> {
        self.conn().execute(
            "UPDATE agents SET seat_x = ?2, seat_y = ?3 WHERE agent_pk = ?1",
            params![pk.as_str(), x, y],
        )?;
        Ok(())
    }

    pub fn rename_agent(&self, pk: &Pk, name: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE agents SET pc_name = ?2 WHERE agent_pk = ?1",
            [pk.as_str(), name],
        )?;
        Ok(())
    }

    // ---- policies ----

    pub fn policy(&self, room_id: Uuid) -> Result<PolicyRow> {
        self.conn()
            .query_row(
                "SELECT draft, published_serial, published_doc FROM policies WHERE room_id = ?1",
                [room_id.to_string()],
                |row| {
                    let doc: Option<String> = row.get(2)?;
                    let serial = read_serial(row, 1)?;
                    Ok(PolicyRow {
                        draft: text(row, 0, |s| serde_json::from_str(s))?,
                        published: match doc {
                            Some(_) => Some(Published {
                                serial,
                                doc: text(row, 2, |s| serde_json::from_str(s))?,
                            }),
                            None => None,
                        },
                    })
                },
            )
            .optional()?
            .ok_or_else(|| AppError::new("not_found"))
    }

    pub fn published_serial(&self, room_id: Uuid) -> Result<u64> {
        let serial = self
            .conn()
            .query_row(
                "SELECT published_serial FROM policies WHERE room_id = ?1",
                [room_id.to_string()],
                |row| read_serial(row, 0),
            )
            .optional()?;
        Ok(serial.unwrap_or(0))
    }

    /// Serial of the policy that a computer of the room told; it is never published from here.
    pub fn known_serial(&self, room_id: Uuid) -> Result<u64> {
        let [serial, _] = known_keys(room_id);
        Ok(self
            .meta(&serial)?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0))
    }

    pub fn known_policy(&self, room_id: Uuid) -> Result<Option<SignedDoc>> {
        let [_, doc] = known_keys(room_id);
        let text = self.meta(&doc)?;
        Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
    }

    pub fn set_known_policy(&self, room_id: Uuid, serial: u64, doc: &SignedDoc) -> Result<()> {
        let [key, doc_key] = known_keys(room_id);
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        set_meta(&tx, &doc_key, &serde_json::to_string(doc)?)?;
        set_meta(&tx, &key, &serial.to_string())?;
        Ok(tx.commit()?)
    }

    pub fn set_draft(&self, room_id: Uuid, draft: &PolicySettings) -> Result<()> {
        let changed = self.conn().execute(
            "UPDATE policies SET draft = ?2, updated_ms = ?3 WHERE room_id = ?1",
            params![room_id.to_string(), serde_json::to_string(draft)?, now_ms()],
        )?;
        if changed == 0 {
            return Err(AppError::new("not_found"));
        }
        Ok(())
    }

    /// `draft`: replaces the draft in the same step.
    pub fn set_published(
        &self,
        room_id: Uuid,
        serial: u64,
        doc: &SignedDoc,
        draft: Option<&PolicySettings>,
    ) -> Result<()> {
        self.conn().execute(
            "UPDATE policies SET published_serial = ?2, published_doc = ?3,
             draft = COALESCE(?4, draft) WHERE room_id = ?1",
            params![
                room_id.to_string(),
                sql_serial(serial)?,
                serde_json::to_string(doc)?,
                draft.map(serde_json::to_string).transpose()?
            ],
        )?;
        Ok(())
    }

    /// The room is checked too: the computer may have moved meanwhile.
    pub fn set_base_serial(&self, pk: &Pk, room_id: Uuid, serial: u64) -> Result<()> {
        self.conn().execute(
            "UPDATE agents SET base_serial = ?3 WHERE agent_pk = ?1 AND room_id = ?2",
            params![pk.as_str(), room_id.to_string(), sql_serial(serial)?],
        )?;
        Ok(())
    }

    pub fn foreign_policy(&self, room_id: Uuid) -> Result<Option<ForeignPolicy>> {
        let [serial, name, permit] = foreign_keys(room_id);
        let serial = self.meta(&serial)?;
        let Some(serial) = serial.and_then(|v| v.parse().ok()) else {
            return Ok(None);
        };
        Ok(Some(ForeignPolicy {
            serial,
            name: self.meta(&name)?.unwrap_or_default(),
            permit: self.meta(&permit)?.and_then(|v| v.parse().ok()),
        }))
    }

    pub fn raise_foreign_policy(&self, room_id: Uuid, new: &ForeignPolicy) -> Result<()> {
        let [serial, name, permit] = foreign_keys(room_id);
        // Several computers answer at the same time: the serial and the name stay together.
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let known = meta(&tx, &serial)?.and_then(|v| v.parse::<u64>().ok());
        if known.is_some_and(|known| known >= new.serial) {
            return Ok(());
        }
        set_meta(&tx, &name, &new.name)?;
        let id = new.permit.map(|id| id.to_string()).unwrap_or_default();
        set_meta(&tx, &permit, &id)?;
        set_meta(&tx, &serial, &new.serial.to_string())?;
        Ok(tx.commit()?)
    }

    // ---- templates ----

    /// Sorted by name.
    pub fn templates(&self) -> Result<Vec<TemplateRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT template_id, name, layer, doc, updated_ms, extra FROM templates ORDER BY name",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(TemplateRow {
                template_id: text(row, 0, Uuid::parse_str)?,
                name: row.get(1)?,
                layer: text(row, 2, |s| serde_json::from_str(s))?,
                doc: text(row, 3, |s| serde_json::from_str(s))?,
                updated_ms: row.get(4)?,
                extra: text(row, 5, |s| serde_json::from_str(s))?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn template(&self, id: Uuid) -> Result<TemplateRow> {
        self.templates()?
            .into_iter()
            .find(|t| t.template_id == id)
            .ok_or_else(|| AppError::new("not_found"))
    }

    /// Adds or replaces a template; the computers have to get it again.
    pub fn save_template(
        &self,
        id: Uuid,
        name: &str,
        layer: &Layer,
        doc: &SignedDoc,
        extra: &ExamExtra,
    ) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let key = id.to_string();
        tx.execute(
            "INSERT INTO templates (template_id, name, layer, doc, updated_ms, extra)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (template_id) DO UPDATE SET name = excluded.name,
             layer = excluded.layer, doc = excluded.doc, extra = excluded.extra,
             updated_ms = MAX(excluded.updated_ms, updated_ms + 1)",
            params![
                key,
                name,
                serde_json::to_string(layer)?,
                serde_json::to_string(doc)?,
                now_ms(),
                serde_json::to_string(extra)?
            ],
        )?;
        tx.execute("DELETE FROM template_sync WHERE template_id = ?1", [&key])?;
        Ok(tx.commit()?)
    }

    /// Returns the computers that have the template.
    pub fn delete_template(&self, id: Uuid) -> Result<Vec<Pk>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let key = id.to_string();
        let holders = tx
            .prepare("SELECT agent_pk FROM template_sync WHERE template_id = ?1")?
            .query_map([&key], |row| text(row, 0, |s| Pk::new(s)))?
            .collect::<rusqlite::Result<_>>()?;
        tx.execute("DELETE FROM template_sync WHERE template_id = ?1", [&key])?;
        if tx.execute("DELETE FROM templates WHERE template_id = ?1", [&key])? == 0 {
            return Err(AppError::new("not_found"));
        }
        tx.commit()?;
        Ok(holders)
    }

    /// `updated_ms` of the document that was sent: a newer one is still missing there.
    pub fn template_synced(&self, id: Uuid, pk: &Pk, updated_ms: i64) -> Result<()> {
        self.conn().execute(
            "INSERT OR REPLACE INTO template_sync (template_id, agent_pk, updated_ms)
             SELECT template_id, ?2, updated_ms FROM templates
             WHERE template_id = ?1 AND updated_ms = ?3",
            params![id.to_string(), pk.as_str(), updated_ms],
        )?;
        Ok(())
    }

    pub fn synced_templates(&self, pk: &Pk) -> Result<HashSet<Uuid>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT template_id FROM template_sync WHERE agent_pk = ?1")?;
        let rows = stmt.query_map([pk.as_str()], |row| text(row, 0, Uuid::parse_str))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- students ----

    /// Sorted by class, then by name.
    pub fn students(&self) -> Result<Vec<StudentRow>> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT student_id, name, class, pin_salt, pin_hash, active FROM students")?;
        let rows = stmt.query_map([], |row| {
            let salt: Option<String> = row.get(3)?;
            let hash: Option<String> = row.get(4)?;
            Ok(StudentRow {
                student_id: text(row, 0, Uuid::parse_str)?,
                name: row.get(1)?,
                class: row.get(2)?,
                pin: salt.zip(hash),
                active: row.get(5)?,
            })
        })?;
        let mut rows: Vec<StudentRow> = rows.collect::<rusqlite::Result<_>>()?;
        rows.sort_by(|a, b| {
            natural_cmp(&a.class, &b.class).then_with(|| natural_cmp(&a.name, &b.name))
        });
        Ok(rows)
    }

    pub fn student_name(&self, id: Uuid) -> Result<Option<String>> {
        let sql = "SELECT name FROM students WHERE student_id = ?1";
        let conn = self.conn();
        let name = conn.query_row(sql, [id.to_string()], |row| row.get(0));
        Ok(name.optional()?)
    }

    pub fn insert_student(&self, s: &StudentRow) -> Result<()> {
        insert_student(&self.conn(), s)?;
        self.mark_changed()
    }

    fn change_student(&self, sql: &str, id: Uuid, values: &[&dyn rusqlite::ToSql]) -> Result<()> {
        let key = id.to_string();
        let mut all: Vec<&dyn rusqlite::ToSql> = vec![&key];
        all.extend_from_slice(values);
        if self.conn().execute(sql, all.as_slice())? == 0 {
            return Err(AppError::new("not_found"));
        }
        self.mark_changed()
    }

    pub fn update_student(&self, id: Uuid, name: &str, class: &str) -> Result<()> {
        self.change_student(
            "UPDATE students SET name = ?2, class = ?3 WHERE student_id = ?1",
            id,
            &[&name, &class],
        )
    }

    pub fn set_student_active(&self, id: Uuid, active: bool) -> Result<()> {
        self.change_student(
            // One who has left needs no PIN.
            "UPDATE students SET active = ?2, pin_salt = CASE WHEN ?2 THEN pin_salt END,
             pin_hash = CASE WHEN ?2 THEN pin_hash END WHERE student_id = ?1",
            id,
            &[&active],
        )
    }

    /// All of them or none: the cards are shown once.
    pub fn set_student_pins(&self, pins: &[(Uuid, String, String)]) -> Result<()> {
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            for (id, salt, hash) in pins {
                tx.execute(
                    "UPDATE students SET pin_salt = ?2, pin_hash = ?3 WHERE student_id = ?1",
                    params![id.to_string(), salt, hash],
                )?;
            }
            tx.commit()?;
        }
        self.mark_changed()
    }

    pub fn insert_students(&self, students: &[StudentRow]) -> Result<()> {
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            for student in students {
                insert_student(&tx, student)?;
            }
            tx.commit()?;
        }
        self.mark_changed()
    }

    /// The active students of a class and their seats get another class. One that has students
    /// already is refused: nobody could tell them apart again.
    pub fn move_class(&self, from: &str, to: &str) -> Result<()> {
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let taken: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM students WHERE active AND class = ?1)",
                [to],
                |r| r.get(0),
            )?;
            if taken {
                return Err(AppError::new("class_in_use").with("class", to));
            }
            let moved = tx.execute(
                "UPDATE students SET class = ?2 WHERE active AND class = ?1",
                [from, to],
            )?;
            if moved == 0 {
                return Err(AppError::new("not_found"));
            }
            tx.execute("DELETE FROM seats WHERE class = ?1", [to])?;
            tx.execute("UPDATE seats SET class = ?2 WHERE class = ?1", [from, to])?;
            tx.commit()?;
        }
        self.mark_changed()
    }

    /// Nothing about the student is left here: only the number of the attendance rows changes.
    pub fn delete_student(&self, id: Uuid) -> Result<()> {
        let key = id.to_string();
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let who: Option<(String, String)> = tx
                .query_row(
                    "SELECT name, class FROM students WHERE student_id = ?1",
                    [&key],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (name, class) = who.ok_or_else(|| AppError::new("not_found"))?;
            for sql in [
                "DELETE FROM seats WHERE student_id = ?1",
                "DELETE FROM attendance WHERE student_id = ?1",
                // Their details hold the name.
                "DELETE FROM events WHERE kind IN ('login', 'logout', 'login_fail')
                 AND (student_id = ?1 OR CASE WHEN json_valid(detail)
                      THEN json_extract(detail, '$.student_id') END = ?1)",
                "UPDATE events SET student_id = NULL WHERE student_id = ?1",
                "DELETE FROM students WHERE student_id = ?1",
            ] {
                tx.execute(sql, [&key])?;
            }
            let runs: Vec<(String, String)> = tx
                .prepare("SELECT run_id, doc FROM quiz_runs")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (run, doc) in runs {
                if let Some(doc) = quiz::without(&doc, &name, &class)? {
                    let sql = "UPDATE quiz_runs SET doc = ?2 WHERE run_id = ?1";
                    tx.execute(sql, [&run, &doc])?;
                }
            }
            tx.commit()?;
        }
        self.shrink(false)?;
        self.mark_changed()
    }

    /// Seats of the active students. One who left the class has none in it any more.
    pub fn seats(&self) -> Result<Seats> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT class, agent_pk, student_id FROM seats
             JOIN students USING (class, student_id) WHERE active",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get(0)?,
                text(row, 1, |s| Pk::new(s))?,
                text(row, 2, Uuid::parse_str)?,
            ))
        })?;
        let mut seats = Seats::new();
        for row in rows {
            let (class, pk, id) = row?;
            seats.entry(class).or_default().insert(pk, id);
        }
        Ok(seats)
    }

    pub fn mirror_serial(&self, room_id: Uuid) -> Result<u64> {
        let known = self.meta(M_ROSTER_MIRROR)?;
        // The computers of another room may keep other classes.
        let serial = known.and_then(|v| v.strip_prefix(&format!("{room_id} "))?.parse().ok());
        Ok(serial.unwrap_or(0))
    }

    /// The students that a computer told: this application has no list of its own. Seats that
    /// the teacher has chosen for a class stay.
    pub fn mirror_roster(&self, room_id: Uuid, roster: &RosterGetData) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("UPDATE students SET active = 0", [])?;
        for s in &roster.students {
            tx.execute(
                "INSERT INTO students (student_id, name, class, active) VALUES (?1, ?2, ?3, 1)
                 ON CONFLICT (student_id) DO UPDATE
                 SET name = excluded.name, class = excluded.class, active = 1",
                params![s.id.to_string(), short_text(&s.name), short_text(&s.class)],
            )?;
        }
        for (class, seats) in &roster.seats {
            let own: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM seats WHERE class = ?1)",
                [class],
                |row| row.get(0),
            )?;
            for (pk, id) in seats.iter().filter(|_| !own) {
                insert_seat(&tx, class, pk, *id)?;
            }
        }
        set_meta(
            &tx,
            M_ROSTER_MIRROR,
            &format!("{room_id} {}", roster.serial),
        )?;
        Ok(tx.commit()?)
    }

    /// Replaces the seats of these classes on these computers.
    pub fn set_seats(&self, pcs: &HashSet<Pk>, seats: &Seats) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for (class, seats) in seats {
            for pk in pcs {
                tx.execute(
                    "DELETE FROM seats WHERE class = ?1 AND agent_pk = ?2",
                    params![class, pk.as_str()],
                )?;
            }
            for (pk, id) in seats {
                insert_seat(&tx, class, pk, *id)?;
            }
        }
        tx.commit()?;
        drop(conn);
        self.mark_changed()
    }

    // ---- logs of the computers ----

    /// The last copied row, and the log it is from.
    pub fn log_cursor(&self, pk: &Pk) -> Result<(i64, String)> {
        Ok(self.conn().query_row(
            "SELECT last_log_id, log_epoch FROM agents WHERE agent_pk = ?1",
            [pk.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    /// `last_id`: 0 copies the log from its first row; the rows that are here stay single.
    pub fn set_log_cursor(&self, pk: &Pk, last_id: i64, epoch: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE agents SET last_log_id = ?2, log_epoch = ?3 WHERE agent_pk = ?1",
            params![pk.as_str(), last_id, epoch],
        )?;
        Ok(())
    }

    /// The oldest rows of one computer above the limit.
    pub fn limit_events(&self, pk: &Pk) -> Result<()> {
        self.conn().execute(
            "DELETE FROM events WHERE agent_pk = ?1 AND id <= (SELECT id FROM events
             WHERE agent_pk = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)",
            params![pk.as_str(), MAX_EVENTS],
        )?;
        Ok(())
    }

    /// Rows that are here already are skipped. They come from a computer of students: a wrong
    /// one must not stop a report or stay for ever.
    pub fn add_events(&self, pk: &Pk, events: &[EventRow], last_id: i64) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut insert = tx.prepare(
                "INSERT OR IGNORE INTO events
                 (agent_pk, src_id, ts_ms, kind, host, detail, student_id, room_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
                 (SELECT room_id FROM agents WHERE agent_pk = ?1))",
            )?;
            let now = now_ms();
            for e in events {
                let detail = e.detail.as_deref().filter(|d| {
                    d.len() <= MAX_DETAIL
                        && serde_json::from_str::<Value>(d).is_ok_and(|v| v.is_object())
                });
                let student = e.student_id.as_deref();
                insert.execute(params![
                    pk.as_str(),
                    e.id,
                    e.ts_ms.min(now),
                    short_text(&e.kind),
                    e.host.as_deref().map(short_text),
                    detail,
                    student.filter(|id| Uuid::parse_str(id).is_ok())
                ])?;
            }
        }
        tx.execute(
            "UPDATE agents SET last_log_id = MAX(last_log_id, ?2) WHERE agent_pk = ?1",
            params![pk.as_str(), last_id],
        )?;
        Ok(tx.commit()?)
    }

    pub fn last_event(&self) -> Result<i64> {
        let sql = "SELECT COALESCE(MAX(id), 0) FROM events";
        Ok(self.read().query_row(sql, [], |r| r.get(0))?)
    }

    /// Newest first.
    pub fn events(&self, filter: &LogFilter, limit: usize) -> Result<Vec<JournalRow>> {
        // What is open is a state for the time line; it happens to nobody, so it is no row here.
        // `+`: the rows come in the order of time and stop at the limit. With the index of the
        // kinds all of them would be sorted for every page.
        let kinds = match filter.group {
            None => "",
            Some(EventGroup::Sites) => "AND +e.kind IN ('dns_ok', 'page')",
            Some(EventGroup::Blocks) => "AND +e.kind IN ('dns_block', 'app_block')",
            Some(EventGroup::Apps) => "AND +e.kind = 'app'",
            Some(EventGroup::System) => {
                "AND e.kind NOT IN ('dns_ok', 'page', 'dns_block', 'app_block', 'app', 'app_end')"
            }
        };
        let conn = self.read();
        // shortcut: `lower` knows only Latin letters; a title in Cyrillic is found by its small ones.
        // `instr` takes the text as it is, without the wildcards of LIKE.
        let mut stmt = conn.prepare(&format!(
            "SELECT e.id, e.ts_ms, a.pc_name, e.kind, e.host, e.detail, s.name, e.agent_pk, e.student_id
             FROM events e JOIN agents a ON a.agent_pk = e.agent_pk
             LEFT JOIN students s ON s.student_id = e.student_id
             WHERE e.room_id = ?1 AND (?2 IS NULL OR e.agent_pk = ?2)
             AND (?3 IS NULL OR e.ts_ms >= ?3) AND (?4 IS NULL OR e.ts_ms < ?4)
             AND (?5 = '' OR instr(lower(COALESCE(e.host, '')
               || CASE WHEN json_valid(e.detail) THEN COALESCE(e.detail ->> '$.path', '')
               || ' ' || COALESCE(e.detail ->> '$.exe', '')
               || ' ' || COALESCE(e.detail ->> '$.title', '') ELSE '' END), ?5) > 0)
             AND (?9 IS NULL OR COALESCE(e.student_id, '') = ?9) AND (?8 IS NULL OR e.id <= ?8)
             AND +e.kind <> 'open' {kinds}
             ORDER BY e.ts_ms DESC, e.id DESC LIMIT ?6 OFFSET ?7"
        ))?;
        let rows = stmt.query_map(
            params![
                filter.room_id.to_string(),
                filter.agent_pk.as_ref().map(Pk::as_str),
                filter.from_ms,
                filter.to_ms,
                filter.host.trim().to_lowercase(),
                i64::try_from(limit).map_err(AppError::internal)?,
                filter.offset,
                filter.max_id,
                filter.student
            ],
            |row| {
                Ok(JournalRow {
                    id: row.get(0)?,
                    ts_ms: row.get(1)?,
                    pc_name: row.get(2)?,
                    kind: row.get(3)?,
                    host: row.get(4)?,
                    detail: row.get(5)?,
                    student: row.get(6)?,
                    agent_pk: row.get(7)?,
                    student_id: row.get(8)?,
                })
            },
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Active computers of a room and the ones that left a log here.
    pub fn journal_pcs(&self, room_id: Uuid) -> Result<Vec<JournalPc>> {
        let mut pcs: Vec<JournalPc> = {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT agent_pk, pc_name FROM agents a WHERE (room_id = ?1 AND state = 'active')
                 OR EXISTS (SELECT 1 FROM events e
                            WHERE e.agent_pk = a.agent_pk AND e.room_id = ?1)",
            )?;
            let rows = stmt.query_map([room_id.to_string()], |row| {
                Ok(JournalPc {
                    agent_pk: text(row, 0, |s| Pk::new(s))?,
                    pc_name: row.get(1)?,
                })
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        pcs.sort_by(|a, b| natural_cmp(&a.pc_name, &b.pc_name));
        Ok(pcs)
    }

    /// In parts: other work goes on between them.
    pub fn prune_events(&self, room_id: Uuid, before_ms: i64) -> Result<usize> {
        let mut all = 0;
        loop {
            let deleted = self.conn().execute(
                "DELETE FROM events WHERE id IN
                 (SELECT id FROM events WHERE room_id = ?1 AND ts_ms < ?2 LIMIT ?3)",
                params![room_id.to_string(), before_ms, PRUNE_PART],
            )?;
            all += deleted;
            if (deleted as i64) < PRUNE_PART {
                return Ok(all);
            }
        }
    }

    /// Lessons with their attendance and tests, and what people did here.
    pub fn prune_history(&self, before_ms: i64) -> Result<usize> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let old = "SELECT lesson_id FROM lessons WHERE started_ms < ?1";
        let mut deleted = 0;
        for sql in [
            &format!("DELETE FROM attendance WHERE lesson_id IN ({old})"),
            &format!("DELETE FROM quiz_runs WHERE lesson_id IN ({old}) OR started_ms < ?1"),
            "DELETE FROM lessons WHERE started_ms < ?1",
            // The first freezing of a computer is asked about once.
            "DELETE FROM audit WHERE ts_ms < ?1 AND action <> 'freeze_set'",
        ] {
            deleted += tx.execute(sql, [before_ms])?;
        }
        // This application only repeats the list of the administrator: whoever is not in it any
        // more goes with the last attendance.
        let learned = "SELECT 1 FROM meta WHERE key = ?1";
        deleted += tx.execute(
            &format!(
                "DELETE FROM students WHERE NOT active AND EXISTS ({learned})
                 AND student_id NOT IN (SELECT student_id FROM attendance)"
            ),
            [M_ROSTER_MIRROR],
        )?;
        tx.commit()?;
        Ok(deleted)
    }

    // ---- lessons ----

    pub fn lesson_started(
        &self,
        lesson_id: Uuid,
        room_id: Uuid,
        class: Option<&str>,
        at_ms: i64,
    ) -> Result<()> {
        self.conn().execute(
            "INSERT INTO lessons (lesson_id, room_id, class, started_ms) VALUES (?1, ?2, ?3, ?4)",
            params![lesson_id.to_string(), room_id.to_string(), class, at_ms],
        )?;
        Ok(())
    }

    /// Lessons with a class and their attendance, for the backup. Attendance is not taken any
    /// more; what earlier versions wrote stays until it is old.
    pub fn kept_lessons(&self) -> Result<Vec<KeptLesson>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT lesson_id, room_id, class, started_ms, ended_ms FROM lessons
             WHERE class IS NOT NULL ORDER BY started_ms",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(KeptLesson {
                lesson_id: text(row, 0, Uuid::parse_str)?,
                room_id: text(row, 1, Uuid::parse_str)?,
                class: row.get(2)?,
                started_ms: row.get(3)?,
                ended_ms: row.get(4)?,
                attendance: Vec::new(),
            })
        })?;
        let mut lessons: Vec<KeptLesson> = rows.collect::<rusqlite::Result<_>>()?;
        let mut stmt = conn.prepare(
            "SELECT student_id, agent_pk, ts_ms, present, marked FROM attendance
             WHERE lesson_id = ?1",
        )?;
        for lesson in &mut lessons {
            let rows = stmt.query_map([lesson.lesson_id.to_string()], |row| {
                Ok(KeptAttendance {
                    student_id: text(row, 0, Uuid::parse_str)?,
                    agent_pk: row.get(1)?,
                    ts_ms: row.get(2)?,
                    present: row.get(3)?,
                    marked: row.get(4)?,
                })
            })?;
            lesson.attendance = rows.collect::<rusqlite::Result<_>>()?;
        }
        Ok(lessons)
    }

    pub fn lesson_ended(&self, lesson_id: Uuid, at_ms: i64) -> Result<()> {
        self.conn().execute(
            "UPDATE lessons SET ended_ms = ?2 WHERE lesson_id = ?1",
            params![lesson_id.to_string(), at_ms],
        )?;
        Ok(())
    }

    // ---- manual address ranges ----

    pub fn scan_ranges(&self, room_id: Uuid) -> Result<Vec<String>> {
        let text = self.meta(&scan_key(room_id))?;
        Ok(text
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default())
    }

    pub fn set_scan_ranges(&self, room_id: Uuid, ranges: &[String]) -> Result<()> {
        self.set_meta(&scan_key(room_id), &serde_json::to_string(ranges)?)
    }
}

/// A copy of the database next to it, before a new version changes the tables.
fn keep_copy(conn: &Connection, path: &Path) {
    let copy = path.with_extension("old.sqlite");
    let _ = std::fs::remove_file(&copy);
    if let Err(e) = conn.execute("VACUUM INTO ?1", [copy.to_string_lossy()]) {
        // The change itself is one transaction.
        tracing::warn!("copy of the database: {e}");
    }
}

/// Empty pages of 4 KiB that are worth the work of writing the file again.
const SHRINK_PAGES: i64 = 16_384;
/// Rows that one step of the cleaning deletes.
const PRUNE_PART: i64 = 5_000;
/// Log rows of one computer; the oldest go first.
const MAX_EVENTS: u32 = 500_000;
/// Longest JSON text of a log row.
const MAX_DETAIL: usize = 8 * 1024;

pub fn scan_key(room_id: Uuid) -> String {
    format!("scan_ranges_{room_id}")
}

/// Serial and document of a policy that a computer told.
fn known_keys(room_id: Uuid) -> [String; 2] {
    [
        format!("policy_known_{room_id}"),
        format!("policy_known_doc_{room_id}"),
    ]
}

fn change_map<T>(c: &Connection, key: &str, change: impl FnOnce(&mut T)) -> Result<T>
where
    T: Serialize + DeserializeOwned + Default + Clone + PartialEq,
{
    let text = meta(c, key)?.unwrap_or_default();
    // Damaged text only means that everything is sent again.
    let old: T = serde_json::from_str(&text).unwrap_or_default();
    let mut map = old.clone();
    change(&mut map);
    if map != old {
        set_meta(c, key, &serde_json::to_string(&map)?)?;
    }
    Ok(map)
}

/// The computer may be without its files: the lists, the room document, the templates and the
/// roster go there again.
fn forget_sync(c: &Connection, pk: &Pk) -> Result<()> {
    let pk = pk.as_str();
    change_map(c, M_ROSTER_SYNC, |sync: &mut RosterSync| {
        sync.remove(pk);
    })?;
    change_map(c, M_REVOCATIONS_SYNC, |sync: &mut RevocationsSync| {
        sync.remove(pk);
    })?;
    change_map(c, M_LIST_SYNC, |sync: &mut ListSync| {
        sync.remove(pk);
    })?;
    change_map(c, M_ROOM_SYNC, |sync: &mut RoomSync| {
        sync.remove(pk);
    })?;
    c.execute("DELETE FROM template_sync WHERE agent_pk = ?1", [pk])?;
    Ok(())
}

/// Serial, name and permit of [`ForeignPolicy`].
fn foreign_keys(room_id: Uuid) -> [String; 3] {
    [
        format!("policy_foreign_{room_id}"),
        format!("policy_foreign_name_{room_id}"),
        format!("policy_foreign_permit_{room_id}"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn migration_of_an_empty_database_and_reopening() {
        let dir = TempDir::new();
        let path = dir.path().join("t.sqlite");
        let db = Db::open(&path).unwrap();
        assert_eq!(db.meta(M_SCHEMA).unwrap().as_deref(), Some("10"));
        db.set_meta("a", "1").unwrap();
        db.set_meta("a", "2").unwrap();
        drop(db);
        let db = Db::open(&path).unwrap();
        assert_eq!(db.meta("a").unwrap().as_deref(), Some("2"));
        assert!(db.rooms().unwrap().is_empty() && db.agents().unwrap().is_empty());

        db.set_meta(M_SCHEMA, "11").unwrap();
        drop(db);
        assert_eq!(Db::open(&path).err().unwrap().code, "db_newer");
    }

    /// The names of children leave the file, not only the table (V11S-07), and a damaged file is
    /// noticed (H04-02).
    #[test]
    fn deleted_rows_are_gone_and_damage_is_noticed() {
        let dir = TempDir::new();
        let path = dir.path().join("t.sqlite");
        let db = Db::open(&path).unwrap();
        let room = Uuid::new_v4();
        let sql = "INSERT INTO events (agent_pk, src_id, ts_ms, kind, detail, room_id)
                   VALUES ('a', ?1, ?1, 'app', ?2, ?3)";
        for n in 0..2_000 {
            let detail = format!("sinf-xonasi-{n}");
            let row = params![n, detail, room.to_string()];
            db.conn().execute(sql, row).unwrap();
        }
        let in_files = || {
            let files = ["t.sqlite", "t.sqlite-wal"].map(|f| std::fs::read(dir.path().join(f)));
            let find = |text: &[u8]| text.windows(12).any(|w| w == b"sinf-xonasi-");
            files.into_iter().flatten().any(|text| find(&text))
        };
        assert!(in_files());
        db.check().unwrap();
        assert!(!is_damaged());
        assert_eq!(db.prune_events(room, 5_000).unwrap(), 2_000);
        db.shrink(true).unwrap();
        assert!(!in_files());

        db.conn()
            .execute(sql, params![1, "x", room.to_string()])
            .unwrap();
        db.shrink(false).unwrap();
        let root = "SELECT rootpage FROM sqlite_master WHERE name = 'events'";
        let root: u32 = db.conn().query_row(root, [], |r| r.get(0)).unwrap();
        let root = root as usize;
        drop(db);
        let mut file = std::fs::read(&path).unwrap();
        file[(root - 1) * 4096..root * 4096].fill(0);
        std::fs::write(&path, file).unwrap();
        let db = Db::open(&path).unwrap();
        let _ = db.check();
        assert!(is_damaged());
        let broken = db
            .last_event()
            .or_else(|_| db.prune_events(room, 5_000).map(|_| 0));
        assert_eq!(broken.unwrap_err().code, "db_damaged");
    }

    #[test]
    fn the_history_of_version_four_stays() {
        let dir = TempDir::new();
        let path = dir.path().join("t.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
                .unwrap();
            for block in &MIGRATIONS[..4] {
                conn.execute_batch(block).unwrap();
            }
            set_meta(&conn, M_SCHEMA, "4").unwrap();
            conn.execute_batch(
                "INSERT INTO students (student_id, name, class) VALUES
                   ('ali', 'Ali', '5-A'), ('vali', 'Vali', '5-A'), ('guli', 'Guli', '5-A');
                 INSERT INTO lessons VALUES ('l', 'r', 1, 2, '5-A');
                 INSERT INTO attendance VALUES ('l', 'ali', 'pc', 1, 1), ('l', 'vali', '', 1, 1);
                 INSERT INTO agents (agent_pk, room_id, pc_name, state)
                   VALUES ('pc', 'r', 'PC', 'active');
                 INSERT INTO events (agent_pk, src_id, ts_ms, kind) VALUES ('pc', 1, 1, 'app');",
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert!(dir.path().join("t.old.sqlite").exists());
        let conn = db.conn();
        let sql = "SELECT group_concat(student_id || present || marked) FROM
                   (SELECT * FROM attendance ORDER BY student_id)";
        let rows: String = conn.query_row(sql, [], |r| r.get(0)).unwrap();
        assert_eq!(rows, "ali10,guli00,vali11");
        let sql = "SELECT room_id FROM events";
        let room: String = conn.query_row(sql, [], |r| r.get(0)).unwrap();
        assert_eq!(room, "r");
    }

    #[test]
    fn version_one_is_upgraded_with_its_rooms() {
        let dir = TempDir::new();
        let path = dir.path().join("t.sqlite");
        let room = Uuid::new_v4();
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
                .unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            set_meta(&conn, M_SCHEMA, "1").unwrap();
            conn.execute(
                "INSERT INTO rooms (room_id, name, doc, created_ms) VALUES (?1, 'R', '{}', 1)",
                [room.to_string()],
            )
            .unwrap();
        }
        // The second opening finds nothing to do.
        for _ in 0..2 {
            let db = Db::open(&path).unwrap();
            assert_eq!(db.meta(M_SCHEMA).unwrap().as_deref(), Some("10"));
            let policy = db.policy(room).unwrap();
            assert_eq!(policy.draft, PolicySettings::default());
            assert_eq!(policy.published, None);
        }
        let conn = Connection::open(&path).unwrap();
        let names: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for name in [
            "events",
            "events_room_ts",
            "quiz_runs",
            "attendance",
            "policies",
            "seats",
            "soft_items",
            "soft_jobs",
            "soft_links",
            "students",
            "template_sync",
            "templates",
        ] {
            assert!(names.iter().any(|n| n == name), "{name}");
        }
    }

    #[test]
    fn places_of_the_cards_are_kept() {
        let dir = TempDir::new();
        let path = dir.path().join("t.sqlite");
        let pk = linor_core::crypto::KeyPair::generate().unwrap().public();
        let db = Db::open(&path).unwrap();
        db.insert_agent(&pk, Uuid::new_v4(), "PC", ACTIVE).unwrap();
        assert_eq!(db.agent(&pk).unwrap().seat, None);
        db.set_agent_seat(&pk, (40, 120)).unwrap();
        drop(db);
        let db = Db::open(&path).unwrap();
        assert_eq!(db.agent(&pk).unwrap().seat, Some((40, 120)));
    }

    #[test]
    fn backup_goes_stale_after_a_change() {
        let dir = TempDir::new();
        let db = Db::open(&dir.path().join("t.sqlite")).unwrap();
        assert!(!db.backup_stale().unwrap());
        for _ in 0..3 {
            db.mark_changed().unwrap();
            assert!(db.backup_stale().unwrap());
            db.mark_backup(db.changed_ms().unwrap()).unwrap();
            assert!(!db.backup_stale().unwrap());
        }
        // A computer has come while the file was written.
        let seen = db.changed_ms().unwrap();
        db.mark_changed().unwrap();
        db.mark_backup(seen).unwrap();
        assert!(db.backup_stale().unwrap());
        for (days, stale) in [(29, false), (31, true)] {
            let then = now_ms() - days * 86_400_000;
            db.set_meta(M_CHANGED_MS, "1").unwrap();
            db.set_meta(M_BACKUP_MS, &then.to_string()).unwrap();
            assert_eq!(db.backup_stale().unwrap(), stale, "{days}");
        }
    }
}
