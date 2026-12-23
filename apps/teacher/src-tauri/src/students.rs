//! Students of the organization (7.1).

use crate::app::App;
use crate::db::StudentRow;
use crate::error::{AppError, Result};
use crate::org::{class_name, student_name};
use linor_core::crypto::{hash_pin, random_bytes};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StudentInfo {
    pub student_id: Uuid,
    pub name: String,
    pub class: String,
    pub has_pin: bool,
    pub active: bool,
}

pub fn list(app: &App) -> Result<Vec<StudentInfo>> {
    app.admin.check()?;
    let rows = app.db.students()?.into_iter().map(|s| StudentInfo {
        has_pin: s.pin.is_some(),
        student_id: s.student_id,
        name: s.name,
        class: s.class,
        active: s.active,
    });
    Ok(rows.collect())
}

pub fn add(app: &App, name: &str, class: &str) -> Result<Uuid> {
    app.admin.key()?;
    let row = StudentRow {
        student_id: Uuid::new_v4(),
        name: student_name(name)?,
        class: class_name(class)?,
        pin: None,
        active: true,
    };
    app.db.insert_student(&row)?;
    app.db.mark_changed()?;
    Ok(row.student_id)
}

pub fn edit(app: &App, id: Uuid, name: &str, class: &str) -> Result<()> {
    app.admin.key()?;
    app.db
        .update_student(id, &student_name(name)?, &class_name(class)?)?;
    app.db.mark_changed()
}

pub fn set_active(app: &App, id: Uuid, active: bool) -> Result<()> {
    app.admin.key()?;
    app.db.set_student_active(id, active)?;
    app.db.mark_changed()
}

// ---- PIN (7.1.4) ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PinCard {
    pub name: String,
    pub class: String,
    pub pin: String,
}

/// Four random digits, every value equally likely.
fn new_pin() -> Result<String> {
    loop {
        let n = u16::from_le_bytes(random_bytes::<2>()?);
        // 60000 is a multiple of 10000.
        if n < 60_000 {
            return Ok(format!("{:04}", n % 10_000));
        }
    }
}

/// New PINs for these students. Only their hashes are stored: the cards are shown once.
pub fn make_pins(app: &App, ids: &[Uuid]) -> Result<Vec<PinCard>> {
    app.admin.key()?;
    let students = app.db.students()?;
    let mut cards = Vec::new();
    for s in students.into_iter().filter(|s| ids.contains(&s.student_id)) {
        let pin = new_pin()?;
        let (salt, hash) = hash_pin(&pin)?;
        app.db.set_student_pin(s.student_id, &salt, &hash)?;
        cards.push(PinCard {
            name: s.name,
            class: s.class,
            pin,
        });
    }
    if !cards.is_empty() {
        app.db.mark_changed()?;
    }
    Ok(cards)
}

// ---- CSV import (7.1.3) ----

/// Records of a CSV text; the separator is `;` when the first line has one, else `,`.
/// Fields in double quotes may hold the separator, line breaks and doubled quotes.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = text.lines().next().unwrap_or("");
    let sep = if first.contains(';') { ';' } else { ',' };
    let (mut records, mut record, mut field) = (Vec::new(), Vec::new(), String::new());
    let (mut quoted, mut chars) = (false, text.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            c if quoted => field.push(c),
            c if c == sep => record.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            c => field.push(c),
        }
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    // Empty lines are no records.
    records.retain(|r| r.len() > 1 || r.first().is_some_and(|f| !f.trim().is_empty()));
    records
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ImportResult {
    pub added: usize,
    pub duplicates: usize,
    pub errors: usize,
}

/// Same class and name, letter case aside.
fn same_key(class: &str, name: &str) -> (String, String) {
    (class.to_lowercase(), name.to_lowercase())
}

