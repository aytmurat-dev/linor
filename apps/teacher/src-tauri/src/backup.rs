//! What the backup holds besides the key, the rooms and the computers (8.7).

use crate::app::App;
use crate::db::{
    last_class_key, room_classes_key, scan_key, Extra, KeptLesson, PolicyRow, Published, Seats,
    StudentRow, TemplateRow, M_DEMO_MBPS, M_LANG, M_NET_MBPS, M_RECOVERY_MS, M_RECOVERY_PK,
    M_RELAY_URL, M_REVOCATIONS_DOC, M_REVOCATIONS_EXTRA, M_REVOCATIONS_SERIAL, M_ROSTER_DOC,
    M_ROSTER_SERIAL,
};
use crate::error::{AppError, Result};
use crate::exam::ExamExtra;
use crate::org::{class_name, student_name, template_name};
use crate::{revocations, templates};
use linor_core::consts::SERIAL_MAX;
use linor_core::crypto::Pk;
use linor_core::doc::{DocKind, PermitDoc, RevocationsDoc, RosterDoc, SignedDoc};
use linor_core::policy::base::PolicySettings;
use linor_core::policy::{BasePolicy, Layer};
use linor_core::time::now_ms;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

/// Rosters that may be newer than the backup. Less than `SERIAL_JUMP_MAX`.
const RESTORE_GAP: u64 = 100;

