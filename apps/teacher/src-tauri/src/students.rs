//! Students of the organization (7.1).

use crate::app::App;
use crate::db::StudentRow;
use crate::error::{AppError, Result};
use crate::org::{class_name, student_name};
use linor_core::crypto::{hash_pin, random_bytes};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use uuid::Uuid;

/// So many wrong lines of a file are named.
const ERROR_LINES: usize = 10;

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
    audited(app, "student_add", row.student_id, None)?;
    Ok(row.student_id)
}

pub fn edit(app: &App, id: Uuid, name: &str, class: &str) -> Result<()> {
    app.admin.key()?;
    app.db
        .update_student(id, &student_name(name)?, &class_name(class)?)?;
    audited(app, "student_edit", id, None)
}

fn audited(app: &App, action: &str, id: Uuid, detail: Option<&str>) -> Result<()> {
    app.db.audit(action, Some(&id.to_string()), detail)
}

/// The next school year: a whole class with its PINs, seats and history gets a new name.
pub fn move_class(app: &App, from: &str, to: &str) -> Result<()> {
    app.admin.key()?;
    let to = class_name(to)?;
    app.db.move_class(from, &to)?;
    app.db
        .audit("class_move", None, Some(&format!("{from} - {to}")))
}

/// The person or the parents have asked for it. The computers forget with the next roster.
pub fn delete(app: &App, id: Uuid) -> Result<()> {
    app.admin.key()?;
    app.db.delete_student(id)?;
    audited(app, "student_delete", id, None)
}

pub fn set_active(app: &App, id: Uuid, active: bool) -> Result<()> {
    app.admin.key()?;
    app.db.set_student_active(id, active)?;
    let action = if active { "student_on" } else { "student_off" };
    audited(app, action, id, None)
}

// ---- PIN (7.1.4) ----

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PinCard {
    pub name: String,
    pub class: String,
    pub pin: String,
}

/// Six random digits, every value equally likely. The hashes are on every computer of the
/// organization, and four digits are found from a hash in minutes.
fn new_pin() -> Result<String> {
    loop {
        let n = u32::from_le_bytes(random_bytes::<4>()?);
        // 4294 million is a multiple of a million.
        if n < 4_294_000_000 {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

/// New PINs for these students. Only their hashes are stored: the cards are shown once.
pub fn make_pins(app: &App, ids: &[Uuid]) -> Result<Vec<PinCard>> {
    app.admin.key()?;
    let students = app.db.students()?;
    let (mut cards, mut pins) = (Vec::new(), Vec::new());
    for s in students.into_iter().filter(|s| ids.contains(&s.student_id)) {
        let pin = new_pin()?;
        let (salt, hash) = hash_pin(&pin)?;
        pins.push((s.student_id, salt, hash));
        cards.push(PinCard {
            name: s.name,
            class: s.class,
            pin,
        });
    }
    app.db.set_student_pins(&pins)?;
    let count = cards.len().to_string();
    app.db.audit("students_pins", None, Some(&count))?;
    Ok(cards)
}

// ---- CSV import (7.1.3) ----

/// Records of a CSV text; the separator is `;` when the first line has one, else `,`.
/// Fields in double quotes may hold the separator, line breaks and doubled quotes.
/// Each record comes with the number of its first line. A quote that is not closed would swallow the
/// rest of the file, so it is an error.
pub fn parse_csv(text: &str) -> Result<Vec<(usize, Vec<String>)>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = text.lines().next().unwrap_or("");
    let sep = if first.contains(';') { ';' } else { ',' };
    let (mut records, mut record, mut field) = (Vec::new(), Vec::new(), String::new());
    let (mut quoted, mut chars) = (false, text.chars().peekable());
    let (mut line, mut begin, mut quote) = (1, 1, 1);
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
        }
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => (quoted, quote) = (true, line),
            c if quoted => field.push(c),
            c if c == sep => record.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push((begin, std::mem::take(&mut record)));
                begin = line;
            }
            c => field.push(c),
        }
    }
    if quoted {
        return Err(AppError::new("csv_quote").with("line", quote));
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push((begin, record));
    }
    for (_, record) in &mut records {
        // Excel writes empty columns too.
        while record.len() > 2 && record.last().is_some_and(|f| f.trim().is_empty()) {
            record.pop();
        }
    }
    // Empty lines are no records.
    records.retain(|(_, r)| r.iter().any(|f| !f.trim().is_empty()));
    Ok(records)
}

