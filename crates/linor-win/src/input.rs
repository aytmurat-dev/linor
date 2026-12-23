//! Mouse and keyboard of the teacher on this computer (7.8).

use linor_core::proto::{InputEvent, InputMode, MouseButton};
use std::collections::HashSet;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    BlockInput, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};

/// Keys that a keyboard sends with the prefix E0: page up to down arrow, print screen,
/// insert, delete, the Windows keys, menu, divide, num lock, right control and right alt.
const EXTENDED: &[std::ops::RangeInclusive<u16>] = &[
    0x21..=0x28,
    0x2C..=0x2E,
    0x5B..=0x5D,
    0x6F..=0x6F,
    0x90..=0x90,
    0xA3..=0xA3,
    0xA5..=0xA5,
];

fn mouse(flags: MOUSE_EVENT_FLAGS, x: u16, y: u16, data: i32) -> INPUT {
    let mi = MOUSEINPUT {
        dx: x.into(),
        dy: y.into(),
        mouseData: data.cast_unsigned(),
        dwFlags: flags,
        ..MOUSEINPUT::default()
    };
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    }
}

fn keyboard(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let ki = KEYBDINPUT {
        wVk: VIRTUAL_KEY(vk),
        wScan: scan,
        dwFlags: flags,
        ..KEYBDINPUT::default()
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

fn key(vk: u16, down: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if EXTENDED.iter().any(|keys| keys.contains(&vk)) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    // SAFETY: a plain call. Some programs read the scan code only.
    let scan = unsafe { MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC) };
    keyboard(vk, u16::try_from(scan).unwrap_or(0), flags)
}

fn button(b: MouseButton, down: bool) -> INPUT {
    let flags = match (b, down) {
        (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
        (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
        (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
        (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
        (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
        (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
    };
    mouse(flags, 0, 0, 0)
}

fn inputs(event: &InputEvent) -> Vec<INPUT> {
    match event {
        InputEvent::Move { x, y } => {
            vec![mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, *x, *y, 0)]
        }
        InputEvent::Down { b } => vec![button(*b, true)],
        InputEvent::Up { b } => vec![button(*b, false)],
        // Only a sign of life.
        InputEvent::Wheel { dy: 0 } => Vec::new(),
        InputEvent::Wheel { dy } => vec![mouse(MOUSEEVENTF_WHEEL, 0, 0, *dy)],
        InputEvent::Key { vk, down } => vec![key(*vk, *down)],
        InputEvent::Text { s } => {
            let unit = |c, flags| keyboard(0, c, KEYEVENTF_UNICODE | flags);
            let both = |c| [unit(c, KEYBD_EVENT_FLAGS(0)), unit(c, KEYEVENTF_KEYUP)];
            s.encode_utf16().flat_map(both).collect()
        }
    }
}

fn send(list: &[INPUT]) {
    if list.is_empty() {
        return;
    }
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    // SAFETY: the list is valid for the call and `size` is the size of its elements. A
    // refusal (the lock desktop is on the screen) loses the event, which is right.
    unsafe { SendInput(list, size) };
}

/// Control of this computer. Everything must happen on one thread: Windows takes the events
/// of the thread that blocks the input and gives the input back when that thread ends.
#[derive(Default)]
pub struct Control {
    mode: InputMode,
    keys: HashSet<u16>,
    buttons: HashSet<MouseButton>,
}

impl Control {
    pub fn is_on(&self) -> bool {
        self.mode != InputMode::None
    }

    pub fn set(&mut self, mode: InputMode) {
        if mode == InputMode::None {
            self.release();
        }
        let blocked = self.mode == InputMode::Exclusive;
        self.mode = mode;
        if blocked && mode != InputMode::Exclusive {
            // SAFETY: a plain call on the thread that has blocked the input.
            let _ = unsafe { BlockInput(false) };
        }
        self.hold();
    }

    /// Ctrl+Alt+Del gives the input back to the student, so it is blocked again and again.
    pub fn hold(&self) {
        if self.mode == InputMode::Exclusive {
            // SAFETY: a plain call. It fails when the input is blocked already.
            let _ = unsafe { BlockInput(true) };
        }
    }

    pub fn event(&mut self, event: &InputEvent) {
        if !self.is_on() {
            return;
        }
        match event {
            InputEvent::Key { vk, down: true } => {
                self.keys.insert(*vk);
            }
            InputEvent::Key { vk, down: false } => {
                self.keys.remove(vk);
            }
            InputEvent::Down { b } => {
                self.buttons.insert(*b);
            }
            InputEvent::Up { b } => {
                self.buttons.remove(b);
            }
            _ => {}
        }
        send(&inputs(event));
    }

    /// A lost connection must not leave a pressed key behind.
    fn release(&mut self) {
        let keys = self.keys.drain().map(|vk| key(vk, false));
        let buttons = self.buttons.drain().map(|b| button(b, false));
        send(&keys.chain(buttons).collect::<Vec<_>>());
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.set(InputMode::None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouse_of(event: InputEvent) -> MOUSEINPUT {
        let list = inputs(&event);
        assert_eq!((list.len(), list[0].r#type), (1, INPUT_MOUSE));
        // SAFETY: the type says which part is filled in.
        unsafe { list[0].Anonymous.mi }
    }

    fn keys_of(event: InputEvent) -> Vec<KEYBDINPUT> {
        let list = inputs(&event);
        assert!(list.iter().all(|i| i.r#type == INPUT_KEYBOARD));
        // SAFETY: as above.
        list.iter().map(|i| unsafe { i.Anonymous.ki }).collect()
    }

    // Nothing is sent: the tests must not touch the mouse of the developer.
    #[test]
    fn events_become_inputs() {
        let m = mouse_of(InputEvent::Move { x: 65535, y: 1 });
        assert_eq!((m.dx, m.dy), (65535, 1));
        assert_eq!(m.dwFlags, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE);
        let up = InputEvent::Up {
            b: MouseButton::Right,
        };
        assert_eq!(mouse_of(up).dwFlags, MOUSEEVENTF_RIGHTUP);
        let wheel = mouse_of(InputEvent::Wheel { dy: -120 });
        assert_eq!(wheel.mouseData.cast_signed(), -120);
        assert!(inputs(&InputEvent::Wheel { dy: 0 }).is_empty());

        let a = keys_of(InputEvent::Key {
            vk: 0x41,
            down: true,
        })[0];
        assert_eq!((a.wVk.0, a.dwFlags.0), (0x41, 0));
        assert_ne!(a.wScan, 0);
        let left = InputEvent::Key {
            vk: 0x25,
            down: false,
        };
        let left = keys_of(left)[0].dwFlags;
        assert_eq!(left, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);

        let text = keys_of(InputEvent::Text { s: "ў😀".into() });
        let units: Vec<u16> = text.iter().step_by(2).map(|k| k.wScan).collect();
        assert_eq!(units, "ў😀".encode_utf16().collect::<Vec<_>>());
        assert!(text.iter().all(|k| k.dwFlags.contains(KEYEVENTF_UNICODE)));
        assert!(text[1].dwFlags.contains(KEYEVENTF_KEYUP));
    }

    #[test]
    fn without_a_mode_nothing_is_remembered() {
        let mut control = Control::default();
        control.event(&InputEvent::Key {
            vk: 0x41,
            down: true,
        });
        assert!(!control.is_on() && control.keys.is_empty());
    }
}
