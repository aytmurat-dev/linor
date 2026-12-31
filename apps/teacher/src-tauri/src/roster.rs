//! The signed roster of the students and its delivery (7.1.5, 7.1.6).

use crate::agents::carry;
use crate::app::App;
use crate::db::{room_roster_key, ACTIVE, M_ROSTER_DOC, M_ROSTER_SERIAL};
use crate::error::{AppError, Result};
use crate::policy::REQUEST_EXTRA;
use crate::rooms;
use futures_util::StreamExt;
use linor_core::consts::{MAX_JSON_FRAME, ROSTER_MAX, SERIAL_JUMP_MAX, SERIAL_MAX};
use linor_core::crypto::Pk;
use linor_core::doc::{sign_doc, DocKind, RosterDoc, RosterPin, RosterStudent, SignedDoc};
use linor_core::time::now_ms;
use serde::Serialize;
use serde_json::Value;
use std::collections::hash_map::{Entry, HashMap};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

const SYNC_EVERY: Duration = Duration::from_secs(30);
const PARALLEL: usize = 8;

/// Serial of the newest roster known here; 0 before the first one.
pub fn serial(app: &App) -> Result<u64> {
    let stored = app.db.meta(M_ROSTER_SERIAL)?;
    Ok(stored
        .map(|s| s.parse())
        .transpose()
        .map_err(AppError::internal)?
        .unwrap_or(0))
}

fn read_doc(app: &App, key: &str) -> Result<Option<(RosterDoc, SignedDoc)>> {
    let Some(text) = app.db.meta(key)?.filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    let doc: SignedDoc = serde_json::from_str(&text)?;
    Ok(Some((doc.payload()?, doc)))
}

/// The roster with every class.
pub fn stored_doc(app: &App) -> Result<Option<(u64, SignedDoc)>> {
    Ok(read_doc(app, M_ROSTER_DOC)?.map(|(roster, doc)| (roster.serial, doc)))
}

/// A computer keeps only the students who may sit at it: somebody who takes its disk finds a
/// PIN of 4 digits in minutes (V01S-05). No classes: the room is for all of them.
fn only(classes: &[String], mut roster: RosterDoc) -> RosterDoc {
    if !classes.is_empty() {
        roster.students.retain(|s| classes.contains(&s.class));
        roster.seats.retain(|class, _| classes.contains(class));
    }
    roster
}

/// What the computers of the room get of the publication `serial`; `full` is the whole roster.
fn doc_of(app: &App, room_id: Uuid, serial: u64, full: &SignedDoc) -> Result<Option<SignedDoc>> {
    if let Some((_, doc)) =
        read_doc(app, &room_roster_key(room_id))?.filter(|(roster, _)| roster.serial == serial)
    {
        return Ok(Some(doc));
    }
    // The classes were chosen after the publication: nobody gets the rest of the school.
    let all = rooms::classes(app, room_id)?.is_empty();
    Ok(all.then(|| full.clone()))
}

fn students(app: &App) -> Result<Vec<RosterStudent>> {
    let rows = app.db.students()?.into_iter();
    Ok(rows
        .filter(|s| s.active)
        .map(|s| RosterStudent {
            id: s.student_id,
            name: s.name,
            class: s.class,
            pin: s.pin.map(|(salt, hash)| RosterPin { salt, hash }),
        })
        .collect())
}

/// The payload from the active students and the seats of these students (F.7).
pub fn payload(app: &App, serial: u64) -> Result<RosterDoc> {
    let students = students(app)?;
    if students.len() > ROSTER_MAX {
        return Err(AppError::new("too_large"));
    }
    Ok(RosterDoc {
        serial,
        issued_ms: now_ms(),
        students,
        seats: app.db.seats()?,
    })
}

/// Signs the roster with the next serial and stores it; the delivery takes it from there.
pub fn publish(app: &App) -> Result<u64> {
    let org = app.admin.key()?;
    let serial = serial(app)? + 1;
    if serial > SERIAL_MAX {
        return Err(AppError::internal("no serials are left"));
    }
    let roster = payload(app, serial)?;
    let doc = sign_doc(DocKind::Roster, &roster, &org, None)?;
    // A larger request cannot be sent, which would look like a network error for ever.
    let text = serde_json::to_string(&doc)?;
    if text.len() + REQUEST_EXTRA > MAX_JSON_FRAME {
        return Err(AppError::new("too_large"));
    }
    for room in app.db.rooms()? {
        let classes = rooms::classes(app, room.room_id)?;
        let own = if classes.is_empty() {
            String::new()
        } else {
            let roster = only(&classes, roster.clone());
            serde_json::to_string(&sign_doc(DocKind::Roster, &roster, &org, None)?)?
        };
        app.db.set_meta(&room_roster_key(room.room_id), &own)?;
    }
    app.db.set_meta(M_ROSTER_DOC, &text)?;
    app.db.set_meta(M_ROSTER_SERIAL, &serial.to_string())?;
    app.db.mark_changed()?;
    Ok(serial)
}