/// The first line of many tables.
fn is_head(record: &[String]) -> bool {
    let first = record.first().map(|f| f.trim().to_lowercase());
    first.is_some_and(|f| ["sinf", "синф", "klass", "класс", "class"].contains(&f.as_str()))
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ImportResult {
    pub added: usize,
    /// Of them, by class.
    pub classes: BTreeMap<String, usize>,
    /// The rows that are here already, or twice in the file.
    pub duplicates: Vec<Named>,
    /// Are here too, but not active: perhaps they came back, perhaps it is another child.
    pub inactive: Vec<Inactive>,
    pub errors: usize,
    /// The first of them.
    pub wrong: Vec<Wrong>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    pub class: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Wrong {
    pub line: usize,
    pub why: WrongWhy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WrongWhy {
    Columns,
    Class,
    Name,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inactive {
    pub student_id: Uuid,
    pub class: String,
    pub name: String,
}

/// Same class and name: letter case, spaces and the kind of the apostrophe aside.
fn same_key(class: &str, name: &str) -> (String, String) {
    let key = |text: &str| {
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let one = |c| match c {
            '\u{2bb}' | '\u{2bc}' | '\u{2018}' | '\u{2019}' | '`' | '\u{b4}' => '\'',
            c => c,
        };
        words.to_lowercase().chars().map(one).collect::<String>()
    };
    (key(class), key(name))
}

/// Without `write` only tells what would happen.
pub fn import_csv(app: &App, path: &Path, write: bool) -> Result<ImportResult> {
    app.admin.key()?;
    let bytes = std::fs::read(path).map_err(AppError::file)?;
    let text = String::from_utf8(bytes).map_err(|_| AppError::new("csv_not_utf8"))?;
    // Of two with one name the active one counts.
    let mut known: HashMap<_, Option<Uuid>> = HashMap::new();
    for s in app.db.students()? {
        let left = (!s.active).then_some(s.student_id);
        let old = known.entry(same_key(&s.class, &s.name)).or_insert(left);
        *old = old.and(left);
    }
    let mut result = ImportResult::default();
    let mut new = Vec::new();
    for (n, (line, record)) in parse_csv(&text)?.into_iter().enumerate() {
        if n == 0 && is_head(&record) {
            continue;
        }
        let row = match record.as_slice() {
            [class, name] => match (class_name(class), student_name(name)) {
                (Ok(class), Ok(name)) => Ok((class, name)),
                (Err(_), _) => Err(WrongWhy::Class),
                _ => Err(WrongWhy::Name),
            },
            _ => Err(WrongWhy::Columns),
        };
        let (class, name) = match row {
            Ok(row) => row,
            Err(why) => {
                result.errors += 1;
                if result.wrong.len() < ERROR_LINES {
                    result.wrong.push(Wrong { line, why });
                }
                continue;
            }
        };
        if let Some(left) = known.insert(same_key(&class, &name), None) {
            match left {
                Some(student_id) => result.inactive.push(Inactive {
                    student_id,
                    class,
                    name,
                }),
                None => result.duplicates.push(Named { class, name }),
            }
            continue;
        }
        *result.classes.entry(class.clone()).or_default() += 1;
        new.push(StudentRow {
            student_id: Uuid::new_v4(),
            name,
            class,
            pin: None,
            active: true,
        });
    }
    result.added = new.len();
    if !write {
        return Ok(result);
    }
    app.db.insert_students(&new)?;
    let count = result.added.to_string();
    app.db.audit("students_import", None, Some(&count))?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::AuditFilter;
    use crate::org;
    use crate::testing::TempDir;
    use std::collections::HashSet;

    #[test]
    fn life_of_a_student() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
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
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        let a = add(&app, "Ali", "5-A").unwrap();
        add(&app, "Vali", "5-A").unwrap();
        let cards = make_pins(&app, &[a, Uuid::new_v4()]).unwrap();
        assert_eq!(cards.len(), 1);
        let card = &cards[0];
        assert_eq!((card.name.as_str(), card.pin.len()), ("Ali", 6));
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
    fn a_new_year_and_a_student_who_has_left() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        let ali = add(&app, "Ali", "5-A").unwrap();
        let vali = add(&app, "Vali", "6-A").unwrap();
        make_pins(&app, &[ali, vali]).unwrap();
        let of = |id| {
            let all = app.db.students().unwrap();
            all.into_iter().find(|s| s.student_id == id)
        };
        assert_eq!(
            move_class(&app, "5-A", "6-A").unwrap_err().code,
            "class_in_use"
        );
        assert_eq!(
            move_class(&app, "7-A", "8-A").unwrap_err().code,
            "not_found"
        );
        move_class(&app, "6-A", "7-A").unwrap();
        move_class(&app, "5-A", "6-A").unwrap();
        let moved = of(ali).unwrap();
        assert!(moved.class == "6-A" && moved.pin.is_some());

        // Who has left has no PIN, and is deleted with every trace.
        set_active(&app, ali, false).unwrap();
        assert_eq!(of(ali).unwrap().pin, None);
        let doc = |name: &str| {
            format!(
                r#"{{"title":"","questions":[],"rows":[{{"name":"{name}","class":"6-A","answers":[],"score":0}}]}}"#
            )
        };
        app.db
            .conn()
            .execute_batch(&format!(
                "INSERT INTO events (agent_pk, src_id, ts_ms, kind, detail, student_id) VALUES
                   ('a', 1, 1, 'login', '{{\"name\":\"Ali\"}}', '{ali}'),
                   ('a', 2, 2, 'login_fail', '{{\"name\":\"Ali\",\"student_id\":\"{ali}\"}}', NULL),
                   ('a', 3, 3, 'dns_ok', NULL, '{ali}');
                 INSERT INTO quiz_runs VALUES ('r', 'l', '', 1, '{}'), ('s', 'l', '', 1, '{}');",
                doc("Ali"),
                doc("Hasan")
            ))
            .unwrap();
        delete(&app, ali).unwrap();
        assert!(of(ali).is_none() && of(vali).is_some());
        let count = |sql: &str| -> i64 { app.db.conn().query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT COUNT(*) FROM events"), 1);
        assert_eq!(count("SELECT COUNT(student_id) FROM events"), 0);
        let named = "SELECT COUNT(*) FROM quiz_runs WHERE instr(doc, 'Ali') > 0";
        assert_eq!(count(named), 0);
        let others = "SELECT COUNT(*) FROM quiz_runs WHERE instr(doc, 'Hasan') > 0";
        assert_eq!(count(others), 1);
        // The audit names who it was about while the student is here.
        let audit = app.db.audit_page(&AuditFilter::default(), 100).unwrap();
        assert_eq!(audit[0].action, "student_delete");
        assert_eq!(audit[0].target.as_deref(), Some(&*ali.to_string()));
        let last = audit.last().unwrap();
        let page = |filter: AuditFilter| app.db.audit_page(&filter, 100).unwrap().len();
        let filter = AuditFilter::default;
        assert_eq!(
            page(AuditFilter {
                before: Some(last.id),
                ..filter()
            }),
            0
        );
        // The person of the application stands in every row.
        assert_eq!(last.who.as_deref(), Some("T"));
        assert_eq!(
            page(AuditFilter {
                who: Some("T".into()),
                ..filter()
            }),
            audit.len()
        );
        assert_eq!(
            page(AuditFilter {
                who: Some("X".into()),
                ..filter()
            }),
            0
        );
        let action = Some("student_delete".to_owned());
        assert_eq!(page(AuditFilter { action, ..filter() }), 1);
        assert_eq!(
            page(AuditFilter {
                to_ms: Some(last.ts_ms),
                ..filter()
            }),
            0
        );
        let from_ms = Some(last.ts_ms);
        assert_eq!(
            page(AuditFilter {
                from_ms,
                ..filter()
            }),
            audit.len()
        );
        assert!(audit
            .iter()
            .all(|a| !a.detail.clone().unwrap_or_default().contains("Ali")));
    }

    #[test]
    fn csv_parser() {
        let parse_csv = |text: &str| -> Vec<Vec<String>> {
            let records = super::parse_csv(text).unwrap().into_iter();
            records.map(|(_, record)| record).collect()
        };
        let semicolon = parse_csv("5-A;Ali\r\n5-B;Vali, Aliyev\n");
        assert_eq!(semicolon, v(&[&["5-A", "Ali"], &["5-B", "Vali, Aliyev"]]));
        let comma = parse_csv("5-A,Ali\n5-B;Vali");
        assert_eq!(comma, v(&[&["5-A", "Ali"], &["5-B;Vali"]]));
        let quoted = parse_csv("\u{feff}\"5-A\",\"Aliyev, \"\"Vali\"\"\"\n\n  \n\"10\nB\",X");
        assert_eq!(quoted, v(&[&["5-A", "Aliyev, \"Vali\""], &["10\nB", "X"]]));
        assert_eq!(
            parse_csv("a;b;c\n;\n;d;;\n"),
            v(&[&["a", "b", "c"], &["", "d"]])
        );
        assert!(parse_csv("").is_empty());
        let lines = super::parse_csv("a;b\n\n\"c\nd\";e\nf;g").unwrap();
        let lines: Vec<usize> = lines.into_iter().map(|(line, _)| line).collect();
        assert_eq!(lines, [1, 3, 5]);
        let open = super::parse_csv("a;b\nc;\"d\ne;f\n").unwrap_err();
        assert_eq!(
            (open.code.as_str(), &open.params["line"]),
            ("csv_quote", &2.into())
        );
    }

    #[test]
    fn csv_import_counts() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        add(&app, "Ali", "5-A").unwrap();
        let left = add(&app, "Olim", "5-A").unwrap();
        set_active(&app, left, false).unwrap();
        let file = dir.path().join("s.csv");
        let text =
            "Sinf;Ism\n5-A;ali\n5-A;Olim;;\n5-A;Vali\n5-a;VALI\n5-B;\n5-B;Hasan;x\n;Husan\n\n5-B;\"Husan\"\n";
        std::fs::write(&file, text).unwrap();
        let result = import_csv(&app, &file, false).unwrap();
        assert_eq!(list(&app).unwrap().len(), 2);
        assert_eq!(import_csv(&app, &file, true).unwrap(), result);
        let want = ImportResult {
            added: 2,
            classes: [("5-A".to_owned(), 1), ("5-B".to_owned(), 1)].into(),
            duplicates: [("5-A", "ali"), ("5-a", "VALI")]
                .map(|(class, name)| Named {
                    class: class.into(),
                    name: name.into(),
                })
                .into(),
            inactive: vec![Inactive {
                student_id: left,
                class: "5-A".into(),
                name: "Olim".into(),
            }],
            errors: 3,
            wrong: [
                (6, WrongWhy::Name),
                (7, WrongWhy::Columns),
                (8, WrongWhy::Class),
            ]
            .map(|(line, why)| Wrong { line, why })
            .into(),
        };
        assert_eq!(result, want);
        assert_eq!(list(&app).unwrap().len(), 4);
        std::fs::write(&file, [0xff, 0xfe, 0x41]).unwrap();
        assert_eq!(
            import_csv(&app, &file, true).unwrap_err().code,
            "csv_not_utf8"
        );
    }
}
