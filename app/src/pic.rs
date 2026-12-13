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
    let img = ::image::load_from_memory(&bytes).ok()?;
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
    let img = ::image::load_from_memory(&bytes).ok()?;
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
