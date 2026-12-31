//! Tray icon: the sign of Linor on a tile whose color shows the state.

use crate::state::UiState;
use crate::{files, windows};
use linor_core::i18n::t;
use linor_core::proto::{TrayState, UiMsg};
use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

const ID: &str = "linor";
const SIZE: u32 = 32;

/// The tile and the sign on it.
fn colors(state: TrayState) -> [[u8; 3]; 2] {
    const WHITE: [u8; 3] = [0xFF; 3];
    match state {
        TrayState::Normal => [[0x80, 0x81, 0x8A], WHITE],
        TrayState::Lesson => [[0x00, 0x70, 0x4A], WHITE],
        TrayState::Viewing | TrayState::Control => [[0xFF, 0xC2, 0x1A], [0x17, 0x17, 0x1C]],
    }
}

fn text_key(state: TrayState) -> &'static str {
    match state {
        TrayState::Normal => "tray.normal",
        TrayState::Lesson => "tray.lesson",
        TrayState::Viewing => "tray.viewing",
        TrayState::Control => "tray.control",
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

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let lang = app.state::<UiState>().lock().lang().to_owned();
    TrayIconBuilder::with_id(ID)
        .icon(image(TrayState::Normal))
        .tooltip(t(&lang, "tray.normal", &[]))
        .on_tray_icon_event(|tray, event| {
            let TrayIconEvent::Click {
                button: MouseButton::Left | MouseButton::Right,
                button_state,
                ..
            } = event
            else {
                return;
            };
            let app = tray.app_handle().clone();
            match button_state {
                MouseButtonState::Down => app.state::<UiState>().lock().menu.press(),
                // Windows cannot be created inside an event handler.
                MouseButtonState::Up => {
                    tauri::async_runtime::spawn(async move { windows::toggle_menu(&app) });
                }
            }
        })
        .build(app)?;
    Ok(())
}

/// Carries out what the student chose in the menu. Async: it may create a window.
#[tauri::command]
pub async fn menu_do(app: AppHandle, item: String) {
    windows::hide_menu(&app);
    match item.as_str() {
        "about" => windows::open(&app, windows::About),
        "demo" => windows::open(&app, windows::Demo),
        "submit" => files::submit(&app),
        "install" => windows::open(&app, windows::Install),
        "hand" => {
            let state = app.state::<UiState>();
            let state = state.lock();
            state.send(UiMsg::Hand { on: !state.hand });
        }
        "logout" => {
            let state = app.state::<UiState>();
            state.lock().send(UiMsg::LoginConfirm { ok: false });
        }
        // Escape only closes it.
        _ => {}
    }
}

/// Shows the current state, language and computer name.
pub fn update(app: &AppHandle) -> tauri::Result<()> {
    let (state, tooltip) = {
        let state = app.state::<UiState>();
        let inner = state.lock();
        let mut tooltip = t(inner.lang(), text_key(inner.tray), &[]);
        if let Some(config) = inner.config.as_ref().filter(|c| !c.pc_name.is_empty()) {
            tooltip = format!("{tooltip} - {}", config.pc_name);
        }
        (inner.tray, tooltip)
    };
    let Some(tray) = app.tray_by_id(ID) else {
        return Ok(());
    };
    tray.set_icon(Some(image(state)))?;
    tray.set_tooltip(Some(tooltip))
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
