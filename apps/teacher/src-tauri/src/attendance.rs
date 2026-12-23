//! Who was at the lesson (7.7).

use crate::app::App;
use crate::db::{text, M_LANG};
use crate::engine::natural_cmp;
use crate::error::Result;
use crate::reports::{local_time, sheet, Cell};
use linor_core::consts::DEFAULT_LANG;
use linor_core::crypto::Pk;
use linor_core::i18n;
use linor_core::time::now_ms;
use rusqlite::params;
use rust_xlsxwriter::Workbook;
use serde::Serialize;
use std::path::Path;
use uuid::Uuid;

/// Lessons in the list of the window.
const LESSONS: u32 = 100;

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
    /// Where and when the student came; empty when the teacher has marked it.
    pub pc_name: Option<String>,
    pub ts_ms: Option<i64>,
}

/// Newest first.
pub fn lessons(app: &App, room_id: Uuid) -> Result<Vec<ClassLesson>> {
    let conn = app.db.conn();
    let mut stmt = conn.prepare(
        "SELECT lesson_id, class, started_ms FROM lessons
         WHERE room_id = ?1 AND class IS NOT NULL ORDER BY started_ms DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![room_id.to_string(), LESSONS], |row| {
        Ok(ClassLesson {
            lesson_id: text(row, 0, Uuid::parse_str)?,
            class: row.get(1)?,
            started_ms: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The status of a computer names its student. The first news of a lesson is written; what the
/// teacher has marked by hand stays.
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
        "INSERT OR IGNORE INTO attendance (lesson_id, student_id, agent_pk, ts_ms)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            lesson_id.to_string(),
            student_id.to_string(),
            pk.as_str(),
            now_ms()
        ],
    );
    if let Err(e) = written {
        // Tried again with the next status.
        return tracing::error!("attendance: {e}");
    }
    let mut state = app.engine.state();
    if let Some(lesson) = state.lesson.as_mut() {
        if lesson.lesson_id == lesson_id {
            lesson.present.insert(student_id);
        }
    }
}

/// The class and everybody else who was there.
pub fn list(app: &App, lesson_id: Uuid) -> Result<Vec<Presence>> {
    let conn = app.db.conn();
    let mut stmt = conn.prepare(
        "SELECT s.student_id, s.name, COALESCE(t.present, 0), a.pc_name,
                CASE WHEN t.agent_pk <> '' THEN t.ts_ms END
         FROM students s JOIN lessons l ON l.lesson_id = ?1
         LEFT JOIN attendance t ON t.lesson_id = l.lesson_id AND t.student_id = s.student_id
         LEFT JOIN agents a ON a.agent_pk = t.agent_pk
         WHERE t.student_id IS NOT NULL OR (s.active AND s.class = l.class)",
    )?;
    let rows = stmt.query_map([lesson_id.to_string()], |row| {
        Ok(Presence {
            student_id: text(row, 0, Uuid::parse_str)?,
            name: row.get(1)?,
            present: row.get(2)?,
            pc_name: row.get(3)?,
            ts_ms: row.get(4)?,
        })
    })?;
    let mut rows: Vec<Presence> = rows.collect::<rusqlite::Result<_>>()?;
    rows.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(rows)
}

/// Marked by the teacher.
pub fn set(app: &App, lesson_id: Uuid, student_id: Uuid, present: bool) -> Result<()> {
    app.db.conn().execute(
        "INSERT INTO attendance (lesson_id, student_id, agent_pk, ts_ms, present)
         VALUES (?1, ?2, '', ?3, ?4)
         ON CONFLICT (lesson_id, student_id) DO UPDATE SET present = ?4",
        params![
            lesson_id.to_string(),
            student_id.to_string(),
            now_ms(),
            present
        ],
    )?;
    Ok(())
}

pub fn export(app: &App, lesson_id: Uuid, tz_offset_min: i32, path: &Path) -> Result<()> {
    let rows = list(app, lesson_id)?;
    let lang = app.db.meta(M_LANG)?;
    let lang = lang.as_deref().unwrap_or(DEFAULT_LANG);
    let t = |key: &str| i18n::t(lang, &format!("attendance.{key}"), &[]);
    let head = [t("student"), t("state"), t("pc"), t("time")];
    let rows = rows.into_iter().map(|r| {
        let state = t(if r.present { "present" } else { "absent" });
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
