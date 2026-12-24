//! A message for a program that has no window yet.

use crate::util::wide;
use windows::core::PCWSTR;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND};

/// Waits until the person has closed it.
pub fn error(title: &str, text: &str) {
    let (title, text) = (wide(title), wide(text));
    let style = MB_OK | MB_ICONERROR | MB_SETFOREGROUND;
    // SAFETY: both texts are zero-terminated and live until the call returns.
    unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), style) };
}
