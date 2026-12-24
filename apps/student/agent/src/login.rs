//! Which student works on this computer (7.3).

use crate::activity::within;
use crate::app::{App, Inner};
use crate::commands::{empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::lesson::EndReason;
use linor_core::consts::{PIN_LOCK_MS, PIN_TRIES};
use linor_core::crypto::verify_pin;
use linor_core::doc::RosterStudent;
use linor_core::policy::base::LoginMode;
use linor_core::proto::{
    ErrCode, LoginStudent, StudentAssignArgs, StudentRef, StudentState, UiMsg,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Student {
    state: StudentState,
    /// How the student came in: `pin` or `seat`.
    mode: &'static str,
}

/// Wrong PINs in a row for one student.
#[derive(Debug, Default)]
struct Tries {
    wrong: u32,
    last_ms: i64,
}

#[derive(Debug, Default)]
pub struct Login {
    student: Option<Student>,
    /// The lesson of this student that ended without a word of its teacher.
    left: Option<Uuid>,
    /// The student UI asks this one: "is it you?"
    asked: Option<StudentState>,
    /// Somebody said "no" in this lesson, so the `seat` mode shows the login window.
    refused: bool,
    /// The login window covers the screen.
    window: bool,
    session: Option<u32>,
    tries: HashMap<Uuid, Tries>,
}

impl Login {
    pub fn student(&self) -> Option<StudentRef> {
        self.student.as_ref().map(|s| StudentRef {
            id: s.state.id,
            name: s.state.name.clone(),
        })
    }

    /// A user is logged on to Windows.
    pub fn has_session(&self) -> bool {
        self.session.is_some()
    }

    pub fn window(&self) -> bool {
        self.window
    }

    fn state_msg(&self) -> UiMsg {
        UiMsg::LoginState {
            student: self.student.as_ref().map(|s| s.state.clone()),
        }
    }

    fn assign_msg(&self) -> Option<UiMsg> {
        self.asked.as_ref().map(|s| UiMsg::LoginAssign {
            student_id: s.id,
            name: s.name.clone(),
        })
    }
}

pub(crate) fn state_of(s: &RosterStudent) -> StudentState {
    StudentState {
        id: s.id,
        name: s.name.clone(),
        class: s.class.clone(),
    }
}

/// Why a login failed; the text goes to the student UI.
type Refused = &'static str;

impl App {
    fn login_mode(&self) -> LoginMode {
        let policy = self.guard.policy();
        policy
            .map(|p| p.base.settings.login.mode)
            .unwrap_or_default()
    }

    fn login_show(&self) -> UiMsg {
        let roster = self.roster.get();
        let list = roster.as_ref().map_or(&[][..], |r| &r.students);
        let mut classes: Vec<String> = Vec::new();
        for s in list {
            if !classes.contains(&s.class) {
                classes.push(s.class.clone());
            }
        }
        let student = |s: &RosterStudent| LoginStudent {
            id: s.id,
            name: s.name.clone(),
            class: s.class.clone(),
            has_pin: s.pin.is_some(),
        };
        UiMsg::LoginShow {
            classes,
            students: list.iter().map(student).collect(),
        }
    }

    /// Opens or closes the login window as the mode, the lesson and the student need it.
    /// Called after every change of them and once a second.
    pub(crate) fn update_login(&self, inner: &mut Inner) {
        let login = &inner.login;
        let wanted = match self.login_mode() {
            LoginMode::Off => false,
            LoginMode::Seat => login.refused && inner.lesson.is_some(),
            LoginMode::Pin => true,
        };
        // Without students nobody could ever open the window.
        let students = || self.roster.get().is_some_and(|r| !r.students.is_empty());
        let free = login.student.is_none() && login.asked.is_none() && login.session.is_some();
        let on = wanted && free && students();
        if on == login.window {
            return;
        }
        inner.login.window = on;
        self.ui.send(if on {
            self.login_show()
        } else {
            inner.login.state_msg()
        });
        self.apply_focus_keys(inner);
    }

    /// The only place where the student changes.
    fn set_student(&self, inner: &mut Inner, student: Option<Student>) {
        inner.login.asked = None;
        if inner.login.student != student {
            let detail = |s: &Student| json!({"student_id": s.state.id, "name": s.state.name, "mode": s.mode});
            if let Some(old) = &inner.login.student {
                self.db.log_event("logout", None, Some(&detail(old)));
            }
            let id = student.as_ref().map(|s| s.state.id.to_string());
            self.db.set_student(id);
            if let Some(new) = &student {
                self.db.log_event("login", None, Some(&detail(new)));
            }
            inner.login.student = student;
            inner.login.left = None;
            self.changed();
        }
        // Also without a change: a question may be on the screen. An open window is told by
        // `update_login`.
        if !inner.login.window {
            self.ui.send(inner.login.state_msg());
        }
        self.update_login(inner);
    }

    /// The active session of Windows; every session begins without a student.
    pub fn session_changed(&self, session: Option<u32>) {
        let mut inner = self.inner();
        let old = inner.login.session;
        if old == session {
            return;
        }
        inner.login.session = session;
        if old.is_some() {
            inner.login.refused = false;
            self.set_student(&mut inner, None);
        } else {
            self.update_login(&mut inner);
        }
    }

    /// The student UI of a session has connected.
    pub(crate) fn login_ready(&self) {
        let inner = self.inner();
        self.ui.send(inner.login.state_msg());
        if let Some(assign) = inner.login.assign_msg() {
            self.ui.send(assign);
        }
        if inner.login.window {
            self.ui.send(self.login_show());
        }
    }

    pub(crate) fn roster_changed(&self) {
        let mut inner = self.inner();
        if inner.login.window {
            self.ui.send(self.login_show());
        }
        self.update_login(&mut inner);
    }

    /// Step of `end_lesson`: the next class must not work under the names of this one.
    pub(crate) fn login_after_lesson(&self, inner: &mut Inner, lesson_id: Uuid, reason: EndReason) {
        inner.login.refused = false;
        if reason == EndReason::Expired && self.login_mode() == LoginMode::Pin {
            // Perhaps only the network of the teacher is down: the same lesson may come back.
            inner.login.left = inner.login.student.is_some().then_some(lesson_id);
        } else if inner.login.student.is_some() || inner.login.asked.is_some() {
            self.set_student(inner, None);
        } else {
            self.update_login(inner);
        }
    }

    /// Step of `start_lesson`. Who came between the lessons stays.
    pub(crate) fn login_before_lesson(&self, inner: &mut Inner, lesson_id: Uuid) {
        if inner
            .login
            .left
            .take()
            .is_some_and(|left| left != lesson_id)
        {
            self.set_student(inner, None);
        }
    }

    /// Called once a second.
    pub(crate) fn tick_login(&self, inner: &mut Inner) {
        let policy = self.guard.policy();
        let minutes = policy.map_or(0, |p| p.base.settings.login.auto_logout_min);
        let limit = i64::from(minutes) * 60_000;
        let idle = self.idle_ms();
        if limit > 0 && inner.login.student.is_some() && idle.is_some_and(|ms| ms >= limit) {
            self.set_student(inner, None);
        }
        self.update_login(inner);
    }

    /// `login.confirm`: the answer to the question, or the student leaves.
    pub fn login_confirm(&self, ok: bool) {
        let mut inner = self.inner();
        match (ok, inner.login.asked.take()) {
            (true, Some(state)) => {
                let student = Student {
                    state,
                    mode: "seat",
                };
                self.set_student(&mut inner, Some(student));
            }
            (true, None) => {}
            (false, _) => {
                inner.login.refused = true;
                self.set_student(&mut inner, None);
            }
        }
    }

    /// `login.try`. Slow: the PIN is hashed.
    pub fn login_try(&self, id: Uuid, pin: &str) -> Result<(), Refused> {
        let roster = self.roster.get();
        let student = roster
            .as_ref()
            .and_then(|r| r.students.iter().find(|s| s.id == id));
        let student = student.ok_or("unknown_student")?;
        let now = self.clock.now_ms();
        if let Some(stored) = &student.pin {
            let mut inner = self.inner();
            if !inner.login.window {
                return Err("closed");
            }
            let tries = inner.login.tries.entry(id).or_default();
            if tries.wrong >= PIN_TRIES {
                if within(tries.last_ms, now, PIN_LOCK_MS) {
                    return Err("locked");
                }
                tries.wrong = 0;
            }
            // Counted before the slow check, so parallel attempts are counted as well.
            tries.wrong += 1;
            tries.last_ms = now;
            drop(inner);
            if !verify_pin(pin, &stored.salt, &stored.hash) {
                return Err("wrong_pin");
            }
        }
        let mut inner = self.inner();
        inner.login.tries.remove(&id);
        if !inner.login.window {
            return Err("closed");
        }
        let state = state_of(student);
        self.set_student(&mut inner, Some(Student { state, mode: "pin" }));
        Ok(())
    }
}

pub fn assign(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let StudentAssignArgs { student_id } = parse(args)?;
    let roster = app.roster.get();
    let student = roster
        .as_ref()
        .and_then(|r| r.students.iter().find(|s| s.id == student_id));
    let student = student.ok_or_else(|| CmdError::new(ErrCode::NotFound, "no such student"))?;
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "student.assign")?;
    let state = state_of(student);
    if inner
        .login
        .student
        .as_ref()
        .is_some_and(|s| s.state == state)
    {
        return empty();
    }
    inner.login.asked = Some(state);
    app.update_login(&mut inner);
    if let Some(msg) = inner.login.assign_msg() {
        app.ui.send(msg);
    }
    empty()
}

pub fn logout(app: &App, ctx: &ConnCtx) -> Reply {
    let mut inner = app.inner();
    owned_lesson(app, &mut inner, ctx, "student.logout")?;
    app.set_student(&mut inner, None);
    empty()
}
