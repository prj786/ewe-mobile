//! Pictures the back end hands over as `data:` URLs (notification icons,
//! album art, contact photos, the phone's app icons) — decoded off the UI
//! thread, in the job that read them, and scaled to what a row shows, so a
//! 4 MB cover never stalls a frame.

use base64::Engine;
use ewe::iced::widget::{image, svg};

/// A decoded picture, cheap to clone into a view.
#[derive(Clone)]
pub enum Pic {
    Raster(image::Handle),
    /// An SVG (the demo's made-up faces and app icons).
    Vector(svg::Handle),
}

impl std::fmt::Debug for Pic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Pic::Raster(_) => "Pic::Raster",
            Pic::Vector(_) => "Pic::Vector",
        })
    }
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(h) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(h);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

/// The bytes and the mime type of a `data:` URL ("" for none).
pub fn data_bytes(url: &str) -> Option<(String, Vec<u8>)> {
    let rest = url.strip_prefix("data:")?;
    let (head, body) = rest.split_once(',')?;
    let mime = head.split(';').next().unwrap_or("").to_string();
    let bytes = if head.ends_with(";base64") {
        base64::engine::general_purpose::STANDARD
            .decode(body)
            .ok()?
    } else {
        percent_decode(body)
    };
    Some((mime, bytes))
}

/// The largest picture a phone may hand over: 4096 px a side (a notification
/// icon, a contact's photo, album art). A bigger one — or one whose
/// decoding would ask for more memory than its pixels need — is no picture.
const MAX_SIDE: u32 = 4096;

/// Phone-supplied bytes as an image, within [`MAX_SIDE`] (review 5): the
/// header is read first and a picture too large is never decoded.
fn load(bytes: &[u8]) -> Option<::image::DynamicImage> {
    let mut limits = ::image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    // the pixels of the largest picture taken, as RGBA, and room to work
    limits.max_alloc = Some(2 * 4 * u64::from(MAX_SIDE) * u64::from(MAX_SIDE));
    let mut reader = ::image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.limits(limits);
    reader.decode().ok()
}

/// Decode a `data:` URL into a picture at most `max_side` pixels on its
/// longer side (a raster one; an SVG is drawn at whatever size it is given).
/// `None` for "" or anything that is no picture. Blocking: call it in a job.
pub fn decode(url: &str, max_side: u32) -> Option<Pic> {
    if url.is_empty() {
        return None;
    }
    let (mime, bytes) = data_bytes(url)?;
    if mime == "image/svg+xml" {
        return Some(Pic::Vector(svg::Handle::from_memory(bytes)));
    }
    let img = load(&bytes)?;
    let img = if img.width().max(img.height()) > max_side {
        img.thumbnail(max_side, max_side)
    } else {
        img
    };
    let rgba = img.into_rgba8();
    let (w, h) = rgba.dimensions();
    Some(Pic::Raster(image::Handle::from_rgba(w, h, rgba.into_raw())))
}

/// [`decode`], cut to its centre square first (`object-fit: cover` in a
/// square box: album art, a contact's photo).
pub fn decode_square(url: &str, side: u32) -> Option<Pic> {
    if url.is_empty() {
        return None;
    }
    let (mime, bytes) = data_bytes(url)?;
    if mime == "image/svg+xml" {
        return Some(Pic::Vector(svg::Handle::from_memory(bytes)));
    }
    let img = load(&bytes)?;
    let (w, h) = (img.width(), img.height());
    let c = w.min(h);
    let img = img.crop_imm((w - c) / 2, (h - c) / 2, c, c);
    let img = if c > side {
        img.thumbnail(side, side)
    } else {
        img
    };
    let rgba = img.into_rgba8();
    let (w, h) = rgba.dimensions();
    Some(Pic::Raster(image::Handle::from_rgba(w, h, rgba.into_raw())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> String {
        use base64::Engine;
        let img = ::image::RgbaImage::new(w, h);
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, ::image::ImageFormat::Png).unwrap();
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(out.into_inner())
        )
    }

    #[test]
    fn a_picture_larger_than_the_limit_is_no_picture() {
        // review 5: a phone's picture is read within 4096 px a side
        assert!(decode(&png(4096, 2), 128).is_some());
        assert!(decode(&png(4097, 2), 128).is_none());
        assert!(decode(&png(2, 4097), 128).is_none());
        assert!(decode_square(&png(4097, 4097), 96).is_none());
    }

    #[test]
    fn data_urls_both_ways() {
        let (m, b) = data_bytes("data:image/svg+xml;utf8,%3Csvg%3E%3C/svg%3E").unwrap();
        assert_eq!(m, "image/svg+xml");
        assert_eq!(b, b"<svg></svg>");
        let (m, b) = data_bytes("data:image/png;base64,aGk=").unwrap();
        assert_eq!(m, "image/png");
        assert_eq!(b, b"hi");
        assert!(data_bytes("https://x").is_none());
        assert!(decode("", 64).is_none());
        // bytes that are no picture are none
        assert!(decode("data:image/png;base64,aGk=", 64).is_none());
        assert!(matches!(
            decode("data:image/svg+xml;utf8,%3Csvg%3E%3C/svg%3E", 64),
            Some(Pic::Vector(_))
        ));
    }

    #[test]
    fn a_big_picture_is_scaled_to_the_row() {
        let mut png = Vec::new();
        ::image::RgbaImage::new(300, 150)
            .write_to(
                &mut std::io::Cursor::new(&mut png),
                ::image::ImageFormat::Png,
            )
            .unwrap();
        let url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&png)
        );
        assert!(matches!(decode(&url, 64), Some(Pic::Raster(_))));
    }
}
