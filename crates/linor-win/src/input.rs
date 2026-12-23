//! Mouse and keyboard of the teacher on this computer (7.8).

use crate::error::{Ctx, Result, WinError};
use linor_core::tools::{Button, InputEvent};
use std::collections::BTreeSet;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    BlockInput, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};

/// Turns the student's own mouse and keyboard off or on. Windows remembers the thread: only
/// the same one can turn them on again, and its end does it, too.
pub fn block_input(on: bool) -> Result<()> {
    // SAFETY: plain call.
    unsafe { BlockInput(on) }.ctx("BlockInput")
}

/// Keys that exist twice on a keyboard; this flag names the ones outside the number pad.
fn is_extended(vk: u8) -> bool {
    // Page Up … Down, Insert, Delete, Windows, menu, divide, Num Lock, right Ctrl and Alt.
    matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B..=0x5D | 0x6F | 0x90 | 0xA3 | 0xA5)
}

fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn virtual_key(vk: u8, down: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS::default();
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    if is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    // SAFETY: plain call.
    let scan = unsafe { MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC) };
    key(vk.into(), u16::try_from(scan).unwrap_or(0), flags)
}

fn mouse(flags: MOUSE_EVENT_FLAGS, at: (u16, u16), wheel: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: at.0.into(),
                dy: at.1.into(),
                // The field has no sign, but a turn towards the user is negative.
                mouseData: wheel.cast_unsigned(),
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn button(b: Button, down: bool) -> INPUT {
    let flags = match (b, down) {
        (Button::Left, true) => MOUSEEVENTF_LEFTDOWN,
        (Button::Left, false) => MOUSEEVENTF_LEFTUP,
        (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
        (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
        (Button::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
        (Button::Middle, false) => MOUSEEVENTF_MIDDLEUP,
    };
    mouse(flags, (0, 0), 0)
}

fn inputs(event: &InputEvent) -> Vec<INPUT> {
    match event {
        InputEvent::Move { x, y } => {
            vec![mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, (*x, *y), 0)]
        }
        InputEvent::Down { b } => vec![button(*b, true)],
        InputEvent::Up { b } => vec![button(*b, false)],
        InputEvent::Wheel { dy } => vec![mouse(MOUSEEVENTF_WHEEL, (0, 0), *dy)],
        InputEvent::Key { vk, down } => vec![virtual_key(*vk, *down)],
        InputEvent::Text { s } => {
            let both = |unit| {
                let up = KEYEVENTF_UNICODE | KEYEVENTF_KEYUP;
                [key(0, unit, KEYEVENTF_UNICODE), key(0, unit, up)]
            };
            s.encode_utf16().flat_map(both).collect()
        }
    }
}

fn send(list: &[INPUT]) -> Result<()> {
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    // SAFETY: every element is complete and `size` is the size of one.
    let sent = unsafe { SendInput(list, size) };
    if sent as usize == list.len() {
        return Ok(());
    }
    Err(WinError::Other("SendInput was refused".into()))
}

/// Sends the events and remembers what is held down, so nothing stays pressed.
#[derive(Default)]
pub struct Injector {
    keys: BTreeSet<u8>,
    buttons: Vec<Button>,
}

impl Injector {
    pub fn send(&mut self, event: &InputEvent) -> Result<()> {
        match event {
            InputEvent::Key { vk, down: true } => {
                self.keys.insert(*vk);
            }
            InputEvent::Key { vk, down: false } => {
                self.keys.remove(vk);
            }
            InputEvent::Down { b } if !self.buttons.contains(b) => self.buttons.push(*b),
            InputEvent::Up { b } => self.buttons.retain(|held| held != b),
            _ => {}
        }
        send(&inputs(event))
    }

    /// Lets everything go.
    pub fn release(&mut self) {
        let keys = std::mem::take(&mut self.keys).into_iter();
        let mut list: Vec<_> = keys.map(|vk| virtual_key(vk, false)).collect();
        list.extend(self.buttons.drain(..).map(|b| button(b, false)));
        if !list.is_empty() {
            let _ = send(&list);
        }
    }
}

impl Drop for Injector {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_become_inputs() {
        let text = InputEvent::Text { s: "ў😀".into() };
        // One unit and a pair, each pressed and released.
        assert_eq!(inputs(&text).len(), 6);
        let wheel = &inputs(&InputEvent::Wheel { dy: -120 })[0];
        // SAFETY: the field was filled in by `mouse`.
        let data = unsafe { wheel.Anonymous.mi.mouseData };
        assert_eq!(data.cast_signed(), -120);
        let left = &inputs(&InputEvent::Key {
            vk: 0x25,
            down: false,
        })[0];
        // SAFETY: the field was filled in by `key`.
        let flags = unsafe { left.Anonymous.ki.dwFlags };
        assert_eq!(flags, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
        assert!(!is_extended(0x41) && !is_extended(0x60));
    }

    #[test]
    fn held_keys_are_remembered() {
        let mut injector = Injector::default();
        // Shift alone changes nothing on the desktop of the test. A computer without a
        // desktop refuses it, but the state is the same.
        let shift = |down| InputEvent::Key { vk: 0x10, down };
        let _ = injector.send(&shift(true));
        assert_eq!(injector.keys.len(), 1);
        let _ = injector.send(&shift(false));
        assert!(injector.keys.is_empty());
        let _ = injector.send(&shift(true));
        injector.release();
        assert!(injector.keys.is_empty());
    }
}
