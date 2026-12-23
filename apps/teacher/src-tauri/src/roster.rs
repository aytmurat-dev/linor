//! The signed roster of the students and its delivery (7.1.5, 7.1.6).

use crate::agents::admin_ask;
use crate::app::App;
use crate::db::{ACTIVE, M_ROSTER_DOC, M_ROSTER_SERIAL};
use crate::error::{AppError, Result};
use crate::policy::REQUEST_EXTRA;
use crate::screens::lock;
use futures_util::StreamExt;
use linor_core::consts::{MAX_JSON_FRAME, ROSTER_MAX, RPC_TIMEOUT_MS, SERIAL_MAX};
use linor_core::crypto::Pk;
use linor_core::doc::{sign_doc, DocKind, RosterDoc, RosterPin, RosterStudent, SignedDoc};
use linor_core::proto::DocArgs;
use linor_core::time::now_ms;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::MissedTickBehavior;

const SYNC_EVERY: Duration = Duration::from_secs(30);
const PARALLEL: usize = 8;

/// Computers that refused a roster: its serial and the code of the error (7.1.6).
#[derive(Default)]
pub struct Roster {
    refused: Mutex<HashMap<Pk, (u64, String)>>,
}

/// Serial of the newest roster known here; 0 before the first one.
pub fn serial(app: &App) -> Result<u64> {
    let stored = app.db.meta(M_ROSTER_SERIAL)?;
    Ok(stored
        .map(|s| s.parse())
        .transpose()
        .map_err(AppError::internal)?
        .unwrap_or(0))
}

pub fn stored_doc(app: &App) -> Result<Option<(u64, SignedDoc)>> {
    let Some(text) = app.db.meta(M_ROSTER_DOC)? else {
        return Ok(None);
    };
    let doc: SignedDoc = serde_json::from_str(&text)?;
    Ok(Some((doc.payload::<RosterDoc>()?.serial, doc)))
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
    let doc = sign_doc(DocKind::Roster, &payload(app, serial)?, &org, None)?;
    // A larger request cannot be sent, which would look like a network error for ever.
    let text = serde_json::to_string(&doc)?;
    if text.len() + REQUEST_EXTRA > MAX_JSON_FRAME {
        return Err(AppError::new("too_large"));
    }
    app.db.set_meta(M_ROSTER_DOC, &text)?;
    app.db.set_meta(M_ROSTER_SERIAL, &serial.to_string())?;
    Ok(serial)
}

// ---- delivery (7.1.6) ----

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// The computer keeps the roster with this serial.
    Keeps(u64),
    /// Not sent there again.
    Refused(String),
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
        // Equal or newer there, for example after a restore from an older backup here.
        Some(stored) if e.code == "conflict" && stored >= serial => Outcome::Keeps(stored),
        _ => Outcome::Refused(e.code),
    }
}

/// One cycle: every active computer on the local network gets the newest roster.
pub async fn sync(app: &App) -> Result<()> {
    let Some((serial, doc)) = stored_doc(app)? else {
        return Ok(());
    };
    let sync = app.db.roster_sync()?;
    let refused = lock(&app.roster.refused).clone();
    let waiting: Vec<Pk> = app
        .db
        .agents()?
        .into_iter()
        .filter(|a| a.state == ACTIVE)
        .map(|a| a.agent_pk)
        .filter(|pk| sync.get(pk.as_str()).copied().unwrap_or(0) < serial)
        .filter(|pk| refused.get(pk).map(|r| r.0) != Some(serial))
        .filter(|pk| app.engine.address(pk).is_ok())
        .collect();
    let doc = &doc;
    futures_util::stream::iter(waiting)
        .for_each_concurrent(PARALLEL, |pk| async move {
            let wait = Duration::from_millis(RPC_TIMEOUT_MS);
            let args = DocArgs { doc: doc.clone() };
            let answer = admin_ask::<Value>(app, &pk, "roster.put", &args, wait).await;
            let stored = match outcome(serial, answer.map(drop)) {
                Outcome::Keeps(kept) => app
                    .db
                    .roster_sent(&pk, kept)
                    .and_then(|()| app.db.raise_meta(M_ROSTER_SERIAL, kept)),
                Outcome::Refused(code) => {
                    tracing::info!(agent = %pk, "roster refused: {code}");
                    lock(&app.roster.refused).insert(pk.clone(), (serial, code));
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
    pub total: usize,
    pub synced: usize,
    pub refused: Vec<RosterRefusal>,
}

pub fn info(app: &App) -> Result<RosterInfo> {
    app.admin.check()?;
    let (serial, published) = match stored_doc(app)? {
        Some((serial, doc)) => {
            let doc: RosterDoc = doc.payload()?;
            (serial, (doc.students, doc.seats))
        }
        None => Default::default(),
    };
    let sync = app.db.roster_sync()?;
    let refused = lock(&app.roster.refused).clone();
    let agents: Vec<_> = app
        .db
        .agents()?
        .into_iter()
        .filter(|a| a.state == ACTIVE)
        .collect();
    let has = |pk: &Pk| sync.get(pk.as_str()).is_some_and(|&s| s >= serial);
    Ok(RosterInfo {
        serial,
        stale: self::serial(app)? > serial,
        unpublished: published != (students(app)?, app.db.seats()?),
        total: agents.len(),
        synced: agents
            .iter()
            .filter(|a| serial > 0 && has(&a.agent_pk))
            .count(),
        refused: agents
            .iter()
            .filter_map(|a| {
                let (refused, code) = refused.get(&a.agent_pk)?;
                (*refused == serial).then(|| RosterRefusal {
                    pc_name: a.pc_name.clone(),
                    code: code.clone(),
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
        // A smaller stored serial is no conflict; something is wrong there.
        assert_eq!(
            outcome(5, conflict(Some(4))),
            Outcome::Refused("conflict".into())
        );
        assert_eq!(
            outcome(5, conflict(None)),
            Outcome::Refused("conflict".into())
        );
        let bad = Err(AppError::new("bad_request"));
        assert_eq!(outcome(5, bad), Outcome::Refused("bad_request".into()));
    }

    #[test]
    fn a_newer_roster_elsewhere_makes_this_one_stale() {
        let dir = TempDir::new();
        let app = App::open(dir.path()).unwrap();
        org::create(&app, "O", "T", "password1").unwrap();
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
        lock(&app.roster.refused).insert(pc, (8, "bad_request".into()));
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
        crate::agents::admin_ask::<Value>(
            app,
            &pc.pk,
            "roster.put",
            &DocArgs { doc },
            Duration::from_secs(5),
        )
        .await
        .unwrap();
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
