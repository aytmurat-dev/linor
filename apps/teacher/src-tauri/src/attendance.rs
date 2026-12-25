//! Who was at the lesson (7.7).

use crate::app::App;
use crate::db::{text, M_LANG};
use crate::engine::natural_cmp;
use crate::error::{AppError, Result};
use crate::reports::{local_time, number, sheet, Cell};
use linor_core::consts::DEFAULT_LANG;
use linor_core::crypto::Pk;
use linor_core::i18n;
use linor_core::time::now_ms;
use rusqlite::params;
use rust_xlsxwriter::Workbook;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use uuid::Uuid;

/// Lessons in the list of the window.
const LESSONS: u32 = 100;
/// Lessons in one file.
const MAX_COLUMNS: u32 = 5_000;

/// A lesson with a class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClassLesson {
    pub lesson_id: Uuid,
    pub class: String,
    pub started_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Presence {
    pub student_id: Uuid,
    pub name: String,
    pub present: bool,
    /// Works here, but belongs to another class; the teacher decides.
    pub guest: bool,
    /// Another student came from the same computer in this lesson.
    pub shared: bool,
    /// Where and when the student came; empty when the teacher has marked it.
    pub pc_name: Option<String>,
    pub ts_ms: Option<i64>,
}

/// Which lessons of a room.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Period {
    pub class: Option<String>,
    /// First moment of the period.
    pub from_ms: Option<i64>,
    /// First moment after the period.
    pub to_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClassLessons {
    /// Every class that had a lesson in the room.
    pub classes: Vec<String>,
    /// Newest first, at most `LESSONS`.
    pub lessons: Vec<ClassLesson>,
}

