//! The list of students and the student who works at this computer (7.1.7, 7.3).

use crate::app::{lock, App, Inner};
use crate::commands::{blocking, data, empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::policy::{bad, room, serial_error};
use crate::state::{load_or_mark_bad, state_file};
use anyhow::bail;
use linor_core::consts::{IDLE_AFTER_MS, ROSTER_FILE};
use linor_core::doc::{check_serial, DocKind, RoomDoc, SignedDoc};
use linor_core::permit::{check_admin_signed, check_stored_admin_signed};
use linor_core::policy::base::LoginMode;
use linor_core::proto::{DocArgs, ErrCode, SerialData, UiMsg};
use linor_core::state::{atomic_write, read_json_opt};
use linor_core::tools::{
    LoginStudent, RosterDoc, RosterStudent, StudentArgs, StudentInfo, PIN_PAUSE_MS, PIN_TRIES,
    STUDENTS_MAX,
};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

// ---- the list ----

#[derive(Default)]
pub struct Roster {
    current: Mutex<Option<Arc<RosterDoc>>>,
    /// Held while the file changes.
    write: Mutex<()>,
}

impl Roster {
    pub fn new(roster: Option<RosterDoc>) -> Self {
        Self {
            current: Mutex::new(roster.map(Arc::new)),
            write: Mutex::default(),
        }
    }

    pub fn get(&self) -> Option<Arc<RosterDoc>> {
        lock(&self.current).clone()
    }
}

/// Reads the stored list and checks it again. A damaged file is set aside.
pub fn load_roster(data_dir: &Path, room: &RoomDoc) -> Option<RosterDoc> {
    load_or_mark_bad(&state_file(data_dir, ROSTER_FILE), |path| {
        let Some(doc) = read_json_opt::<SignedDoc>(path)? else {
            return Ok(None);
        };
        if doc.kind != DocKind::Roster {
            bail!("not a list of students");
        }
        let roster: RosterDoc = doc.payload()?;
        check_stored_admin_signed(&doc, &room.org_pk, roster.issued_ms)?;
        roster.check().map_err(anyhow::Error::msg)?;
        Ok(Some(roster))
    })
}

pub async fn roster_put(app: &Arc<App>, args: Value) -> Reply {
    let doc = parse::<DocArgs>(args)?.doc;
    let room = room(app)?;
    if doc.kind != DocKind::Roster {
        return Err(bad("not a list of students"));
    }
    if !doc.verify_sig() {
        return Err(bad("bad_signature"));
    }
    let now_ms = app.clock.now_ms();
    check_admin_signed(&doc, &room.org_pk, now_ms, &app.revoked().revoked)
        .map_err(|e| CmdError::new(ErrCode::Forbidden, e.code()))?;
    let roster: RosterDoc = doc.payload().map_err(|e| bad(e.to_string()))?;
    if roster.students.len() > STUDENTS_MAX {
        return Err(CmdError::new(ErrCode::TooLarge, "students"));
    }
    roster.check().map_err(bad)?;
    let by_org = doc.signer == room.org_pk;
    let serial = roster.serial;
    let app = app.clone();
    let store = move || -> Result<(), CmdError> {
        let _write = lock(&app.roster.write);
        let stored = app.roster.get().map(|r| r.serial);
        check_serial(serial, stored, by_org).map_err(|e| serial_error(e, stored))?;
        let bytes = serde_json::to_vec(&doc).map_err(CmdError::internal)?;
        atomic_write(&state_file(&app.cfg.data_dir, ROSTER_FILE), &bytes)
            .map_err(CmdError::internal)?;
        tracing::info!(
            serial,
            students = roster.students.len(),
            "new list of students"
        );
        *lock(&app.roster.current) = Some(Arc::new(roster));
        app.show_login(&mut app.inner(), true);
        Ok(())
    };
    blocking(move || Ok::<_, String>(store())).await??;
    data(&SerialData { serial })
}

// ---- the student ----

/// Wrong PINs of one student in a row.
#[derive(Default)]
struct Tries {
    wrong: u32,
    /// No attempt counts before this time.
    until_ms: i64,
}

#[derive(Default)]
pub struct Login {
    /// The student and how they came: `pin` or `seat`.
    student: Option<(StudentInfo, &'static str)>,
    /// Named by the teacher; the student has not answered yet.
    proposed: Option<StudentInfo>,
    /// The student said that the teacher named somebody else.
    refused: bool,
    /// The login window is shown.
    open: bool,
    tries: HashMap<Uuid, Tries>,
    /// Session of the user in Windows.
    session: Option<u32>,
}

impl Login {
    pub fn student(&self) -> Option<&StudentInfo> {
        self.student.as_ref().map(|(student, _)| student)
    }

    pub fn is_open(&self) -> bool {
        self.open
    }
}

fn info(student: &RosterStudent) -> StudentInfo {
    StudentInfo {
        id: student.id,
        name: student.name.clone(),
        class: student.class.clone(),
    }
}

fn login_show(roster: &RosterDoc) -> UiMsg {
    let classes: BTreeSet<_> = roster.students.iter().map(|s| s.class.clone()).collect();
    let students = roster.students.iter().map(|s| LoginStudent {
        id: s.id,
        name: s.name.clone(),
        class: s.class.clone(),
        has_pin: s.pin.is_some(),
    });
    UiMsg::LoginShow {
        classes: classes.into_iter().collect(),
        students: students.collect(),
    }
}

impl App {
    fn login_mode(&self) -> LoginMode {
        let policy = self.guard.policy();
        policy
            .map(|p| p.base.settings.login.mode)
            .unwrap_or_default()
    }

    /// The state of the student for the UI. It always closes the login window, so
    /// `login.show` comes after it.
    fn send_student(&self, inner: &Inner) {
        let student = inner.login.student().cloned();
        self.ui.send(UiMsg::LoginState { student });
    }

    /// Shows or closes the login window as the state requires. `again`: also when it is open.
    pub(crate) fn show_login(&self, inner: &mut Inner, again: bool) {
        let login = &inner.login;
        let wanted = login.session.is_some()
            && login.student.is_none()
            && login.proposed.is_none()
            && (login.refused || self.login_mode() == LoginMode::Pin);
        // A window without names could never be left.
        let roster = self
            .roster
            .get()
            .filter(|r| wanted && !r.students.is_empty());
        let was_open = std::mem::replace(&mut inner.login.open, roster.is_some());
        match roster {
            Some(roster) if !was_open || again => {
                self.ui.send(login_show(&roster));
            }
            None if was_open => self.send_student(inner),
            _ => {}
        }
        if was_open != inner.login.open {
            self.apply_focus_keys(inner);
        }
    }

    fn sign_in(&self, inner: &mut Inner, student: StudentInfo, mode: &'static str) {
        self.sign_out(inner);
        inner.login.refused = false;
        inner.login.proposed = None;
        self.db.set_student(Some(student.id.to_string()));
        self.log_student("login", &student, mode);
        inner.login.student = Some((student, mode));
        self.send_student(inner);
        inner.login.open = false;
        self.apply_focus_keys(inner);
        self.changed();
    }

    /// Without a student it does nothing.
    fn sign_out(&self, inner: &mut Inner) {
        let Some((student, mode)) = inner.login.student.take() else {
            return;
        };
        self.log_student("logout", &student, mode);
        self.db.set_student(None);
        self.send_student(inner);
        self.changed();
    }

    fn log_student(&self, kind: &str, student: &StudentInfo, mode: &str) {
        let detail = json!({"student_id": student.id, "name": student.name, "mode": mode});
        self.db.log_event(kind, None, Some(&detail));
    }

    /// Ends everything that concerns the student and asks again when the policy says so.
    fn leave(&self, inner: &mut Inner) {
        self.sign_out(inner);
        inner.login.refused = false;
        if inner.login.proposed.take().is_some() {
            // Closes the question.
            self.send_student(inner);
        }
        self.show_login(inner, false);
    }

    pub(crate) fn login_after_lesson(&self, inner: &mut Inner) {
        match self.login_mode() {
            LoginMode::Seat => self.leave(inner),
            _ => {
                inner.login.refused = false;
                self.show_login(inner, false);
            }
        }
    }

    /// The student UI of a session is connected and knows nothing yet.
    pub(crate) fn login_ready(&self, session: u32) {
        self.session_seen(Some(session));
        let mut inner = self.inner();
        self.send_student(&inner);
        if let Some(student) = &inner.login.proposed {
            self.ui.send(UiMsg::LoginAssign {
                student_id: student.id,
                name: student.name.clone(),
            });
        }
        self.show_login(&mut inner, true);
    }

    /// The session that is active in Windows; the end of one is the end of its student.
    pub fn session_seen(&self, session: Option<u32>) {
        let mut inner = self.inner();
        if inner.login.session == session {
            return;
        }
        inner.login.session = session;
        self.leave(&mut inner);
    }

    /// Called once a second.
    pub(crate) fn login_tick(&self, inner: &mut Inner) {
        let policy = self.guard.policy();
        let minutes = policy.map_or(0, |p| p.base.settings.login.auto_logout_min);
        let limit = i64::from(minutes) * 60_000;
        let idle = self.idle_for_ms().unwrap_or(0);
        if limit > 0 && inner.login.student.is_some() && idle >= limit {
            tracing::info!("nobody is here, the student is signed out");
            self.leave(inner);
        }
        self.show_login(inner, false);
    }

    /// Milliseconds without the mouse and the keyboard, when there are at least two minutes.
    fn idle_for_ms(&self) -> Option<i64> {
        let since = self.idle_since()?;
        let after = i64::from(IDLE_AFTER_MS);
        Some(
            self.clock
                .now_ms()
                .saturating_sub(since)
                .saturating_add(after),
        )
    }

    /// The answer to `login.assign`, or the wish to leave.
    pub(crate) fn login_confirm(&self, ok: bool) {
        let mut inner = self.inner();
        match inner.login.proposed.take() {
            Some(student) if ok => self.sign_in(&mut inner, student, "seat"),
            Some(_) => {
                inner.login.refused = true;
                self.show_login(&mut inner, false);
            }
            None if !ok => self.leave(&mut inner),
            None => {}
        }
    }

    /// A wrong answer is a reason for the UI: `wrong_pin` or `locked`.
    pub(crate) fn login_try(&self, id: Uuid, pin: &str) -> Result<(), &'static str> {
        const WRONG: &str = "wrong_pin";
        let roster = self.roster.get().ok_or(WRONG)?;
        let student = roster.student(id).ok_or(WRONG)?;
        {
            let inner = self.inner();
            if !inner.login.open {
                return Err(WRONG);
            }
            let now = self.clock.now_ms();
            // A clock set back does not make the pause longer.
            let paused = |t: &Tries| (now + 1..=now + PIN_PAUSE_MS).contains(&t.until_ms);
            if inner.login.tries.get(&id).is_some_and(paused) {
                return Err("locked");
            }
        }
        // Slow on purpose, so it runs without the lock.
        let right = student.pin.as_ref().is_none_or(|hash| hash.matches(pin));
        let mut inner = self.inner();
        if right {
            inner.login.tries.remove(&id);
            self.sign_in(&mut inner, info(student), "pin");
            return Ok(());
        }
        let now = self.clock.now_ms();
        let tries = inner.login.tries.entry(id).or_default();
        tries.wrong += 1;
        if tries.wrong >= PIN_TRIES {
            *tries = Tries {
                wrong: 0,
                until_ms: now + PIN_PAUSE_MS,
            };
            return Err("locked");
        }
        Err(WRONG)
    }
}

pub fn assign(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: StudentArgs = parse(args)?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "student.assign")?;
    let roster = app.roster.get();
    let student = roster.as_ref().and_then(|r| r.student(args.student_id));
    let student = student.ok_or_else(|| CmdError::new(ErrCode::NotFound, "student"))?;
    if inner.login.student().is_some_and(|s| s.id == student.id) {
        return empty();
    }
    let sent = inner.login.session.is_some()
        && app.ui.send(UiMsg::LoginAssign {
            student_id: student.id,
            name: student.name.clone(),
        });
    if !sent {
        return Err(CmdError::new(
            ErrCode::NotFound,
            "student UI is not running",
        ));
    }
    app.sign_out(&mut inner);
    inner.login.refused = false;
    inner.login.proposed = Some(info(student));
    app.show_login(&mut inner, false);
    empty()
}

pub fn logout(app: &App, ctx: &ConnCtx) -> Reply {
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "student.logout")?;
    app.leave(&mut inner);
    empty()
}
