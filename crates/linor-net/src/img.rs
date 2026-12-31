//! Resizing and JPEG encoding of screen pictures (4.1.3).

use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageFormat};
use linor_core::screen::Frame;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ImgError {
    #[error("the size does not match the data")]
    Size,
    #[error("resize: {0}")]
    Resize(String),
    #[error("jpeg: {0}")]
    Jpeg(#[from] image::ImageError),
}

pub fn bgra_to_rgb(bgra: &[u8]) -> Vec<u8> {
    let pixels = bgra.as_chunks::<4>().0.iter();
    pixels.flat_map(|[b, g, r, _]| [*r, *g, *b]).collect()
}

/// Size of a picture that is at most `max_w` wide. The height of a smaller one is even.
pub fn fit(w: u32, h: u32, max_w: u32) -> (u32, u32) {
    if w <= max_w {
        return (w, h);
    }
    let half = (f64::from(h) * f64::from(max_w) / f64::from(w) / 2.0).round();
    // Never above `h`, which is a u32.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let half = half as u32;
    (max_w, half.max(1) * 2)
}

/// Makes a wide picture smaller; others come back as they are.
pub fn resize_bgra(frame: Frame, max_w: u32) -> Result<Frame, ImgError> {
    let (w, h) = fit(frame.w, frame.h, max_w);
    if w == frame.w {
        return Ok(frame);
    }
    let resize = |e: &dyn std::fmt::Display| ImgError::Resize(e.to_string());
    let from = ImageRef::new(frame.w, frame.h, &frame.bgra, PixelType::U8x4);
    let from = from.map_err(|e| resize(&e))?;
    let mut to = Image::new(w, h, PixelType::U8x4);
    // The fourth byte is not transparency.
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
        .use_alpha(false);
    Resizer::new()
        .resize(&from, &mut to, &options)
        .map_err(|e| resize(&e))?;
    let bgra = to.into_vec();
    Ok(Frame { w, h, bgra })
}

/// Width and height that a JPEG says it has. A small file may claim a picture that fills the
/// memory of the one who opens it.
pub fn jpeg_size(jpeg: &[u8]) -> Option<(u16, u16)> {
    let mut rest = jpeg.strip_prefix(&[0xFF, 0xD8])?;
    loop {
        let &[0xFF, marker, a, b, ref body @ ..] = rest else {
            return None;
        };
        // SOF0 to SOF15 without DHT, JPG and DAC.
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let &[_, h1, h2, w1, w2, ..] = body else {
                return None;
            };
            return Some((u16::from_be_bytes([w1, w2]), u16::from_be_bytes([h1, h2])));
        }
        let len = usize::from(u16::from_be_bytes([a, b])).checked_sub(2)?;
        rest = body.get(len..)?;
    }
}

/// Opens a JPEG whose size was checked before.
pub fn decode_jpeg(jpeg: &[u8]) -> Result<Frame, ImgError> {
    let rgb = image::load_from_memory_with_format(jpeg, ImageFormat::Jpeg)?.to_rgb8();
    let (w, h) = rgb.dimensions();
    let bgra = rgb.pixels().flat_map(|p| [p[2], p[1], p[0], 0]).collect();
    Ok(Frame { w, h, bgra })
}

pub fn encode_jpeg(rgb: &[u8], w: u32, h: u32, quality: u8) -> Result<Vec<u8>, ImgError> {
    if rgb.len() as u64 != u64::from(w) * u64::from(h) * 3 {
        return Err(ImgError::Size);
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality).encode(rgb, w, h, ExtendedColorType::Rgb8)?;
    Ok(out)
}

/// One small picture of the whole screen (4.1.4).
pub fn thumbnail(frame: Frame, max_w: u32, quality: u8) -> Result<(u32, u32, Vec<u8>), ImgError> {
    let small = resize_bgra(frame, max_w)?;
    let jpeg = encode_jpeg(&bgra_to_rgb(&small.bgra), small.w, small.h, quality)?;
    Ok((small.w, small.h, jpeg))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A colour gradient.
    pub fn gradient(w: u32, h: u32) -> Frame {
        let byte = |v: u32, max: u32| u8::try_from(v * 255 / max).unwrap();
        let rows = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
        let bgra = rows
            .flat_map(|(x, y)| [byte(x, w), byte(y, h), 128, 0])
            .collect();
        Frame { w, h, bgra }
    }

    #[test]
    fn ratio() {
        assert_eq!(fit(1920, 1080, 320), (320, 180));
        assert_eq!(fit(1366, 768, 320), (320, 180));
        assert_eq!(fit(1280, 1024, 320), (320, 256));
        assert_eq!(fit(300, 201, 320), (300, 201));
        assert_eq!(fit(8000, 2, 160), (160, 2));
    }

    #[test]
    fn colours_change_places() {
        assert_eq!(bgra_to_rgb(&[1, 2, 3, 9, 4, 5, 6, 9]), [3, 2, 1, 6, 5, 4]);
    }

    #[test]
    fn a_jpeg_tells_its_size() {
        let (_, _, jpeg) = thumbnail(gradient(300, 200), 320, 60).unwrap();
        assert_eq!(jpeg_size(&jpeg), Some((300, 200)));
        assert_eq!(jpeg_size(&jpeg[..20]), None);
        assert_eq!(jpeg_size(b"abc"), None);
    }

    #[test]
    fn thumbnail_opens_again() {
        let (w, h, jpeg) = thumbnail(gradient(1366, 768), 320, 60).unwrap();
        assert_eq!((w, h), (320, 180));
        let open = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        assert_eq!(open.dimensions(), (320, 180));
        // Blue grows to the right and green to the bottom.
        let [_, green, blue] = open.get_pixel(310, 10).0;
        assert!(blue > 220 && green < 40, "{green} {blue}");
        let frame = decode_jpeg(&jpeg).unwrap();
        assert_eq!((frame.w, frame.h), (320, 180));
        let at = (10 * 320 + 310) * 4;
        assert_eq!(frame.bgra[at..at + 2], [blue, green]);
        assert!(decode_jpeg(b"abc").is_err());
        assert!(encode_jpeg(&[0; 5], 1, 2, 60).is_err());
    }
}
