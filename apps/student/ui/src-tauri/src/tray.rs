//! Tray icon: the sign of Linor on a tile whose color shows the state.

use crate::state::UiState;
use crate::{files, windows};
use linor_core::i18n::t;
use linor_core::proto::{DemoMode, TrayState, UiMsg};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

const ID: &str = "linor";
const ABOUT: &str = "about";
const DEMO: &str = "demo";
const HAND: &str = "hand";
const LOGOUT: &str = "logout";
const SUBMIT: &str = "submit";
const INSTALL: &str = "install";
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

/// What the menu shows.
#[derive(Default)]
struct Shown {
    lang: String,
    /// The present student, who may leave.
    student: Option<String>,
    pc_name: String,
    state: Option<TrayState>,
    /// A demonstration in a window is running, so the student can open it again.
    demo: bool,
    hand: bool,
    /// Programs are installed with a permission here.
    installs: bool,
}

fn menu(app: &AppHandle, shown: &Shown) -> tauri::Result<Menu<tauri::Wry>> {
    let text = |key| t(&shown.lang, key, &[]);
    let menu = Menu::new(app)?;
    let add = |id: &str, text: String, enabled: bool| {
        menu.append(&MenuItem::with_id(app, id, text, enabled, None::<&str>)?)
    };
    let lesson = matches!(shown.state, Some(TrayState::Lesson | TrayState::Viewing));
    if let Some(name) = &shown.student {
        add("student", name.clone(), false)?;
    }
    let pc = [("pc", shown.pc_name.as_str())];
    let place = match shown.state {
        Some(TrayState::Lesson) => t(&shown.lang, "tray.pc_lesson", &pc),
        Some(TrayState::Viewing) => t(&shown.lang, "tray.pc_viewing", &pc),
        _ => shown.pc_name.clone(),
    };
    if !place.is_empty() {
        add("place", place, false)?;
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    if shown.demo {
        add(DEMO, text("tray.demo"), true)?;
    }
    if lesson {
        let key = if shown.hand {
            "tray.hand_down"
        } else {
            "tray.hand"
        };
        add(HAND, text(key), true)?;
    }
    add(SUBMIT, text("tray.submit"), true)?;
    if shown.installs {
        add(INSTALL, text("tray.install"), true)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    add(ABOUT, text("tray.about"), true)?;
    if shown.student.is_some() {
        add(LOGOUT, text("tray.logout"), true)?;
    }
    Ok(menu)
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let shown = Shown {
        lang: app.state::<UiState>().lock().lang().to_owned(),
        ..Shown::default()
    };
    TrayIconBuilder::with_id(ID)
        .icon(image(TrayState::Normal))
        .tooltip(t(&shown.lang, "tray.normal", &[]))
        .menu(&menu(app, &shown)?)
        .on_menu_event(|app, event| {
            if event.id() == ABOUT {
                windows::open(app, windows::About);
            } else if event.id() == DEMO {
                windows::open(app, windows::Demo);
            } else if event.id() == SUBMIT {
                files::submit(app);
            } else if event.id() == INSTALL {
                windows::open(app, windows::Install);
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
    let (state, shown) = {
        let state = app.state::<UiState>();
        let inner = state.lock();
        let config = inner.config.as_ref();
        let shown = Shown {
            lang: inner.lang().to_owned(),
            student: inner.student.as_ref().map(|s| s.name.clone()),
            pc_name: config.map_or_else(String::new, |c| c.pc_name.clone()),
            state: Some(inner.tray),
            demo: inner.demo_mode() == Some(DemoMode::Window),
            hand: inner.hand,
            installs: config.is_some_and(|c| c.installs),
        };
        (inner.tray, shown)
    };
    let Some(tray) = app.tray_by_id(ID) else {
        return Ok(());
    };
    let mut tooltip = t(&shown.lang, text_key(state), &[]);
    if !shown.pc_name.is_empty() {
        tooltip = format!("{tooltip} - {}", shown.pc_name);
    }
    tray.set_icon(Some(image(state)))?;
    tray.set_tooltip(Some(tooltip))?;
    tray.set_menu(Some(menu(app, &shown)?))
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
