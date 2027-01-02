//! Which student works on this computer (7.3).

use crate::activity::within;
use crate::app::{App, Inner};
use crate::commands::{empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::lesson::EndReason;
use linor_core::consts::{COMMON_DIR, PIN_LOCK_MAX_MS, PIN_LOCK_MS, PIN_TRIES, PIN_TRIES_ALL};
use linor_core::crypto::verify_pin;
use linor_core::doc::RosterStudent;
use linor_core::files::safe_name;
use linor_core::policy::base::LoginMode;
use linor_core::proto::{
    ErrCode, LoginStudent, StudentAssignArgs, StudentRef, StudentState, UiMsg, WorksOf,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Student {
    state: StudentState,
    /// How the student came in: `pin` or `seat`.
    mode: &'static str,
}

const META_LOGIN: &str = "login";

#[derive(Serialize, Deserialize)]
struct Remembered {
    session: u32,
    boot: String,
    student: Uuid,
    seat: bool,
    /// The lesson that ran.
    lesson: Option<Uuid>,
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
    /// Everybody who has worked here in this lesson.
    came: Vec<(Uuid, String)>,
    /// The student UI asks this one: "is it you?"
    asked: Option<StudentState>,
    /// Somebody said "no" in this lesson, so the `seat` mode shows the login window.
    refused: bool,
    /// The login window covers the screen.
    window: bool,
    /// The class that the window shows; `None` is everybody.
    shown: Option<String>,
    session: Option<u32>,
    /// Wrong PINs of all students together.
    wrong: Tries,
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

    /// The present student stays; the works of the others are not of this lesson.
    pub(crate) fn new_lesson(&mut self) {
        self.came = self.student().map(|s| (s.id, s.name)).into_iter().collect();
    }

    /// Where works may lie besides the folder of the present student: a student may leave, or
    /// come after the work was handed in.
    pub(crate) fn earlier(&self) -> Vec<WorksOf> {
        let present = self.student.as_ref().map(|s| s.state.id);
        let mut list: Vec<WorksOf> = Vec::new();
        for (id, name) in self.came.iter().filter(|(id, _)| Some(*id) != present) {
            let mut dir = safe_name(name);
            if list.iter().any(|w| w.dir == dir) {
                dir = safe_name(&id.to_string());
            }
            let student = Some(*id);
            list.push(WorksOf { student, dir });
        }
        if present.is_some() {
            list.push(WorksOf {
                student: None,
                dir: COMMON_DIR.into(),
            });
        }
        list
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

/// During the lesson of a class only its students come in by themselves; the teacher assigns
/// the others.
fn can_enter(student: &RosterStudent, class: Option<&str>) -> bool {
    class.is_none_or(|class| student.class == class)
}

/// Why a login failed; it goes to the student UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused {
    pub code: &'static str,
    /// After so many seconds the PIN may be tried again.
    pub wait_s: u32,
}

impl From<&'static str> for Refused {
    fn from(code: &'static str) -> Self {
        Self { code, wait_s: 0 }
    }
}

/// `left`: milliseconds.
fn locked(left: i64) -> Refused {
    let wait_s = u32::try_from((left + 999) / 1000).unwrap_or(0).max(1);
    Refused {
        code: "locked",
        wait_s,
    }
}

impl App {
    fn login_mode(&self) -> LoginMode {
        let policy = self.guard.policy();
        policy
            .map(|p| p.base.settings.login.mode)
            .unwrap_or_default()
    }

    fn login_show(&self, class: Option<&str>) -> UiMsg {
        let roster = self.roster.get();
        let list = || {
            let all = roster.iter().flat_map(|r| &r.students);
            all.filter(move |s| can_enter(s, class))
        };
        let mut classes: Vec<String> = Vec::new();
        for s in list() {
            if !classes.contains(&s.class) {
                classes.push(s.class.clone());
            }
        }
        let student = |s: &RosterStudent| LoginStudent {
            id: s.id,
            name: s.name.clone(),
            class: s.class.clone(),
        };
        UiMsg::LoginShow {
            classes,
            students: list().map(student).collect(),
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
        let class = inner.lesson.as_ref().and_then(|l| l.class.clone());
        // Without students nobody could ever open the window.
        let students = || {
            let roster = self.roster.get();
            roster.is_some_and(|r| r.students.iter().any(|s| can_enter(s, class.as_deref())))
        };
        let free = login.student.is_none() && login.asked.is_none() && login.session.is_some();
        let on = wanted && free && students();
        if on == login.window && (!on || login.shown == class) {
            return;
        }
        inner.login.window = on;
        self.ui.send(if on {
            self.login_show(class.as_deref())
        } else {
            inner.login.state_msg()
        });
        inner.login.shown = class;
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
                self.tell_open_again();
                let (id, name) = (new.state.id, new.state.name.clone());
                if !inner.login.came.iter().any(|(old, _)| *old == id) {
                    inner.login.came.push((id, name));
                }
            }
            inner.login.student = student;
            inner.login.left = None;
            self.remember(inner);
            self.changed();
        }
        // Also without a change: a question may be on the screen. An open window is told by
        // `update_login`.
        if !inner.login.window {
            self.ui.send(inner.login.state_msg());
        }
        self.update_login(inner);
    }

    /// For the next start of the agent in the same session (V06C-16).
    pub(crate) fn remember(&self, inner: &Inner) {
        let login = &inner.login;
        let text = match (&login.student, login.session) {
            (Some(s), Some(session)) => json!(Remembered {
                session,
                boot: self.boot_id(),
                student: s.state.id,
                seat: s.mode == "seat",
                lesson: inner.lesson.as_ref().map(|l| l.lesson_id).or(login.left),
            })
            .to_string(),
            _ => String::new(),
        };
        if let Err(e) = self.db.meta_set(META_LOGIN, &text) {
            tracing::error!("login: {e}");
        }
    }

    /// Empty when Windows does not tell: then nobody is recalled.
    fn boot_id(&self) -> String {
        self.platform.boot_id().unwrap_or_else(|e| {
            tracing::error!("start of Windows: {e:#}");
            String::new()
        })
    }

    /// The student who worked when the agent ended.
    fn recall(&self, inner: &mut Inner, session: u32) {
        let text = self.db.meta_get(META_LOGIN).ok().flatten();
        let old = text.and_then(|t| serde_json::from_str::<Remembered>(&t).ok());
        let same =
            |r: &Remembered| r.session == session && !r.boot.is_empty() && r.boot == self.boot_id();
        let Some(old) = old.filter(same) else { return };
        let roster = self.roster.get();
        let known = roster.as_ref().map_or(&[][..], |r| &r.students);
        if let Some(student) = known.iter().find(|s| s.id == old.student) {
            self.db.set_student(Some(student.id.to_string()));
            inner.login.student = Some(Student {
                state: state_of(student),
                mode: if old.seat { "seat" } else { "pin" },
            });
            // Another lesson is for another class.
            inner.login.left = old.lesson;
            inner.login.new_lesson();
        }
    }

    /// The active session of Windows; every session begins without a student.
    pub fn session_changed(&self, session: Option<u32>) {
        let mut inner = self.inner();
        let old = inner.login.session;
        if old == session {
            return;
        }
        inner.login.session = session;
        self.desktop.wake.notify_one();
        if old.is_some() {
            inner.login.refused = false;
            self.set_student(&mut inner, None);
        } else {
            if let Some(session) = session {
                self.recall(&mut inner, session);
            }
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
            self.ui.send(self.login_show(inner.login.shown.as_deref()));
        }
    }

    pub(crate) fn roster_changed(&self) {
        let mut inner = self.inner();
        if inner.login.window {
            self.ui.send(self.login_show(inner.login.shown.as_deref()));
        }
        self.update_login(&mut inner);
    }

    /// Step of `end_lesson`: the next class must not work under the names of this one.
    pub(crate) fn login_after_lesson(&self, inner: &mut Inner, lesson_id: Uuid, reason: EndReason) {
        inner.login.refused = false;
        if reason == EndReason::Expired && self.login_mode() == LoginMode::Pin {
            // Perhaps only the network of the teacher is down: the same lesson may come back.
            inner.login.left = inner.login.student.is_some().then_some(lesson_id);
            self.remember(inner);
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
                return Err("closed".into());
            }
            if pin.is_empty() {
                return Err("need_pin".into());
            }
            let all = &mut inner.login.wrong;
            if !within(all.last_ms, now, PIN_LOCK_MAX_MS) {
                all.wrong = 0;
            }
            let over = i64::from((all.wrong + 1).saturating_sub(PIN_TRIES_ALL));
            let pause = (over * PIN_LOCK_MS).min(PIN_LOCK_MAX_MS);
            if within(all.last_ms, now, pause) {
                return Err(locked(all.last_ms + pause - now));
            }
            let tries = inner.login.tries.entry(id).or_default();
            if tries.wrong >= PIN_TRIES {
                if within(tries.last_ms, now, PIN_LOCK_MS) {
                    return Err(locked(tries.last_ms + PIN_LOCK_MS - now));
                }
                tries.wrong = 0;
            }
            // Counted before the slow check, so parallel attempts are counted as well.
            tries.wrong += 1;
            tries.last_ms = now;
            let last = tries.wrong >= PIN_TRIES;
            drop(inner);
            if !verify_pin(pin, &stored.salt, &stored.hash) {
                let mut inner = self.inner();
                inner.login.wrong.wrong += 1;
                inner.login.wrong.last_ms = now;
                drop(inner);
                let detail = json!({"student_id": id, "name": student.name});
                self.db.log_event("login_fail", None, Some(&detail));
                return Err(if last {
                    locked(PIN_LOCK_MS)
                } else {
                    "wrong_pin".into()
                });
            }
        }
        let mut inner = self.inner();
        inner.login.tries.remove(&id);
        if !inner.login.window {
            return Err("closed".into());
        }
        if !can_enter(student, inner.login.shown.as_deref()) {
            return Err("unknown_student".into());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn works_of_students_who_left() {
        let id = |n| Uuid::from_u128(n);
        let named = |n, name: &str| (id(n), name.to_owned());
        let mut login = Login {
            came: vec![named(1, "Ali"), named(2, "Vali"), named(3, "Ali")],
            ..Login::default()
        };
        let places = |login: &Login| {
            let list = login.earlier().into_iter();
            list.map(|w| (w.student.map(|id| id.as_u128()), w.dir))
                .collect::<Vec<_>>()
        };
        let own = (Some(3), id(3).to_string());
        let (ali, vali) = ((Some(1), "Ali".to_owned()), (Some(2), "Vali".to_owned()));
        // Nobody is here: the common folder is looked into anyway.
        assert_eq!(places(&login), [ali.clone(), vali, own.clone()]);
        login.student = Some(Student {
            state: StudentState {
                id: id(2),
                name: "Vali".into(),
                class: String::new(),
            },
            mode: "pin",
        });
        assert_eq!(places(&login), [ali, own, (None, COMMON_DIR.to_owned())]);
        login.new_lesson();
        assert_eq!(places(&login), [(None, COMMON_DIR.to_owned())]);
    }
}
