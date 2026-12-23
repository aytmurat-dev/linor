//! A picture of the screen, passed from `linor-win` to `linor-net` (Phase 4).

/// Rows from top to bottom without gaps, 4 bytes (B, G, R, unused) per pixel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

/// Moves a cursor position on a screen of `from` pixels to a picture of `to` pixels.
/// `(-1, -1)`: not known or outside.
pub fn scale_cursor(cursor: Option<(i32, i32)>, from: (u32, u32), to: (u32, u32)) -> (i32, i32) {
    let scale = |v: i32, from: u32, to: u32| {
        let v = u32::try_from(v).ok().filter(|v| *v < from)?;
        i32::try_from(u64::from(v) * u64::from(to) / u64::from(from)).ok()
    };
    cursor
        .and_then(|(x, y)| Some((scale(x, from.0, to.0)?, scale(y, from.1, to.1)?)))
        .unwrap_or((-1, -1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_follows_the_size() {
        let to_half = |c| scale_cursor(c, (1920, 1080), (960, 540));
        assert_eq!(to_half(Some((1919, 1079))), (959, 539));
        assert_eq!(to_half(Some((0, 0))), (0, 0));
        // Another monitor, or not known.
        assert_eq!(to_half(Some((-5, 10))), (-1, -1));
        assert_eq!(to_half(Some((1920, 10))), (-1, -1));
        assert_eq!(to_half(None), (-1, -1));
    }
}
