//! Who sits at which computer (7.2.2).

use crate::app::App;
use crate::db::{last_class_key, Seats};
use crate::engine::active_rows;
use crate::error::{AppError, Result};
use crate::{known, rooms};
use linor_core::crypto::Pk;
use linor_core::policy::base::LoginMode;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pupil {
    pub student_id: Uuid,
    pub name: String,
    pub class: String,
}

/// Active students and their seats at the computers of a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Seating {
    pub students: Vec<Pupil>,
    pub seats: Seats,
    /// The class of the last lesson here (7.2.4).
    pub last_class: Option<String>,
    /// The students come by their seats, so a class must be chosen.
    pub by_seats: bool,
}

fn computers(app: &App, room_id: Uuid) -> Result<HashSet<Pk>> {
    let rows = active_rows(app, room_id)?;
    Ok(rows.into_iter().map(|a| a.agent_pk).collect())
}

fn pupils(app: &App) -> Result<Vec<Pupil>> {
    let rows = app.db.students()?.into_iter().filter(|s| s.active);
    Ok(rows
        .map(|s| Pupil {
            student_id: s.student_id,
            name: s.name,
            class: s.class,
        })
        .collect())
}

/// Open also without the password of the administrator: a teacher seats the class.
pub fn get(app: &App, room_id: Uuid) -> Result<Seating> {
    let pcs = computers(app, room_id)?;
    let mut seats = app.db.seats()?;
    for places in seats.values_mut() {
        places.retain(|pk, _| pcs.contains(pk));
    }
    let here = rooms::classes(app, room_id)?;
    let mut students = pupils(app)?;
    // The computers of this room do not know the others.
    students.retain(|s| here.is_empty() || here.contains(&s.class));
    let mode = known::policy(app, room_id)?.map(|p| p.settings.login.mode);
    Ok(Seating {
        students,
        seats,
        by_seats: mode == Some(LoginMode::Seat),
        last_class: app
            .db
            .meta(&last_class_key(room_id))?
            .filter(|class| !class.is_empty()),
    })
}

/// Replaces the seats of the given classes in the room.
pub fn set(app: &App, room_id: Uuid, seats: &Seats) -> Result<()> {
    let pcs = computers(app, room_id)?;
    let pupils = pupils(app)?;
    let classes: HashMap<Uuid, &str> = pupils
        .iter()
        .map(|p| (p.student_id, p.class.as_str()))
        .collect();
    for (class, places) in seats {
        let mut seen = HashSet::new();
        for (pk, id) in places {
            // The list on the screen may be older than the last change.
            if !pcs.contains(pk) || classes.get(id) != Some(&class.as_str()) {
                return Err(AppError::new("not_found"));
            }
            if !seen.insert(id) {
                return Err(AppError::new("bad_request"));
            }
        }
    }
    app.db.set_seats(&pcs, seats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::ACTIVE;
    use crate::testing::TempDir;
    use crate::{org, rooms, students};
    use linor_core::crypto::KeyPair;
    use std::collections::BTreeMap;

    #[test]
    fn a_class_takes_its_seats() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        let ali = students::add(&app, "Ali", "5-A").unwrap();
        let vali = students::add(&app, "Vali", "5-A").unwrap();
        let guli = students::add(&app, "Guli", "5-B").unwrap();
        let room = rooms::create(&app, "A").unwrap();
        let other = rooms::create(&app, "B").unwrap();
        let pk = || KeyPair::generate().unwrap().public();
        let (one, two, far) = (pk(), pk(), pk());
        for (pk, room) in [(&one, room), (&two, room), (&far, other)] {
            app.db.insert_agent(pk, room, "PC", ACTIVE).unwrap();
        }
        // The seats need no password.
        app.admin.lock();
        let class = |class: &str, places: &[(&Pk, Uuid)]| -> Seats {
            let places = places.iter().map(|(pk, id)| ((*pk).clone(), *id));
            BTreeMap::from([(class.to_owned(), places.collect())])
        };
        let first = class("5-A", &[(&one, ali), (&two, vali)]);
        set(&app, room, &first).unwrap();
        set(&app, room, &class("5-B", &[(&one, guli)])).unwrap();
        set(&app, other, &class("5-A", &[(&far, ali)])).unwrap();

        let refused = |seats: Seats| set(&app, room, &seats).unwrap_err().code;
        assert_eq!(refused(class("5-A", &[(&far, ali)])), "not_found");
        assert_eq!(refused(class("5-A", &[(&one, guli)])), "not_found");
        let twice = class("5-A", &[(&one, ali), (&two, ali)]);
        assert_eq!(refused(twice), "bad_request");
        let seating = get(&app, room).unwrap();
        assert_eq!(seating.students.len(), 3);
        assert!(!seating.by_seats);
        assert_eq!(seating.seats["5-A"], first["5-A"]);
        assert_eq!(seating.seats["5-B"].len(), 1);

        // Only this class in this room changes.
        set(&app, room, &class("5-A", &[(&two, ali)])).unwrap();
        let seats = app.db.seats().unwrap();
        assert_eq!(
            seats["5-A"],
            BTreeMap::from([(two.clone(), ali), (far.clone(), ali)])
        );
        assert_eq!(seats["5-B"], BTreeMap::from([(one.clone(), guli)]));

        // A student who left the class has no seat in it.
        app.db.update_student(guli, "Guli", "6-B").unwrap();
        app.db.set_student_active(ali, false).unwrap();
        assert!(app.db.seats().unwrap().is_empty());
    }
}
