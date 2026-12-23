//! Pictures of the primary monitor through GDI (4.1.1).

use crate::error::{Ctx, Result, WinError};
use linor_core::screen::Frame;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
};

/// Real pixels: the process must be aware of the scaling (`enable_dpi_awareness`).
fn screen_size() -> (i32, i32) {
    // SAFETY: plain calls without pointers.
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// The drawing contexts and the picture memory of one screen size. Stays on its thread.
pub struct Capturer {
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *const u8,
    size: (i32, i32),
}

impl Capturer {
    pub fn new() -> Result<Self> {
        let size = screen_size();
        if size.0 <= 0 || size.1 <= 0 {
            return Err(WinError::Other("no monitor".into()));
        }
        // SAFETY: every handle is released in `Drop`, also after an error below, because
        // releasing an empty handle only fails.
        unsafe {
            let mut new = Self {
                screen: GetDC(None),
                memory: HDC::default(),
                bitmap: HBITMAP::default(),
                old: HGDIOBJ::default(),
                bits: std::ptr::null(),
                size,
            };
            if new.screen.is_invalid() {
                return Err(WinError::Other("GetDC".into()));
            }
            new.memory = CreateCompatibleDC(Some(new.screen));
            if new.memory.is_invalid() {
                return Err(WinError::Other("CreateCompatibleDC".into()));
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
                    biWidth: size.0,
                    // Negative: the first row is the top one.
                    biHeight: -size.1,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let screen = Some(new.screen);
            new.bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, None, 0)
                .ctx("CreateDIBSection")?;
            new.bits = bits.cast();
            new.old = SelectObject(new.memory, new.bitmap.into());
            Ok(new)
        }
    }

    /// Fails while the secure desktop or another desktop is shown.
    pub fn capture(&mut self) -> Result<Frame> {
        if screen_size() != self.size {
            *self = Self::new()?;
        }
        let (w, h) = self.size;
        let side = |v: i32| u32::try_from(v).unwrap_or(0);
        let len = side(w) as usize * side(h) as usize * 4;
        // SAFETY: both contexts are valid. The bitmap has `w * h` pixels of 4 bytes and lives
        // as long as `self`; `GdiFlush` ends the drawing before the memory is read.
        let bgra = unsafe {
            let rop = SRCCOPY | CAPTUREBLT;
            BitBlt(self.memory, 0, 0, w, h, Some(self.screen), 0, 0, rop).ctx("BitBlt")?;
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, len).to_vec()
        };
        let (w, h) = (side(w), side(h));
        Ok(Frame { w, h, bgra })
    }
}

impl Drop for Capturer {
    fn drop(&mut self) {
        // SAFETY: created by `new` and released once; empty handles only make the calls fail.
        unsafe {
            if !self.old.is_invalid() {
                SelectObject(self.memory, self.old);
            }
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.memory);
            ReleaseDC(None, self.screen);
        }
    }
}

/// Position on the virtual screen; the primary monitor begins at (0, 0).
pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut at = POINT::default();
    // SAFETY: `at` receives the result.
    unsafe { GetCursorPos(&mut at) }.ok()?;
    Some((at.x, at.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a visible desktop, so it is skipped where the screen cannot be read.
    #[test]
    fn picture_has_the_size_of_the_screen() {
        let _screen = crate::screen_test();
        let mut capturer = Capturer::new().unwrap();
        if let Err(e) = capturer.capture() {
            eprintln!("skipped: {e}");
            return;
        }
        for _ in 0..2 {
            let frame = capturer.capture().unwrap();
            let (w, h) = screen_size();
            assert_eq!((frame.w, frame.h), (w as u32, h as u32));
            assert_eq!(frame.bgra.len(), (w * h * 4) as usize);
        }
        let _ = cursor_pos();
    }
}
