//! Tray icon: a filled circle whose color shows the state.

use crate::state::UiState;
use crate::{files, windows};
use linor_core::i18n::t;
use linor_core::proto::{DemoMode, TrayState, UiMsg};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

const ID: &str = "linor";
const ABOUT: &str = "about";
const DEMO: &str = "demo";
const HAND: &str = "hand";
const LOGOUT: &str = "logout";
const SUBMIT: &str = "submit";
const SIZE: u32 = 32;

fn color(state: TrayState) -> [u8; 3] {
    match state {
        TrayState::Normal => [0x5B, 0x6B, 0x7A],
        TrayState::Lesson => [0x2E, 0x9E, 0x5B],
        TrayState::Viewing => [0xE0, 0x7B, 0x00],
    }
}

fn text_key(state: TrayState) -> &'static str {
    match state {
        TrayState::Normal => "tray.normal",
        TrayState::Lesson => "tray.lesson",
        TrayState::Viewing => "tray.viewing",
    }
}

/// RGBA pixels of a circle with a softened edge.
fn circle([r, g, b]: [u8; 3]) -> Vec<u8> {
    let center = (f64::from(SIZE) - 1.0) / 2.0;
    let radius = f64::from(SIZE) / 2.0 - 1.0;
    let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let distance = (f64::from(x) - center).hypot(f64::from(y) - center);
            let cover = (radius + 0.5 - distance).clamp(0.0, 1.0);
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let alpha = (cover * 255.0).round() as u8;
            out.extend_from_slice(&[r, g, b, alpha]);
        }
    }
    out
}

fn image(state: TrayState) -> Image<'static> {
    Image::new_owned(circle(color(state)), SIZE, SIZE)
}

/// `demo`: a demonstration in a window is running, so the student can open it again.
/// `hand`: whether it is up; `None` without a lesson.
/// `student`: the name of the present one, who may leave.
fn menu(
    app: &AppHandle,
    lang: &str,
    demo: bool,
    hand: Option<bool>,
    student: Option<&str>,
) -> tauri::Result<Menu<tauri::Wry>> {
    let about = MenuItem::with_id(app, ABOUT, t(lang, "tray.about", &[]), true, None::<&str>)?;
    let submit = MenuItem::with_id(app, SUBMIT, t(lang, "tray.submit", &[]), true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&submit, &about])?;
    if let Some(on) = hand {
        let text = t(lang, "tray.hand", &[]);
        menu.prepend(&CheckMenuItem::with_id(
            app,
            HAND,
            text,
            true,
            on,
            None::<&str>,
        )?)?;
    }
    if demo {
        let text = t(lang, "tray.demo", &[]);
        menu.prepend(&MenuItem::with_id(app, DEMO, text, true, None::<&str>)?)?;
    }
    if let Some(name) = student {
        let text = t(lang, "tray.logout", &[("name", name)]);
        menu.append(&MenuItem::with_id(app, LOGOUT, text, true, None::<&str>)?)?;
    }
    Ok(menu)
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let lang = app.state::<UiState>().lock().lang().to_owned();
    TrayIconBuilder::with_id(ID)
        .icon(image(TrayState::Normal))
        .tooltip(t(&lang, "tray.normal", &[]))
        .menu(&menu(app, &lang, false, None, None)?)
        .on_menu_event(|app, event| {
            if event.id() == ABOUT {
                windows::open(app, windows::About);
            } else if event.id() == DEMO {
                windows::open(app, windows::Demo);
            } else if event.id() == SUBMIT {
                files::submit(app);
            } else if event.id() == HAND {
                let state = app.state::<UiState>();
                let state = state.lock();
                state.send(UiMsg::Hand { on: !state.hand });
            } else if event.id() == LOGOUT {
                let state = app.state::<UiState>();
                state.lock().send(UiMsg::LoginConfirm { ok: false });
            }
        })
        .build(app)?;
    Ok(())
}

/// Shows the current state, language and computer name.
pub fn update(app: &AppHandle) -> tauri::Result<()> {
    let (state, lang, pc_name, demo, hand, student) = {
        let state = app.state::<UiState>();
        let inner = state.lock();
        let name = inner.config.as_ref().map(|c| c.pc_name.clone());
        let demo = inner.demo_mode() == Some(DemoMode::Window);
        let student = inner.student.as_ref().map(|s| s.name.clone());
        let hand = (inner.tray != TrayState::Normal).then_some(inner.hand);
        let lang = inner.lang().to_owned();
        (inner.tray, lang, name, demo, hand, student)
    };
    let Some(tray) = app.tray_by_id(ID) else {
        return Ok(());
    };
    let mut tooltip = t(&lang, text_key(state), &[]);
    if let Some(name) = pc_name {
        tooltip = format!("{tooltip} - {name}");
    }
    tray.set_icon(Some(image(state)))?;
    tray.set_tooltip(Some(tooltip))?;
    tray.set_menu(Some(menu(app, &lang, demo, hand, student.as_deref())?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_is_filled_and_corners_are_clear() {
        let px = circle([1, 2, 3]);
        let at = |x: usize, y: usize| &px[(y * 32 + x) * 4..][..4];
        assert_eq!(px.len(), 32 * 32 * 4);
        assert_eq!(at(16, 16), [1, 2, 3, 255]);
        assert_eq!(at(0, 0)[3], 0);
        assert_eq!(at(31, 31)[3], 0);
    }
}