/// Newest first, every lesson with its local time as text.
fn find(
    app: &App,
    room_id: Uuid,
    period: &Period,
    tz_offset_min: i32,
    limit: u32,
) -> Result<Vec<(ClassLesson, String)>> {
    let conn = app.db.conn();
    let mut stmt = conn.prepare(
        "SELECT lesson_id, class, started_ms,
                strftime('%d.%m.%Y %H:%M', started_ms / 1000 + ?5 * 60, 'unixepoch')
         FROM lessons WHERE room_id = ?1 AND class IS NOT NULL AND (?2 IS NULL OR class = ?2)
         AND (?3 IS NULL OR started_ms >= ?3) AND (?4 IS NULL OR started_ms < ?4)
         ORDER BY started_ms DESC LIMIT ?6",
    )?;
    let values = params![
        room_id.to_string(),
        period.class,
        period.from_ms,
        period.to_ms,
        tz_offset_min,
        limit
    ];
    let rows = stmt.query_map(values, |row| {
        let lesson = ClassLesson {
            lesson_id: text(row, 0, Uuid::parse_str)?,
            class: row.get(1)?,
            started_ms: row.get(2)?,
        };
        Ok((lesson, row.get(3)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn lessons(app: &App, room_id: Uuid, period: &Period) -> Result<ClassLessons> {
    let found = find(app, room_id, period, 0, LESSONS)?;
    let conn = app.db.conn();
    let sql = "SELECT DISTINCT class FROM lessons WHERE room_id = ?1 AND class IS NOT NULL";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([room_id.to_string()], |row| row.get(0))?;
    let mut classes: Vec<String> = rows.collect::<rusqlite::Result<_>>()?;
    classes.sort_by(|a, b| natural_cmp(a, b));
    Ok(ClassLessons {
        classes,
        lessons: found.into_iter().map(|(lesson, _)| lesson).collect(),
    })
}

/// The status of a computer names its student. The first news of a lesson is written; what the
/// teacher has marked by hand stays. A student of another class may have been left at the
/// computer by an earlier lesson, so nobody of them is present by itself.
pub fn seen(app: &App, pk: &Pk) {
    let (lesson_id, student_id) = {
        let state = app.engine.state();
        let Some(lesson) = &state.lesson else { return };
        let Some(link) = state.links.get(pk) else {
            return;
        };
        let ours = link.claimed.is_some_and(|(id, _)| id == lesson.lesson_id);
        let Some(student) = link.student.as_ref().filter(|_| ours) else {
            return;
        };
        if lesson.desired.class.is_none() || lesson.present.contains(&student.id) {
            return;
        }
        (lesson.lesson_id, student.id)
    };
    let written = app.db.conn().execute(
        "INSERT INTO attendance (lesson_id, student_id, agent_pk, ts_ms, present)
         VALUES (?1, ?2, ?3, ?4, COALESCE((SELECT s.class = l.class
           FROM students s, lessons l WHERE s.student_id = ?2 AND l.lesson_id = ?1), 1))
         ON CONFLICT (lesson_id, student_id) DO UPDATE
         SET agent_pk = excluded.agent_pk, ts_ms = excluded.ts_ms, present = excluded.present
         WHERE marked = 0 AND agent_pk = ''",
        params![
            lesson_id.to_string(),
            student_id.to_string(),
            pk.as_str(),
            now_ms()
        ],
    );
    if let Err(e) = written {
        // Tried again with the next status.
        return tracing::error!("attendance: {}", AppError::from(e));
    }
    let mut state = app.engine.state();
    if let Some(lesson) = state.lesson.as_mut() {
        if lesson.lesson_id == lesson_id {
            lesson.present.insert(student_id);
        }
    }
}

/// The page asks again whenever somebody comes to the running lesson; every look at a past one
/// is audited.
pub fn list(app: &App, lesson_id: Uuid) -> Result<Vec<Presence>> {
    let running = app.engine.state().lesson.as_ref().map(|l| l.lesson_id);
    if running != Some(lesson_id) {
        let target = lesson_id.to_string();
        app.db.audit("attendance_view", Some(&target), None)?;
    }
    rows_of(app, lesson_id)
}

/// The class, as it was at the start, and everybody else who was there.
fn rows_of(app: &App, lesson_id: Uuid) -> Result<Vec<Presence>> {
    let conn = app.db.conn();
    let mut stmt = conn.prepare(
        "SELECT s.student_id, s.name, t.present, a.pc_name,
                CASE WHEN t.agent_pk <> '' THEN t.ts_ms END,
                t.agent_pk <> '' AND NOT t.present AND NOT t.marked,
                t.agent_pk <> '' AND EXISTS (SELECT 1 FROM attendance o
                  WHERE o.lesson_id = t.lesson_id AND o.agent_pk = t.agent_pk
                  AND o.student_id <> t.student_id)
         FROM attendance t JOIN students s ON s.student_id = t.student_id
         LEFT JOIN agents a ON a.agent_pk = t.agent_pk
         WHERE t.lesson_id = ?1",
    )?;
    let rows = stmt.query_map([lesson_id.to_string()], |row| {
        Ok(Presence {
            student_id: text(row, 0, Uuid::parse_str)?,
            name: row.get(1)?,
            present: row.get(2)?,
            pc_name: row.get(3)?,
            ts_ms: row.get(4)?,
            guest: row.get(5)?,
            shared: row.get(6)?,
        })
    })?;
    let mut rows: Vec<Presence> = rows.collect::<rusqlite::Result<_>>()?;
    rows.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(rows)
}

/// Marked by the teacher.
pub fn set(app: &App, lesson_id: Uuid, student_id: Uuid, present: bool) -> Result<()> {
    app.db.conn().execute(
        "INSERT INTO attendance (lesson_id, student_id, agent_pk, ts_ms, present, marked)
         VALUES (?1, ?2, '', ?3, ?4, 1)
         ON CONFLICT (lesson_id, student_id) DO UPDATE SET present = ?4, marked = 1",
        params![
            lesson_id.to_string(),
            student_id.to_string(),
            now_ms(),
            present
        ],
    )?;
    let detail = json!({"lesson_id": lesson_id, "present": present}).to_string();
    let target = student_id.to_string();
    app.db.audit("attendance_set", Some(&target), Some(&detail))
}

/// Key of the text for a row.
fn state_key(row: &Presence) -> &'static str {
    match (row.present, row.guest) {
        (true, _) => "present",
        (false, true) => "guest",
        (false, false) => "absent",
    }
}

/// One sheet for every class: the students and all lessons of the period (V11C-04).
pub fn export_period(
    app: &App,
    room_id: Uuid,
    period: &Period,
    tz_offset_min: i32,
    path: &Path,
) -> Result<()> {
    let mut classes: BTreeMap<String, Vec<(ClassLesson, String)>> = BTreeMap::new();
    for found in find(app, room_id, period, tz_offset_min, MAX_COLUMNS)? {
        let class = classes.entry(found.0.class.clone()).or_default();
        class.push(found);
    }
    if classes.is_empty() {
        return Err(AppError::new("not_found"));
    }
    let detail = json!({"class": period.class, "from_ms": period.from_ms, "to_ms": period.to_ms});
    let target = room_id.to_string();
    app.db.audit(
        "attendance_export",
        Some(&target),
        Some(&detail.to_string()),
    )?;
    let lang = app.db.meta(M_LANG)?;
    let lang = lang.as_deref().unwrap_or(DEFAULT_LANG);
    let t = |key: &str| i18n::t(lang, &format!("attendance.{key}"), &[]);
    let mut book = Workbook::new();
    for (class, mut lessons) in classes {
        lessons.reverse();
        // Name, how often the student was there, and the text for every lesson.
        let mut people: BTreeMap<Uuid, (String, i64, Vec<Option<String>>)> = BTreeMap::new();
        for (n, (lesson, _)) in lessons.iter().enumerate() {
            for row in rows_of(app, lesson.lesson_id)? {
                let state = t(state_key(&row));
                let person = people.entry(row.student_id).or_default();
                person.0 = row.name;
                person.1 += i64::from(row.present);
                person.2.resize(n, None);
                person.2.push(Some(state));
            }
        }
        let mut people: Vec<_> = people.into_values().collect();
        people.sort_by(|a, b| natural_cmp(&a.0, &b.0));
        let count = lessons.len();
        let rows = people.into_iter().map(|(name, present, mut states)| {
            states.resize(count, None);
            let states = states.into_iter();
            let states = states.map(|s| s.map_or(Cell::Empty, Cell::Text));
            let head = [Cell::Text(name), number(present)];
            head.into_iter().chain(states).collect::<Vec<_>>()
        });
        let head = [t("student"), t("came")].into_iter();
        let head = head.chain(lessons.iter().map(|(_, time)| time.clone()));
        let widths = [40.0, 12.0].into_iter().chain(lessons.iter().map(|_| 17.0));
        // Signs that the name of a sheet cannot have.
        let name = class.replace(['[', ']', ':', '*', '?', '/', '\\', '\''], "-");
        sheet(&mut book, &name, head, widths, rows)?;
    }
    book.save(path)?;
    Ok(())
}

pub fn export(app: &App, lesson_id: Uuid, tz_offset_min: i32, path: &Path) -> Result<()> {
    let rows = rows_of(app, lesson_id)?;
    app.db
        .audit("attendance_export", Some(&lesson_id.to_string()), None)?;
    let lang = app.db.meta(M_LANG)?;
    let lang = lang.as_deref().unwrap_or(DEFAULT_LANG);
    let t = |key: &str| i18n::t(lang, &format!("attendance.{key}"), &[]);
    let head = [t("student"), t("state"), t("pc"), t("time")];
    let rows = rows.into_iter().map(|r| {
        let state = t(state_key(&r));
        [
            Cell::Text(r.name),
            Cell::Text(state),
            r.pc_name.map_or(Cell::Empty, Cell::Text),
            r.ts_ms
                .map_or(Cell::Empty, |ms| local_time(ms, tz_offset_min)),
        ]
    });
    let mut book = Workbook::new();
    sheet(&mut book, &t("title"), head, [40.0, 12.0, 20.0, 18.0], rows)?;
    book.save(path)?;
    Ok(())
}
