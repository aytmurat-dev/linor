//! Login of the student (7.3).

use crate::state::{lock, UiState};
use crate::windows;
use linor_core::proto::UiMsg;
use linor_core::tools::{LoginStudent, StudentInfo};
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

/// The agent answers within this time.
const PATIENCE: Duration = Duration::from_secs(15);

/// What the login window offers.
#[derive(Debug, Clone, Serialize)]
pub struct LoginList {
    classes: Vec<String>,
    students: Vec<LoginStudent>,
}

/// Closes the login window and the question; `show` follows when it is still needed.
pub fn state(app: &AppHandle, student: Option<StudentInfo>) {
    let state = app.state::<UiState>();
    lock(&state.files).set_student(student.as_ref().map(|s| s.id));
    {
        let mut state = state.lock();
        state.login = None;
        state.assign = None;
        state.student = student;
    }
    windows::update(app);
}

pub fn show(app: &AppHandle, classes: Vec<String>, students: Vec<LoginStudent>) {
    {
        let state = app.state::<UiState>();
        let mut state = state.lock();
        state.assign = None;
        state.login = Some(LoginList { classes, students });
    }
    windows::update(app);
}

pub fn assign(app: &AppHandle, name: String) {
    {
        let state = app.state::<UiState>();
        let mut state = state.lock();
        state.login = None;
        state.assign = Some(name);
    }
    windows::update(app);
}

/// The menu item: the agent answers with a new state.
pub fn leave(app: &AppHandle) {
    app.state::<UiState>()
        .send(UiMsg::LoginConfirm { ok: false });
}

/// An error is `wrong_pin`, `locked` or something without a text of its own.
#[tauri::command]
pub async fn login_try(
    state: State<'_, UiState>,
    student_id: Uuid,
    pin: String,
) -> Result<(), String> {
    let rid = Uuid::new_v4();
    let message = UiMsg::LoginTry {
        rid,
        student_id,
        pin,
    };
    let answer = tokio::time::timeout(PATIENCE, state.ask(rid, message)).await;
    match answer {
        Ok(Ok(answer)) => answer,
        _ => Err("internal".into()),
    }
}

#[tauri::command]
pub fn login_confirm(app: AppHandle, state: State<UiState>, ok: bool) {
    // A question that is gone must not become the wish to leave.
    if state.lock().assign.take().is_some() {
        state.send(UiMsg::LoginConfirm { ok });
        windows::update(&app);
    }
}
