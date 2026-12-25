//! The running lesson on the disk. The computers keep its rules when this application ends
//! without a word, so the next start asks whether the lesson goes on.

use crate::app::App;
use crate::db::M_LESSON;
use crate::engine::Lesson;
use crate::error::Result;
use crate::exam;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const SAVE_EVERY: Duration = Duration::from_secs(2);

#[derive(Serialize, Deserialize)]
struct Saved {
    room_id: Uuid,
    lesson: Lesson,
    exam: Option<exam::Run>,
}

/// Writes the lesson when it has changed; nothing is left of one that has ended.
pub fn save(app: &App) -> Result<()> {
    let lesson = {
        let state = app.engine.state();
        state.selected.zip(state.lesson.clone())
    };
    let text = match lesson {
        Some((room_id, lesson)) => serde_json::to_string(&Saved {
            room_id,
            exam: app.exams.of(lesson.lesson_id),
            lesson,
        })?,
        None => String::new(),
    };
    if app.db.meta(M_LESSON)?.unwrap_or_default() == text {
        return Ok(());
    }
    app.db.set_meta(M_LESSON, &text)
}

pub async fn save_loop(app: Arc<App>) {
    loop {
        tokio::time::sleep(SAVE_EVERY).await;
        if let Err(e) = save(&app) {
            tracing::error!("the lesson is not saved: {e}");
        }
    }
}

/// Called once, before the pages and the connections.
pub fn restore(app: &Arc<App>) -> Result<()> {
    let text = app.db.meta(M_LESSON)?.unwrap_or_default();
    if text.is_empty() {
        return Ok(());
    }
    let saved = match serde_json::from_str::<Saved>(&text) {
        Ok(saved) if app.db.room(saved.room_id).is_ok() => saved,
        Ok(_) => return Ok(()),
        Err(e) => {
            // Written by another version.
            tracing::warn!("the saved lesson: {e}");
            return Ok(());
        }
    };
    let mut lesson = saved.lesson;
    lesson.ask();
    tracing::info!(lesson = %lesson.lesson_id, "an interrupted lesson");
    {
        let mut state = app.engine.state();
        state.selected = Some(saved.room_id);
        state.lesson = Some(lesson);
    }
    if let Some(run) = saved.exam {
        exam::restore(app, run);
    }
    Ok(())
}