// ---- delivery (7.1.6) ----

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// The computer keeps the roster with this serial.
    Keeps(u64),
    /// Not sent there again.
    Refused(AppError),
    /// Sent again in the next cycle.
    Retry,
}

/// What the answer to `roster.put` of the roster `serial` means.
fn outcome(serial: u64, answer: Result<()>) -> Outcome {
    let e = match answer {
        Ok(()) => return Outcome::Keeps(serial),
        Err(e) => e,
    };
    if e.is_network() {
        return Outcome::Retry;
    }
    let stored = e.params.get("stored_serial").and_then(Value::as_u64);
    match stored {
        // Equal or newer there, for example after a restore from an older backup here. The
        // number has no signature, so one computer must not use up all the serials.
        Some(stored)
            if e.code == "conflict"
                && (serial..=serial.saturating_add(SERIAL_JUMP_MAX)).contains(&stored) =>
        {
            Outcome::Keeps(stored)
        }
        _ => Outcome::Refused(e),
    }
}

/// One cycle: every active computer on the local network gets the newest roster.
pub async fn sync(app: &App) -> Result<()> {
    let Some((serial, doc)) = stored_doc(app)? else {
        return Ok(());
    };
    let sync = app.db.roster_sync()?;
    let mut docs = HashMap::new();
    let agents = app
        .db
        .agents()?
        .into_iter()
        // Names and PINs go only to a computer that an administrator has approved with a
        // signature.
        .filter(|a| a.state == ACTIVE && a.membership_doc.is_some())
        .filter(|a| sync.get(a.agent_pk.as_str()).copied().unwrap_or(0) < serial)
        .filter(|a| !app.roster_refused.holds(&a.agent_pk, serial))
        .filter(|a| app.engine.address(&a.agent_pk).is_ok());
    let mut waiting: Vec<(Pk, Arc<SignedDoc>)> = Vec::new();
    for agent in agents {
        let of_room = match docs.entry(agent.room_id) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => {
                new.insert(doc_of(app, agent.room_id, serial, &doc)?.map(Arc::new))
            }
        };
        waiting.extend(of_room.clone().map(|doc| (agent.agent_pk, doc)));
    }
    futures_util::stream::iter(waiting)
        .for_each_concurrent(PARALLEL, |(pk, doc)| async move {
            let answer = carry(app, &pk, "roster.put", SignedDoc::clone(&doc)).await;
            let stored = match outcome(serial, answer) {
                Outcome::Keeps(kept) => app
                    .db
                    .roster_sent(&pk, kept)
                    .and_then(|()| app.db.raise_meta(M_ROSTER_SERIAL, kept)),
                Outcome::Refused(e) => {
                    tracing::info!(agent = %pk, "roster refused: {e}");
                    app.roster_refused.add(&pk, serial, &e);
                    Ok(())
                }
                Outcome::Retry => Ok(()),
            };
            if let Err(e) = stored {
                tracing::error!(agent = %pk, "roster: {e}");
            }
        })
        .await;
    Ok(())
}

