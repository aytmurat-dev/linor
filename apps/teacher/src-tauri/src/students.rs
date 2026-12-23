//! Students of the organization (7.1).

use crate::app::App;
use crate::db::StudentRow;
use crate::error::Result;
use crate::org::{class_name, student_name};
use serde::Serialize;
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
}