/// Every field is missing in the files of the earlier versions.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct More {
    permits: Vec<Permit>,
    policies: Vec<Policy>,
    templates: Vec<Template>,
    students: Vec<Student>,
    /// Class, then computer, then student.
    seats: Seats,
    /// The history of the attendance.
    lessons: Vec<KeptLesson>,
    roster_doc: Option<SignedDoc>,
    revocations_doc: Option<SignedDoc>,
    revocations_extra: Vec<Uuid>,
    settings: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Permit {
    doc: SignedDoc,
    /// Belongs to the application that wrote the file.
    mine: bool,
    revoked: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct Policy {
    room_id: Uuid,
    draft: PolicySettings,
    published: Option<SignedDoc>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Template {
    template_id: Uuid,
    name: String,
    layer: Layer,
    #[serde(default)]
    extra: ExamExtra,
}

#[derive(Debug, Serialize, Deserialize)]
struct Student {
    student_id: Uuid,
    name: String,
    class: String,
    /// Salt and hash.
    pin: Option<(String, String)>,
    active: bool,
}

fn setting_keys(rooms: &HashSet<Uuid>) -> Vec<String> {
    let mut keys = [
        M_LANG,
        M_DEMO_MBPS,
        M_NET_MBPS,
        M_RELAY_URL,
        M_RECOVERY_PK,
        M_RECOVERY_MS,
    ]
    .map(String::from)
    .to_vec();
    for id in rooms {
        keys.extend([last_class_key(*id), room_classes_key(*id), scan_key(*id)]);
    }
    keys
}

pub fn collect(app: &App) -> Result<More> {
    let db = &app.db;
    let rooms: HashSet<Uuid> = db.rooms()?.into_iter().map(|r| r.room_id).collect();
    let mut policies = Vec::new();
    for room_id in &rooms {
        let row = db.policy(*room_id)?;
        policies.push(Policy {
            room_id: *room_id,
            draft: row.draft,
            published: row.published.map(|p| p.doc),
        });
    }
    let mut settings = BTreeMap::new();
    for key in setting_keys(&rooms) {
        if let Some(value) = db.meta(&key)? {
            settings.insert(key, value);
        }
    }
    let roster = db.meta(M_ROSTER_DOC)?;
    let permits = db.permits()?.into_iter().map(|p| Permit {
        doc: p.doc,
        mine: p.mine,
        revoked: p.revoked,
    });
    let templates = db.templates()?.into_iter().map(|t| Template {
        template_id: t.template_id,
        name: t.name,
        layer: t.layer,
        extra: t.extra,
    });
    let students = db.students()?.into_iter().map(|s| Student {
        student_id: s.student_id,
        name: s.name,
        class: s.class,
        pin: s.pin,
        active: s.active,
    });
    Ok(More {
        permits: permits.collect(),
        policies,
        templates: templates.collect(),
        students: students.collect(),
        seats: db.seats()?,
        lessons: db.kept_lessons()?,
        roster_doc: roster.map(|t| serde_json::from_str(&t)).transpose()?,
        revocations_doc: revocations::stored_doc(app)?,
        revocations_extra: revocations::extra(app)?,
        settings,
    })
}

impl More {
    /// Permit of the application that wrote the file, unless it is revoked.
    pub fn former_permit(&self) -> Option<Uuid> {
        let row = self.permits.iter().find(|p| p.mine && !p.revoked)?;
        Some(row.doc.payload::<PermitDoc>().ok()?.serial)
    }

    /// Checks the documents. `permit` is the new permit of this application, which signs the
    /// templates.
    pub fn check(
        self,
        app: &App,
        org_pk: &Pk,
        rooms: &HashSet<Uuid>,
        permit: &SignedDoc,
    ) -> Result<Extra> {
        let bad = || AppError::new("bad_backup");
        let mut extra = Extra::default();
        for p in self.permits {
            let signed = p.doc.kind == DocKind::Permit && p.doc.signer == *org_pk;
            if !signed || !p.doc.verify_sig() {
                return Err(bad());
            }
            let permit: PermitDoc = p.doc.payload().map_err(|_| bad())?;
            extra.permits.push((permit, p.doc, p.revoked));
        }
        let mut seen = HashSet::new();
        for p in self.policies {
            if !rooms.contains(&p.room_id) || !seen.insert(p.room_id) {
                return Err(bad());
            }
            let published = p.published.map(|doc| {
                let policy: BasePolicy = doc.payload().map_err(|_| bad())?;
                let fits = doc.kind == DocKind::PolicyBase
                    && doc.verify_sig()
                    && policy.room_id == p.room_id
                    && policy.serial <= SERIAL_MAX;
                let serial = policy.serial;
                fits.then_some(Published { serial, doc }).ok_or_else(bad)
            });
            let row = PolicyRow {
                draft: p.draft,
                published: published.transpose()?,
            };
            extra.policies.push((p.room_id, row));
        }
        let mut seen = HashSet::new();
        for t in self.templates {
            if t.layer.validate().is_err() || !seen.insert(t.template_id) {
                return Err(bad());
            }
            let name = template_name(&t.name).map_err(|_| bad())?;
            let doc = templates::sign(app, t.template_id, &name, &t.layer, permit.clone())?;
            extra.templates.push(TemplateRow {
                template_id: t.template_id,
                name,
                layer: t.layer,
                doc,
                updated_ms: now_ms(),
                extra: t.extra,
            });
        }
        let mut seen = HashSet::new();
        for s in self.students {
            if !seen.insert(s.student_id) {
                return Err(bad());
            }
            extra.students.push(StudentRow {
                student_id: s.student_id,
                name: student_name(&s.name).map_err(|_| bad())?,
                class: class_name(&s.class).map_err(|_| bad())?,
                pin: s.pin,
                active: s.active,
            });
        }
        extra.seats = self.seats;
        let mut seen = HashSet::new();
        for lesson in self.lessons {
            // The room may have been deleted since.
            let mut there = HashSet::new();
            let twice = lesson
                .attendance
                .iter()
                .any(|a| !there.insert(a.student_id));
            if twice || class_name(&lesson.class).is_err() || !seen.insert(lesson.lesson_id) {
                return Err(bad());
            }
            extra.lessons.push(lesson);
        }
        let keys = setting_keys(rooms);
        extra.meta = self.settings.into_iter().collect();
        extra.meta.retain(|(key, _)| keys.contains(key));
        if let Some(doc) = self.roster_doc {
            let roster: RosterDoc = doc.payload().map_err(|_| bad())?;
            if doc.kind != DocKind::Roster || !doc.verify_sig() || roster.serial > SERIAL_MAX {
                return Err(bad());
            }
            let text = serde_json::to_string(&doc)?;
            extra.meta.push((M_ROSTER_DOC.into(), text));
            // Rosters may have been published after this file: the next number has to be above
            // theirs, and until then the page asks to publish again (V11C-14).
            let serial = (roster.serial + RESTORE_GAP).min(SERIAL_MAX).to_string();
            extra.meta.push((M_ROSTER_SERIAL.into(), serial));
        }
        if let Some(doc) = self.revocations_doc {
            let list: RevocationsDoc = doc.payload().map_err(|_| bad())?;
            let signed = doc.kind == DocKind::Revocations && doc.signer == *org_pk;
            if !signed || !doc.verify_sig() || list.serial > SERIAL_MAX {
                return Err(bad());
            }
            let text = serde_json::to_string(&doc)?;
            extra.meta.push((M_REVOCATIONS_DOC.into(), text));
            let serial = list.serial.to_string();
            extra.meta.push((M_REVOCATIONS_SERIAL.into(), serial));
        }
        let more = serde_json::to_string(&self.revocations_extra)?;
        extra.meta.push((M_REVOCATIONS_EXTRA.into(), more));
        Ok(extra)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use crate::{org, permits_tests, policy, rooms, roster, students};
    use linor_core::crypto::KeyPair;

    #[tokio::test]
    async fn everything_moves_to_another_computer() {
        let (dir, dir2) = (TempDir::new(), TempDir::new());
        let first = App::open(dir.path()).unwrap();
        org::create(&first, "Maktab", "Ustoz", "olma-anor-1").unwrap();
        let room = rooms::create(&first, "9-xona").unwrap();
        let db = &first.db;
        let pc = KeyPair::generate().unwrap().public();
        db.insert_agent(&pc, room, "PC-1", crate::db::ACTIVE)
            .unwrap();
        db.set_agent_seat(&pc, (40, 120)).unwrap();
        // A second teacher with a permit that is revoked.
        let gone_dir = TempDir::new();
        let gone_app = App::open(gone_dir.path()).unwrap();
        permits_tests::enter(&first, &gone_app, &gone_dir, "Karim", false);
        let gone = db.permits().unwrap().into_iter().find(|p| !p.mine).unwrap();
        let gone = gone.permit.serial;
        revocations::revoke(&first, gone).unwrap();

        let layer = Layer::default();
        let extra = ExamExtra {
            apps: vec!["chrome.exe".into()],
            mute: true,
        };
        crate::templates::store(&first, "Test", &layer, &extra).unwrap();
        let mut draft = db.policy(room).unwrap().draft;
        draft.guard.block = vec!["example.com".parse().unwrap()];
        db.set_draft(room, &draft).unwrap();
        policy::publish(&first, room, false).await.unwrap();
        let ali = students::add(&first, "Ali", "5-A").unwrap();
        let old = students::add(&first, "Eski", "5-A").unwrap();
        db.set_student_active(old, false).unwrap();
        db.set_student_pins(&[(ali, "aa".into(), "bb".into())])
            .unwrap();
        let seats = Seats::from([("5-A".into(), BTreeMap::from([(pc.clone(), ali)]))]);
        db.set_seats(&HashSet::from([pc.clone()]), &seats).unwrap();
        roster::publish(&first).unwrap();
        let lesson = Uuid::new_v4();
        db.lesson_started(lesson, room, Some("5-A"), 1_000).unwrap();
        // Written by an earlier version.
        let row = "INSERT INTO attendance (lesson_id, student_id, agent_pk, ts_ms) VALUES (?1, ?2, '', 1)";
        let ids = [lesson.to_string(), ali.to_string()];
        db.conn().execute(row, ids).unwrap();
        db.set_meta(M_LANG, "ru").unwrap();
        db.set_scan_ranges(room, &["10.1.0.0/24".into()]).unwrap();

        let file = dir.path().join("b.lnrkey");
        org::export_backup(&first, &file).unwrap();
        let second = App::open(dir2.path()).unwrap();
        let former = org::restore(&second, &file, "olma-anor-1", "Yangi").unwrap();

        let new = &second.db;
        assert_eq!(new.policy(room).unwrap(), db.policy(room).unwrap());
        assert!(new.policy(room).unwrap().published.is_some());
        assert_eq!(new.students().unwrap(), db.students().unwrap());
        assert_eq!(new.seats().unwrap(), seats);
        let lessons = new.kept_lessons().unwrap();
        assert_eq!(lessons, db.kept_lessons().unwrap());
        assert!(lessons.len() == 1 && lessons[0].attendance.len() == 1);
        assert_eq!(new.agent(&pc).unwrap().seat, Some((40, 120)));
        for key in [
            M_LANG,
            M_ROSTER_DOC,
            M_REVOCATIONS_DOC,
            M_REVOCATIONS_SERIAL,
            M_REVOCATIONS_EXTRA,
        ] {
            assert!(new.meta(key).unwrap().is_some());
            assert_eq!(new.meta(key).unwrap(), db.meta(key).unwrap());
        }
        let info = roster::info(&second).unwrap();
        assert!(info.serial == 1 && info.stale);
        assert_eq!(new.meta(M_ROSTER_SERIAL).unwrap().unwrap(), "101");
        assert_eq!(new.scan_ranges(room).unwrap(), ["10.1.0.0/24"]);
        let templates = new.templates().unwrap();
        assert_eq!(
            (templates[0].name.as_str(), &templates[0].layer),
            ("Test", &layer)
        );
        assert_eq!(templates[0].extra, extra);
        assert_eq!(templates[0].doc.signer, second.teacher.public());

        // The table has the permits of the old computer; its own is not ours any more.
        let mine = db.permits().unwrap().into_iter().find(|p| p.mine).unwrap();
        assert_eq!(former, Some(mine.permit.serial));
        let rows = new.permits().unwrap();
        let state = |id| {
            let row = rows.iter().find(|p| p.permit.serial == id).unwrap();
            (row.mine, row.revoked)
        };
        assert_eq!(rows.len(), 3);
        assert_eq!(state(gone), (false, true));
        assert_eq!(state(mine.permit.serial), (false, false));
        assert_eq!(org::former(&second).unwrap(), former);
        revocations::revoke(&second, mine.permit.serial).unwrap();
        assert_eq!(org::former(&second).unwrap(), None);
        assert!(revocations::is_revoked(&second, mine.permit.serial).unwrap());
        assert!(new.my_permit().unwrap().is_some());
    }

    #[test]
    fn files_of_the_first_version_and_damaged_ones() {
        let (dir, dir2) = (TempDir::new(), TempDir::new());
        let first = App::open(dir.path()).unwrap();
        org::create(&first, "Maktab", "Ustoz", "olma-anor-1").unwrap();
        let room = rooms::create(&first, "9-xona").unwrap();
        let file = dir.path().join("b.lnrkey");
        let full = org::open_copy(&first);

        let mut old = full.clone();
        for name in [
            "permits",
            "policies",
            "templates",
            "students",
            "seats",
            "roster_doc",
            "settings",
        ] {
            assert!(
                old.as_object_mut().unwrap().remove(name).is_some(),
                "{name}"
            );
        }
        std::fs::write(&file, old.to_string()).unwrap();
        let second = App::open(dir2.path()).unwrap();
        assert_eq!(
            org::restore(&second, &file, "olma-anor-1", "X").unwrap(),
            None
        );
        assert!(second.db.policy(room).unwrap().published.is_none());

        let mut foreign = full;
        foreign["permits"][0]["doc"]["signer"] =
            serde_json::to_value(KeyPair::generate().unwrap().public()).unwrap();
        std::fs::write(&file, foreign.to_string()).unwrap();
        let dir3 = TempDir::new();
        let third = App::open(dir3.path()).unwrap();
        let error = org::restore(&third, &file, "olma-anor-1", "X").unwrap_err();
        assert_eq!(error.code, "bad_backup");
        // Nothing is written before the checks.
        org::check_new(&third).unwrap();
    }
}