/// Works also while the administration section is closed: the roster is signed already.
pub async fn sync_loop(app: Arc<App>) {
    let mut every = tokio::time::interval(SYNC_EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        if let Err(e) = sync(&app).await {
            tracing::error!("roster: {e}");
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RosterRefusal {
    pub pc_name: String,
    pub code: String,
}

/// State of the roster for the students sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RosterInfo {
    /// Serial of the stored roster; 0 before the first one.
    pub serial: u64,
    /// A computer keeps a newer roster than this application: it has to be published again.
    pub stale: bool,
    /// The students or their seats changed after the publication (7.2.3).
    pub unpublished: bool,
    /// Students that the publication does not have.
    pub added: usize,
    pub total: usize,
    pub synced: usize,
    pub refused: Vec<RosterRefusal>,
}

/// The students, their seats or the classes of a room are not as in the publication.
fn unpublished(app: &App, published: Option<&RosterDoc>) -> Result<bool> {
    let now = (students(app)?, app.db.seats()?);
    let Some(published) = published else {
        return Ok(now != Default::default());
    };
    if (&published.students, &published.seats) != (&now.0, &now.1) {
        return Ok(true);
    }
    for room in app.db.rooms()? {
        let own = read_doc(app, &room_roster_key(room.room_id))?.map(|(roster, _)| roster);
        let classes = rooms::classes(app, room.room_id)?;
        let wanted = (!classes.is_empty()).then(|| only(&classes, published.clone()));
        if own != wanted {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn info(app: &App) -> Result<RosterInfo> {
    app.admin.check()?;
    let published = read_doc(app, M_ROSTER_DOC)?.map(|(roster, _)| roster);
    let serial = published.as_ref().map_or(0, |r| r.serial);
    let sync = app.db.roster_sync()?;
    let agents: Vec<_> = app
        .db
        .agents()?
        .into_iter()
        .filter(|a| a.state == ACTIVE)
        .collect();
    let has = |pk: &Pk| sync.get(pk.as_str()).is_some_and(|&s| s >= serial);
    let old: HashSet<Uuid> = (published.iter().flat_map(|r| &r.students))
        .map(|s| s.id)
        .collect();
    Ok(RosterInfo {
        added: (students(app)?.iter())
            .filter(|s| !old.contains(&s.id))
            .count(),
        serial,
        stale: self::serial(app)? > serial,
        unpublished: unpublished(app, published.as_ref())?,
        total: agents.len(),
        synced: agents
            .iter()
            .filter(|a| serial > 0 && has(&a.agent_pk))
            .count(),
        refused: agents
            .iter()
            .filter_map(|a| {
                Some(RosterRefusal {
                    pc_name: a.pc_name.clone(),
                    code: app.roster_refused.code(&a.agent_pk, serial)?,
                })
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::org;
    use crate::students;
    use crate::testing::TempDir;
    use linor_core::crypto::KeyPair;
    use rusqlite::params;
    use std::collections::BTreeMap;

    #[test]
    fn payload_and_publishing() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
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
        let (_, doc) = stored_doc(&app).unwrap().unwrap();
        assert!(doc.verify_sig() && doc.kind == DocKind::Roster);
        assert_eq!(doc.signer, app.org_pk().unwrap().unwrap());
        let roster: RosterDoc = doc.payload().unwrap();
        assert_eq!(roster.serial, 2);
        // The inactive student and the seat are left out.
        assert_eq!(roster.students.len(), 1);
        assert_eq!(roster.students[0].id, ali);
        assert!(roster.students[0].pin.is_some());
        assert_eq!(roster.seats["5-A"], BTreeMap::from([(pc, ali)]));

        assert!(!info(&app).unwrap().unpublished);
        app.db.conn().execute("DELETE FROM seats", []).unwrap();
        assert!(info(&app).unwrap().unpublished);
        publish(&app).unwrap();
        assert!(!info(&app).unwrap().unpublished);
        students::set_active(&app, vali, true).unwrap();
        assert!(info(&app).unwrap().unpublished);

        app.admin.lock();
        assert_eq!(publish(&app).unwrap_err().code, "admin_locked");
    }

    #[test]
    fn answers_to_the_roster() {
        let conflict = |stored: Option<u64>| {
            let e = AppError::new("conflict");
            Err(match stored {
                Some(s) => e.with("stored_serial", s),
                None => e,
            })
        };
        assert_eq!(outcome(5, Ok(())), Outcome::Keeps(5));
        assert_eq!(outcome(5, Err(AppError::new("timeout"))), Outcome::Retry);
        assert_eq!(outcome(5, Err(AppError::new("offline"))), Outcome::Retry);
        assert_eq!(outcome(5, conflict(Some(9))), Outcome::Keeps(9));
        assert_eq!(outcome(5, conflict(Some(5))), Outcome::Keeps(5));
        // One computer cannot use up the serials.
        let far = conflict(Some(5 + SERIAL_JUMP_MAX + 1));
        assert!(matches!(outcome(5, far), Outcome::Refused(_)));
        // A smaller stored serial is no conflict; something is wrong there.
        assert_eq!(
            outcome(5, conflict(Some(4))),
            Outcome::Refused(AppError::new("conflict").with("stored_serial", 4))
        );
        assert_eq!(
            outcome(5, conflict(None)),
            Outcome::Refused(AppError::new("conflict"))
        );
        let bad = Err(AppError::new("bad_request"));
        assert_eq!(
            outcome(5, bad),
            Outcome::Refused(AppError::new("bad_request"))
        );
    }

    #[test]
    fn a_newer_roster_elsewhere_makes_this_one_stale() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
        assert_eq!(info(&app).unwrap().serial, 0);
        publish(&app).unwrap();
        let pc = KeyPair::generate().unwrap().public();
        let room = crate::rooms::create(&app, "R").unwrap();
        app.db.insert_agent(&pc, room, "PC-01", ACTIVE).unwrap();
        let state = info(&app).unwrap();
        assert_eq!(
            (state.serial, state.stale, state.total, state.synced),
            (1, false, 1, 0)
        );
        app.db.roster_sent(&pc, 7).unwrap();
        app.db.raise_meta(M_ROSTER_SERIAL, 7).unwrap();
        app.db.raise_meta(M_ROSTER_SERIAL, 3).unwrap();
        assert_eq!(serial(&app).unwrap(), 7);
        let state = info(&app).unwrap();
        assert!(state.stale && state.synced == 1);
        assert_eq!(publish(&app).unwrap(), 8);
        assert!(!info(&app).unwrap().stale);
        app.roster_refused
            .add(&pc, 8, &AppError::new("bad_request"));
        let refused = info(&app).unwrap().refused;
        assert_eq!(
            refused,
            [RosterRefusal {
                pc_name: "PC-01".into(),
                code: "bad_request".into()
            }]
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn delivery_to_the_computers() {
        let room = crate::lesson_tests::Room::new().await;
        let app = &room.app;
        let pc = room.add("PC-01").await;
        students::add(app, "Ali", "5-A").unwrap();
        // Nothing to send yet.
        sync(app).await.unwrap();
        assert!(pc.app.roster.get().is_none());

        publish(app).unwrap();
        sync(app).await.unwrap();
        assert_eq!(pc.app.roster.get().unwrap().serial, 1);
        let state = info(app).unwrap();
        assert_eq!((state.synced, state.total, state.stale), (1, 1, false));

        // The computer keeps a newer roster, as after a restore of an older backup here.
        let org = app.admin.key().unwrap();
        let doc = sign_doc(DocKind::Roster, &payload(app, 9).unwrap(), &org, None).unwrap();
        carry(app, &pc.pk, "roster.put", doc).await.unwrap();
        // Sent again as if it had been lost.
        app.db.roster_sent(&pc.pk, 0).unwrap();
        sync(app).await.unwrap();
        assert_eq!(serial(app).unwrap(), 9);
        assert!(info(app).unwrap().stale);
        assert_eq!(publish(app).unwrap(), 10);
        sync(app).await.unwrap();
        assert_eq!(pc.app.roster.get().unwrap().serial, 10);
        assert!(info(app).unwrap().refused.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_room_gets_only_its_classes() {
        let room = crate::lesson_tests::Room::new().await;
        let app = &room.app;
        let pc = room.add("PC-01").await;
        let room_id = app.db.agent(&pc.pk).unwrap().room_id;
        let ali = students::add(app, "Ali", "5-A").unwrap();
        students::add(app, "Vali", "6-B").unwrap();
        let kept = || -> Vec<String> {
            let roster = pc.app.roster.get().unwrap();
            roster.students.iter().map(|s| s.name.clone()).collect()
        };
        publish(app).unwrap();
        let class = ["5-A".to_owned()];
        rooms::set_classes(app, room_id, &class).unwrap();
        assert!(info(app).unwrap().unpublished);
        // The published roster has the other class too: it does not go there any more.
        sync(app).await.unwrap();
        assert!(pc.app.roster.get().is_none());

        publish(app).unwrap();
        assert!(!info(app).unwrap().unpublished);
        sync(app).await.unwrap();
        assert_eq!(kept(), ["Ali"]);
        let seating = crate::seats::get(app, room_id).unwrap();
        assert_eq!(seating.students.len(), 1);
        assert_eq!(seating.students[0].student_id, ali);

        rooms::set_classes(app, room_id, &[]).unwrap();
        assert!(info(app).unwrap().unpublished);
        publish(app).unwrap();
        assert!(!info(app).unwrap().unpublished);
        sync(app).await.unwrap();
        assert_eq!(kept().len(), 2);
    }

    #[test]
    fn at_most_two_thousand_students() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "olma-anor-1").unwrap();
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
