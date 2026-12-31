//! The picture of a locked screen: one large lock on a colour or a picture (1.5.8).

use crate::consts::{LOCK_PICTURE_MAX_BYTES, LOCK_TRANSPARENCY_MAX};
use crate::policy::base::LockPolicy;
use crate::screen::Frame;
use crate::wallpaper::jpeg_size;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;

/// Red, green and blue of `#FFC21A`.
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let part = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

impl LockPolicy {
    /// The JPEG; `None` when a colour is chosen.
    pub fn jpeg(&self) -> Option<Vec<u8>> {
        STANDARD
            .decode(&self.picture)
            .ok()
            .filter(|b| !b.is_empty())
    }

    pub(crate) fn picture_ok(&self) -> bool {
        // The text is a third longer than the picture.
        self.picture.is_empty()
            || self.picture.len() <= LOCK_PICTURE_MAX_BYTES.div_ceil(3) * 4
                && self.jpeg().is_some_and(|b| jpeg_size(&b).is_some())
    }

    pub(crate) fn transparency_ok(&self) -> bool {
        self.transparency <= LOCK_TRANSPARENCY_MAX
    }
}

/// What lies under the lock.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ground {
    pub color: [u8; 3],
    /// So many percent of the desktop shine through the colour.
    pub transparency: u8,
    pub picture: Option<Frame>,
}

/// The monitor that shows the lock, on a picture of all monitors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

const WHITE: [u8; 3] = [0xFF; 3];
const INK: [u8; 3] = [0x17, 0x17, 0x1C];
/// Points in one direction of a pixel: the edges of the lock are smooth.
const FINE: u32 = 4;

/// The lock is drawn in a box of 180 x 232. Its white edge keeps it apart from any ground.
fn lock_at(x: f32, y: f32) -> Option<[u8; 3]> {
    let inside = |l: f32, t: f32, r: f32, b: f32| (l..r).contains(&x) && (t..b).contains(&y);
    let hole = (x - 90.0).hypot(y - 153.0) < 15.0 || inside(82.0, 153.0, 98.0, 188.0);
    if hole {
        return Some(WHITE);
    }
    // How far it is to the middle line of the bow.
    let bow = if y < 74.0 {
        ((x - 90.0).hypot(y - 74.0) - 44.0).abs()
    } else if y < 116.0 {
        (x - 46.0).abs().min((x - 134.0).abs())
    } else {
        f32::INFINITY
    };
    if bow < 14.0 || inside(13.0, 103.0, 167.0, 219.0) {
        Some(INK)
    } else if bow < 25.0 || inside(2.0, 92.0, 178.0, 230.0) {
        Some(WHITE)
    } else {
        None
    }
}

fn part(a: u8, b: u8, of_b: f32) -> u8 {
    let mixed = f32::from(a) + (f32::from(b) - f32::from(a)) * of_b;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = mixed.round().clamp(0.0, 255.0) as u8;
    byte
}

/// Where the pixels of one direction come from when the picture covers the monitor: the pixel
/// before, the one after and the share of the second.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn sources(to: u32, from: u32, scale: f32) -> Vec<(usize, usize, f32)> {
    let last = (from - 1) as f32;
    (0..to)
        .map(|at| {
            let source = (at as f32 + 0.5 - to as f32 / 2.0) / scale + from as f32 / 2.0 - 0.5;
            let source = source.clamp(0.0, last);
            let first = source.floor();
            let next = (first + 1.0).min(last);
            (first as usize, next as usize, source - first)
        })
        .collect()
}

