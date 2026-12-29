//! Tray icon: the sign of Linor on a tile whose color shows the state.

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

/// The tile and the sign on it.
fn colors(state: TrayState) -> [[u8; 3]; 2] {
    const WHITE: [u8; 3] = [0xFF; 3];
    match state {
        TrayState::Normal => [[0x80, 0x81, 0x8A], WHITE],
        TrayState::Lesson => [[0x00, 0x70, 0x4A], WHITE],
        TrayState::Viewing => [[0xFF, 0xC2, 0x1A], [0x17, 0x17, 0x1C]],
    }
}

fn text_key(state: TrayState) -> &'static str {
    match state {
        TrayState::Normal => "tray.normal",
        TrayState::Lesson => "tray.lesson",
        TrayState::Viewing => "tray.viewing",
    }
}

/// The sign of Linor on a coloured tile, in RGBA: the board and two rows of desks.
fn tile([ground, sign]: [[u8; 3]; 2]) -> Vec<u8> {
    // Everything is drawn on a grid of 16 cells, so the edges are sharp at every size of the tray.
    let cell = SIZE / 16;
    let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (cx, cy) = (x / cell, y / cell);
            let desk = matches!(cx, 3 | 4 | 7 | 8 | 11 | 12) && matches!(cy, 7 | 8 | 11 | 12);
            let board = (3..13).contains(&cx) && matches!(cy, 3 | 4);
            let [r, g, b] = if desk || board { sign } else { ground };
            let corner = matches!(cx, 0 | 15) && matches!(cy, 0 | 15);
            out.extend_from_slice(&[r, g, b, if corner { 0 } else { 255 }]);
        }
    }
    out
}

fn image(state: TrayState) -> Image<'static> {
    Image::new_owned(tile(colors(state)), SIZE, SIZE)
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
    fn the_sign_is_on_the_tile_and_corners_are_clear() {
        let px = tile([[1, 2, 3], [4, 5, 6]]);
        let at = |x: usize, y: usize| &px[(y * 32 + x) * 4..][..4];
        assert_eq!(px.len(), 32 * 32 * 4);
        assert_eq!(at(2, 16), [1, 2, 3, 255]);
        assert_eq!(at(16, 7), [4, 5, 6, 255]);
        assert_eq!(at(6, 14), [4, 5, 6, 255]);
        assert_eq!(at(0, 0)[3], 0);
        assert_eq!(at(31, 31)[3], 0);
    }
}
