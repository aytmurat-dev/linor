//! The signed roster of the students and its delivery (7.1.5, 7.1.6).

use crate::app::App;
use crate::db::{M_ROSTER_DOC, M_ROSTER_SERIAL};
use crate::error::{AppError, Result};
use crate::policy::REQUEST_EXTRA;
use linor_core::consts::{MAX_JSON_FRAME, ROSTER_MAX, SERIAL_MAX};
use linor_core::doc::{sign_doc, DocKind, RosterDoc, RosterPin, RosterStudent};
use linor_core::time::now_ms;
use std::collections::{BTreeMap, HashSet};

/// Serial of the newest roster known here; 0 before the first one.
pub fn serial(app: &App) -> Result<u64> {
    let stored = app.db.meta(M_ROSTER_SERIAL)?;
    Ok(stored
        .map(|s| s.parse())
        .transpose()
        .map_err(AppError::internal)?
        .unwrap_or(0))
}

/// The payload from the active students and the seats of these students (F.7).
pub fn payload(app: &App, serial: u64) -> Result<RosterDoc> {
    let students: Vec<RosterStudent> = app
        .db
        .students()?
        .into_iter()
        .filter(|s| s.active)
        .map(|s| RosterStudent {
            id: s.student_id,
            name: s.name,
            class: s.class,
            pin: s.pin.map(|(salt, hash)| RosterPin { salt, hash }),
        })
        .collect();
    if students.len() > ROSTER_MAX {
        return Err(AppError::new("too_large"));
    }
    let ids: HashSet<_> = students.iter().map(|s| s.id).collect();
    let mut seats: BTreeMap<String, BTreeMap<_, _>> = BTreeMap::new();
    for (class, pk, id) in app.db.seats()? {
        if ids.contains(&id) {
            seats.entry(class).or_default().insert(pk, id);
        }
    }
    Ok(RosterDoc {
        serial,
        issued_ms: now_ms(),
        students,
        seats,
    })
}

/// Signs the roster with the next serial and stores it; the delivery takes it from there.
pub fn publish(app: &App) -> Result<u64> {
    let org = app.admin.key()?;
    let serial = serial(app)? + 1;
    if serial > SERIAL_MAX {
        return Err(AppError::internal("no serials are left"));
    }
    let doc = sign_doc(DocKind::Roster, &payload(app, serial)?, &org, None)?;
    // A larger request cannot be sent, which would look like a network error for ever.
    let text = serde_json::to_string(&doc)?;
    if text.len() + REQUEST_EXTRA > MAX_JSON_FRAME {
        return Err(AppError::new("too_large"));
    }
    app.db.set_meta(M_ROSTER_DOC, &text)?;
    app.db.set_meta(M_ROSTER_SERIAL, &serial.to_string())?;
    app.db.mark_changed()?;
    Ok(serial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::org;
    use crate::students;
    use crate::testing::TempDir;
    use linor_core::crypto::KeyPair;
    use rusqlite::params;
    use uuid::Uuid;

    #[test]
    fn payload_and_publishing() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "password1").unwrap();
        assert_eq!(serial(&app).unwrap(), 0);
        let ali = students::add(&app, "Ali", "5-A").unwrap();
        let vali = students::add(&app, "Vali", "5-A").unwrap();
        students::make_pins(&app, &[ali]).unwrap();
        students::set_active(&app, vali, false).unwrap();
        let pc = KeyPair::generate().unwrap().public();
        for (pk, id) in [(&pc, ali), (&KeyPair::generate().unwrap().public(), vali)] {
            app.db
                .conn()
                .execute(
                    "INSERT INTO seats (class, agent_pk, student_id) VALUES ('5-A', ?1, ?2)",
                    params![pk.as_str(), id.to_string()],
                )
                .unwrap();
        }

        assert_eq!(publish(&app).unwrap(), 1);
        assert_eq!(publish(&app).unwrap(), 2);
        let doc = app.db.meta(M_ROSTER_DOC).unwrap().unwrap();
        let doc: linor_core::doc::SignedDoc = serde_json::from_str(&doc).unwrap();
        assert!(doc.verify_sig() && doc.kind == DocKind::Roster);
        assert_eq!(doc.signer, app.org_pk().unwrap().unwrap());
        let roster: RosterDoc = doc.payload().unwrap();
        assert_eq!(roster.serial, 2);
        // The inactive student and the seat are left out.
        assert_eq!(roster.students.len(), 1);
        assert_eq!(roster.students[0].id, ali);
        assert!(roster.students[0].pin.is_some());
        assert_eq!(roster.seats["5-A"], BTreeMap::from([(pc, ali)]));

        app.admin.lock();
        assert_eq!(publish(&app).unwrap_err().code, "admin_locked");
    }

    #[test]
    fn at_most_two_thousand_students() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "password1").unwrap();
        for i in 0..=ROSTER_MAX {
            let row = crate::db::StudentRow {
                student_id: Uuid::new_v4(),
                name: format!("O'quvchi {i}"),
                class: "5-A".into(),
                pin: None,
                active: i > 0,
            };
            app.db.insert_student(&row).unwrap();
        }
        assert_eq!(publish(&app).unwrap(), 1);
        let all = app.db.students().unwrap();
        for s in all.iter().filter(|s| !s.active) {
            app.db.set_student_active(s.student_id, true).unwrap();
        }
        assert_eq!(publish(&app).unwrap_err().code, "too_large");
        assert_eq!(serial(&app).unwrap(), 1);
    }
}