/// Draws all monitors, `w` x `h`. `desktop`: what the student saw on `main` before the lock.
#[expect(clippy::cast_precision_loss)]
pub fn draw(ground: &Ground, (w, h): (u32, u32), main: Area, desktop: Option<&Frame>) -> Frame {
    let [r, g, b] = ground.color;
    let mut out = Frame {
        w,
        h,
        bgra: [b, g, r, 0].repeat(w as usize * h as usize),
    };
    let row = w as usize * 4;
    let at = |x: u32, y: u32| (main.y + y) as usize * row + (main.x + x) as usize * 4;
    let main = Area {
        w: main.w.min(w.saturating_sub(main.x)),
        h: main.h.min(h.saturating_sub(main.y)),
        ..main
    };
    if main.w == 0 || main.h == 0 {
        return out;
    }

    let whole = |f: &&Frame| f.w > 0 && f.h > 0 && f.bgra.len() == f.w as usize * f.h as usize * 4;
    if let Some(picture) = ground.picture.as_ref().filter(whole) {
        let scale = (main.w as f32 / picture.w as f32).max(main.h as f32 / picture.h as f32);
        let across = sources(main.w, picture.w, scale);
        for (y, (y0, y1, dy)) in (0..main.h).zip(sources(main.h, picture.h, scale)) {
            let line = |y: usize| &picture.bgra[y * picture.w as usize * 4..];
            let (upper, lower) = (line(y0), line(y1));
            for (x, (x0, x1, dx)) in (0..main.w).zip(&across) {
                let to = at(x, y);
                for c in 0..3 {
                    let of = |line: &[u8]| part(line[x0 * 4 + c], line[x1 * 4 + c], *dx);
                    out.bgra[to + c] = part(of(upper), of(lower), dy);
                }
            }
        }
    } else if let Some(desktop) = desktop
        .filter(whole)
        .filter(|d| (d.w, d.h) == (main.w, main.h))
    {
        let seen = u32::from(ground.transparency.min(100));
        for y in 0..main.h {
            for x in 0..main.w {
                let (to, from) = (at(x, y), (y * main.w + x) as usize * 4);
                for c in 0..3 {
                    let mixed = u32::from(out.bgra[to + c]) * (100 - seen)
                        + u32::from(desktop.bgra[from + c]) * seen;
                    out.bgra[to + c] = u8::try_from(mixed / 100).unwrap_or(u8::MAX);
                }
            }
        }
    }

    let scale = (main.h as f32 * 0.56 / 232.0).min(main.w as f32 * 0.8 / 180.0);
    let (left, top) = (
        main.w as f32 / 2.0 - 90.0 * scale,
        main.h as f32 / 2.0 - 116.0 * scale,
    );
    // Only the box of the lock: the rest would take most of the time.
    let near = |v: &u32, from: f32, size: f32| {
        (from - 1.0..from + size * scale + 1.0).contains(&(*v as f32))
    };
    for y in (0..main.h).filter(|y| near(y, top, 232.0)) {
        for x in (0..main.w).filter(|x| near(x, left, 180.0)) {
            let spot = |v: u32, i: u32| v as f32 + (i as f32 + 0.5) / FINE as f32;
            let points = (0..FINE * FINE).filter_map(|i| {
                let (px, py) = (spot(x, i % FINE), spot(y, i / FINE));
                lock_at((px - left) / scale, (py - top) / scale)
            });
            let (mut count, mut sum) = (0u32, [0u32; 3]);
            for color in points {
                count += 1;
                for (sum, c) in sum.iter_mut().zip(color) {
                    *sum += u32::from(c);
                }
            }
            if count > 0 {
                let to = at(x, y);
                let all = FINE * FINE;
                for (c, sum) in [2, 1, 0].into_iter().zip(sum) {
                    let mixed = sum + u32::from(out.bgra[to + c]) * (all - count);
                    out.bgra[to + c] = u8::try_from(mixed / all).unwrap_or(u8::MAX);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Area = Area {
        x: 0,
        y: 0,
        w: 400,
        h: 300,
    };

    fn plain(w: u32, h: u32, bgra: [u8; 4]) -> Frame {
        Frame {
            w,
            h,
            bgra: bgra.repeat((w * h) as usize),
        }
    }

    fn pixel(f: &Frame, x: u32, y: u32) -> [u8; 3] {
        let at = ((y * f.w + x) * 4) as usize;
        [f.bgra[at + 2], f.bgra[at + 1], f.bgra[at]]
    }

    #[test]
    fn colours() {
        assert_eq!(parse_color("#FFC21a"), Some([0xFF, 0xC2, 0x1A]));
        for bad in ["", "FFC21A", "#FFC21", "#FFC21AA", "#+FC21A", "#ффф"] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_dark_lock_with_a_white_edge_in_the_middle() {
        let sun = [0xFF, 0xC2, 0x1A];
        let ground = Ground {
            color: sun,
            ..Ground::default()
        };
        let f = draw(&ground, (400, 300), MAIN, None);
        assert_eq!(f.bgra.len(), 400 * 300 * 4);
        assert_eq!(pixel(&f, 0, 0), sun);
        // The keyhole, the body beside it, the edge under it, and the hole of the bow.
        assert_eq!(pixel(&f, 200, 177), WHITE);
        assert_eq!(pixel(&f, 230, 177), INK);
        assert_eq!(pixel(&f, 200, 231), WHITE);
        assert_eq!(pixel(&f, 200, 122), sun);
        // On ink the edge alone tells where the lock is.
        let dark = Ground {
            color: INK,
            ..Ground::default()
        };
        let f = draw(&dark, (400, 300), MAIN, None);
        assert_eq!(pixel(&f, 200, 231), WHITE);
    }

    #[test]
    fn the_desktop_shines_through_the_colour() {
        let mut ground = Ground {
            color: [200, 0, 0],
            transparency: 40,
            picture: None,
        };
        let desktop = plain(400, 300, [100, 100, 100, 0]);
        let f = draw(&ground, (500, 300), MAIN, Some(&desktop));
        assert_eq!(pixel(&f, 5, 5), [160, 40, 40]);
        // Another monitor has the plain colour.
        assert_eq!(pixel(&f, 450, 5), [200, 0, 0]);
        // A picture of another size is not of this monitor.
        let other = plain(10, 10, [100, 100, 100, 0]);
        let f = draw(&ground, (400, 300), MAIN, Some(&other));
        assert_eq!(pixel(&f, 5, 5), [200, 0, 0]);
        ground.transparency = 0;
        let f = draw(&ground, (400, 300), MAIN, Some(&desktop));
        assert_eq!(pixel(&f, 5, 5), [200, 0, 0]);
    }

    #[test]
    fn a_picture_covers_the_monitor() {
        // Red on the left, green in the middle, blue on the right.
        let line = [[0, 0, 255, 0], [0, 255, 0, 0], [255, 0, 0, 0]];
        let picture = Frame {
            w: 300,
            h: 10,
            bgra: line
                .iter()
                .flat_map(|c| c.repeat(100))
                .collect::<Vec<u8>>()
                .repeat(10),
        };
        let ground = Ground {
            picture: Some(picture),
            ..Ground::default()
        };
        // 30 times larger, so only the green part is seen.
        let f = draw(&ground, (400, 300), MAIN, None);
        for (x, y) in [(0, 0), (399, 0), (0, 299), (399, 299)] {
            assert_eq!(pixel(&f, x, y), [0, 255, 0]);
        }
    }

    #[test]
    fn no_size_breaks_it() {
        for (w, h) in [(0, 0), (1, 1), (1, 900), (900, 1), (3, 2)] {
            let main = Area { w, h, ..MAIN };
            assert_eq!(draw(&Ground::default(), (w, h), main, None).w, w);
        }
        // The monitor is said to be larger than everything.
        let f = draw(&Ground::default(), (50, 50), MAIN, None);
        assert_eq!(f.bgra.len(), 50 * 50 * 4);
        let far = Area { x: 60, ..MAIN };
        draw(&Ground::default(), (50, 50), far, None);
    }
}