pub fn import_csv(app: &App, path: &Path) -> Result<ImportResult> {
    app.admin.key()?;
    let bytes = std::fs::read(path).map_err(AppError::file)?;
    let text = String::from_utf8(bytes).map_err(|_| AppError::new("csv_not_utf8"))?;
    let mut known: HashSet<_> = app
        .db
        .students()?
        .iter()
        .map(|s| same_key(&s.class, &s.name))
        .collect();
    let mut result = ImportResult::default();
    for record in parse_csv(&text) {
        let row = match record.as_slice() {
            [class, name] => class_name(class).and_then(|c| Ok((c, student_name(name)?))),
            _ => Err(AppError::new("bad_request")),
        };
        let Ok((class, name)) = row else {
            result.errors += 1;
            continue;
        };
        if !known.insert(same_key(&class, &name)) {
            result.duplicates += 1;
            continue;
        }
        app.db.insert_student(&StudentRow {
            student_id: Uuid::new_v4(),
            name,
            class,
            pin: None,
            active: true,
        })?;
        result.added += 1;
    }
    if result.added > 0 {
        app.db.mark_changed()?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::org;
    use crate::testing::TempDir;

    #[test]
    fn life_of_a_student() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "password1").unwrap();
        let b = add(&app, " Vali ", "5-B").unwrap();
        let a = add(&app, "Ali", "5-A").unwrap();
        add(&app, "Hasan", "10-A").unwrap();
        assert_eq!(add(&app, "", "5-A").unwrap_err().code, "bad_name");
        assert_eq!(
            add(&app, "X", &"1".repeat(21)).unwrap_err().code,
            "bad_name"
        );
        let names = |app: &App| -> Vec<(String, String)> {
            list(app)
                .unwrap()
                .into_iter()
                .map(|s| (s.class, s.name))
                .collect()
        };
        assert_eq!(names(&app)[0], ("5-A".into(), "Ali".into()));
        assert_eq!(names(&app)[2], ("10-A".into(), "Hasan".into()));
        edit(&app, b, "Vali Aliyev", "5-A").unwrap();
        set_active(&app, a, false).unwrap();
        let all = list(&app).unwrap();
        let ali = all.iter().find(|s| s.student_id == a).unwrap();
        assert!(!ali.active && !ali.has_pin);
        assert!(all
            .iter()
            .any(|s| s.name == "Vali Aliyev" && s.class == "5-A"));
        let gone = Uuid::new_v4();
        assert_eq!(edit(&app, gone, "A", "B").unwrap_err().code, "not_found");
        app.admin.lock();
        assert_eq!(list(&app).unwrap_err().code, "admin_locked");
        assert_eq!(add(&app, "A", "B").unwrap_err().code, "admin_locked");
    }

    #[test]
    fn pins_are_shown_once_and_stored_as_hashes() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "password1").unwrap();
        let a = add(&app, "Ali", "5-A").unwrap();
        add(&app, "Vali", "5-A").unwrap();
        let cards = make_pins(&app, &[a, Uuid::new_v4()]).unwrap();
        assert_eq!(cards.len(), 1);
        let card = &cards[0];
        assert_eq!((card.name.as_str(), card.pin.len()), ("Ali", 4));
        assert!(card.pin.bytes().all(|b| b.is_ascii_digit()));
        let rows = app.db.students().unwrap();
        let (salt, hash) = rows[0].pin.clone().unwrap();
        assert!(linor_core::crypto::verify_pin(&card.pin, &salt, &hash));
        assert!(rows[1].pin.is_none());
        assert!(list(&app).unwrap()[0].has_pin);
        let pins: HashSet<String> = (0..200).map(|_| new_pin().unwrap()).collect();
        assert!(pins.len() > 150);
    }

    fn v(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter()
            .map(|r| r.iter().map(|f| f.to_string()).collect())
            .collect()
    }

    #[test]
    fn csv_parser() {
        let semicolon = parse_csv("5-A;Ali\r\n5-B;Vali, Aliyev\n");
        assert_eq!(semicolon, v(&[&["5-A", "Ali"], &["5-B", "Vali, Aliyev"]]));
        let comma = parse_csv("5-A,Ali\n5-B;Vali");
        assert_eq!(comma, v(&[&["5-A", "Ali"], &["5-B;Vali"]]));
        let quoted = parse_csv("\u{feff}\"5-A\",\"Aliyev, \"\"Vali\"\"\"\n\n  \n\"10\nB\",X");
        assert_eq!(quoted, v(&[&["5-A", "Aliyev, \"Vali\""], &["10\nB", "X"]]));
        assert_eq!(parse_csv("a;b;c\n;\n"), v(&[&["a", "b", "c"], &["", ""]]));
        assert!(parse_csv("").is_empty());
    }

    #[test]
    fn csv_import_counts() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "password1").unwrap();
        add(&app, "Ali", "5-A").unwrap();
        let file = dir.path().join("s.csv");
        let text = "5-A;ali\n5-A;Vali\n5-a;VALI\n5-B;\n5-B;Hasan;x\n;Husan\n\n5-B;\"Husan\"\n";
        std::fs::write(&file, text).unwrap();
        let result = import_csv(&app, &file).unwrap();
        let want = ImportResult {
            added: 2,
            duplicates: 2,
            errors: 3,
        };
        assert_eq!(result, want);
        assert_eq!(list(&app).unwrap().len(), 3);
        std::fs::write(&file, [0xff, 0xfe, 0x41]).unwrap();
        assert_eq!(import_csv(&app, &file).unwrap_err().code, "csv_not_utf8");
    }
}
