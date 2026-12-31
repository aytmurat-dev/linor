//! The login of the student and the folder of the present one (7.3).

use crate::state::UiState;
use crate::windows;
use linor_core::consts::LINOR_DATA_DIR;
use linor_core::proto::{LoginStudent, StudentState, UiMsg};
use serde::Serialize;
use std::path::Path;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

/// What the agent wants from the person at the computer.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Asked {
    Login {
        classes: Vec<String>,
        students: Vec<LoginStudent>,
        /// Who has just entered.
        hello: Option<String>,
    },
    Confirm {
        student_id: Uuid,
        name: String,
    },
    /// The teacher knows that it is somebody else.
    Told {
        name: String,
    },
}

/// How long the window says it before it closes.
const HELLO: Duration = Duration::from_millis(1_400);
const TOLD: Duration = Duration::from_secs(6);

pub fn ask(app: &AppHandle, asked: Option<Asked>) {
    app.state::<UiState>().lock().asked = asked;
    windows::update_login(app);
}

/// The agent told who works now.
pub fn student(app: &AppHandle, student: Option<StudentState>) {
    if let Err(e) = link_folder(Path::new(LINOR_DATA_DIR), student.as_ref()) {
        tracing::error!("folder of the student: {e:#}");
    }
    let hello = {
        let state = app.state::<UiState>();
        let mut state = state.lock();
        let name = student.as_ref().map(|s| s.name.clone());
        state.student = student;
        match &mut state.asked {
            Some(Asked::Login { hello, .. }) if name.is_some() => {
                *hello = name;
                true
            }
            // The agent answers "not me" with an empty place.
            Some(Asked::Told { .. }) if name.is_none() => return,
            _ => false,
        }
    };
    if hello {
        end_after(app, HELLO, |asked| {
            matches!(asked, Asked::Login { hello: Some(_), .. })
        });
    } else {
        ask(app, None);
    }
}

/// Closes the window, unless the agent has asked something new.
fn end_after(app: &AppHandle, time: Duration, still: fn(&Asked) -> bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(time).await;
        let asked = app
            .state::<UiState>()
            .lock()
            .asked
            .take_if(|a| still(a))
            .is_some();
        if asked {
            windows::update_login(&app);
        }
    });
}

/// Points the link to the folder of the student, or removes it (7.3.7). All students share one
/// Windows account, so the system does not separate their folders (SECURITY, 13).
#[cfg(windows)]
fn link_folder(root: &Path, student: Option<&StudentState>) -> anyhow::Result<()> {
    use linor_core::consts::{MY_DIR, STUDENTS_DIR};
    use linor_win::fs::{remove_junction, set_junction};
    let link = root.join(MY_DIR);
    let Some(student) = student else {
        return Ok(remove_junction(&link)?);
    };
    let own = root.join(STUDENTS_DIR).join(student.id.to_string());
    std::fs::create_dir_all(&own)?;
    Ok(set_junction(&link, &own)?)
}

#[cfg(not(windows))]
fn link_folder(_root: &Path, _student: Option<&StudentState>) -> anyhow::Result<()> {
    anyhow::bail!("junctions exist only on Windows")
}

/// Fails with the reason of the agent, for example `locked 57` (seconds), or with `offline`.
#[tauri::command]
pub async fn login_try(
    state: State<'_, UiState>,
    student_id: Uuid,
    pin: String,
) -> Result<(), String> {
    let rid = Uuid::new_v4();
    let answer = state.lock().request(
        rid,
        UiMsg::LoginTry {
            rid,
            student_id,
            pin,
        },
    );
    answer.await.unwrap_or_else(|_| Err("offline".into()))
}

/// The answer to "is it you?".
#[tauri::command]
pub fn login_confirm(app: AppHandle, state: State<UiState>, ok: bool) {
    let told = {
        let mut state = state.lock();
        state.send(UiMsg::LoginConfirm { ok });
        match state
            .asked
            .take_if(|a| !ok && matches!(a, Asked::Confirm { .. }))
        {
            Some(Asked::Confirm { name, .. }) => {
                state.asked = Some(Asked::Told { name });
                true
            }
            _ => false,
        }
    };
    if told {
        let _ = app.emit("changed", ());
        end_after(&app, TOLD, |asked| matches!(asked, Asked::Told { .. }));
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn every_student_has_an_own_folder() {
        let root = std::env::temp_dir().join(format!("linor-ui-{}", Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let person = |id| StudentState {
            id,
            name: "A".into(),
            class: "5-A".into(),
        };
        let (a, b) = (person(Uuid::new_v4()), person(Uuid::new_v4()));
        let work = root.join("Mening papkam").join("ish.txt");
        link_folder(&root, None).unwrap();
        link_folder(&root, Some(&a)).unwrap();
        std::fs::write(&work, "1").unwrap();
        link_folder(&root, Some(&b)).unwrap();
        assert!(!work.exists());
        link_folder(&root, Some(&a)).unwrap();
        assert!(work.exists());
        link_folder(&root, None).unwrap();
        assert!(!work.exists());
        let own = root.join("Students").join(a.id.to_string());
        assert!(own.join("ish.txt").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
