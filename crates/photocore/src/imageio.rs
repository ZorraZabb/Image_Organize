//! Decoding (with EXIF orientation), metadata and thumbnails.

use std::fs::File;
use std::io::{BufReader, Cursor, Seek};
use std::path::Path;

use anyhow::{Context, Result};
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, RgbImage};

pub const SUPPORTED_EXT: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "heic", "heif", "hif"];

/// HEIF container with an HEVC brand (iPhone photos, Sony/Canon .hif).
pub fn is_heic(bytes: &[u8]) -> bool {
    bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && matches!(&bytes[8..12], b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"hevm" | b"hevs" | b"mif1" | b"msf1")
}

/// Decode HEIC with the pure-Rust `heic-rs` (grid tiles, 8/10-bit, rotation/mirror applied).
fn decode_heic(bytes: &[u8]) -> Result<DynamicImage> {
    let opts = heic_rs::DecodeOptions::default().with_layout(heic_rs::PixelLayout::Rgb8);
    let img = heic_rs::decode(bytes, &opts).map_err(|e| anyhow::anyhow!("HEIC: {e}"))?;
    let rgb = RgbImage::from_raw(img.width, img.height, img.data).ok_or_else(|| anyhow::anyhow!("HEIC: bad buffer"))?;
    Ok(DynamicImage::ImageRgb8(rgb))
}

pub fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED_EXT.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

#[derive(Debug, Clone, Default)]
pub struct Exif {
    pub orientation: u32,
    pub taken_at: Option<String>, // "YYYY-MM-DD HH:MM:SS"
    pub camera: Option<String>,
}

pub fn read_exif(path: &Path) -> Exif {
    match File::open(path) {
        Ok(f) => exif_from(&mut BufReader::new(f)),
        Err(_) => Exif { orientation: 1, ..Default::default() },
    }
}

fn exif_from<R: std::io::BufRead + Seek>(r: &mut R) -> Exif {
    let mut out = Exif { orientation: 1, ..Default::default() };
    let Ok(ex) = exif::Reader::new().read_from_container(r) else { return out };
    if let Some(o) = ex.get_field(exif::Tag::Orientation, exif::In::PRIMARY) {
        out.orientation = o.value.get_uint(0).unwrap_or(1);
    }
    for tag in [exif::Tag::DateTimeOriginal, exif::Tag::DateTime] {
        if let Some(f) = ex.get_field(tag, exif::In::PRIMARY) {
            if let exif::Value::Ascii(ref v) = f.value {
                if let Some(s) = v.first().and_then(|b| std::str::from_utf8(b).ok()) {
                    if let Some(t) = normalize_exif_date(s) {
                        out.taken_at = Some(t);
                        break;
                    }
                }
            }
        }
    }
    let make = ex.get_field(exif::Tag::Make, exif::In::PRIMARY).map(|f| f.display_value().to_string());
    let model = ex.get_field(exif::Tag::Model, exif::In::PRIMARY).map(|f| f.display_value().to_string());
    out.camera = match (make, model) {
        (Some(a), Some(b)) => Some(format!("{} {}", a.trim_matches('"'), b.trim_matches('"'))),
        (a, b) => a.or(b).map(|s| s.trim_matches('"').to_string()),
    };
    out
}

/// "2023:05:01 12:34:56" (also "...T...GMT+2" from Apple Vision Pro) -> "2023-05-01 12:34:56"
fn normalize_exif_date(s: &str) -> Option<String> {
    let b = s.trim().as_bytes();
    if b.len() < 19 || b.starts_with(b"0000") {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digits(0..4) && digits(5..7) && digits(8..10) && digits(11..13) && digits(14..16) && digits(17..19)) {
        return None;
    }
    let t = std::str::from_utf8(&b[..19]).ok()?;
    Some(format!("{}-{}-{} {}", &t[0..4], &t[5..7], &t[8..10], &t[11..19]))
}

fn apply_orientation(img: DynamicImage, o: u32) -> DynamicImage {
    match o {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

pub struct Loaded {
    pub rgb: RgbImage,
    /// size of the original file before any downscale
    pub width: u32,
    pub height: u32,
    pub exif: Exif,
    pub format: String,
}

/// Decode an image, apply EXIF orientation and downscale so the long side is
/// at most `max_side` (models never need more; saves memory on 48MP photos).
pub fn load(path: &Path, max_side: u32) -> Result<Loaded> {
    let bytes = std::fs::read(path).with_context(|| format!("open {}", path.display()))?;
    load_bytes(&bytes, max_side).with_context(|| format!("decode {}", path.display()))
}

pub fn load_bytes(bytes: &[u8], max_side: u32) -> Result<Loaded> {
    let mut exif = exif_from(&mut Cursor::new(bytes));
    let (img, format) = if is_heic(bytes) {
        // HEIF rotation lives in the container (irot/imir) and the decoder has
        // applied it; EXIF orientation must be ignored or we'd rotate twice.
        exif.orientation = 1;
        (decode_heic(bytes)?, "heic".to_string())
    } else {
        let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
        let format = reader.format().map(|f| format!("{f:?}").to_lowercase()).unwrap_or_default();
        let mut reader = reader;
        reader.no_limits();
        (reader.decode()?, format)
    };
    let img = apply_orientation(img, exif.orientation);
    let (width, height) = (img.width(), img.height());
    let img = if width.max(height) > max_side { img.resize(max_side, max_side, FilterType::Triangle) } else { img };
    Ok(Loaded { rgb: img.to_rgb8(), width, height, exif, format })
}

pub fn save_thumb(rgb: &RgbImage, max_side: u32, dest: &Path) -> Result<()> {
    let img = DynamicImage::ImageRgb8(rgb.clone());
    let t = if rgb.width().max(rgb.height()) > max_side { img.thumbnail(max_side, max_side) } else { img };
    if let Some(p) = dest.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut out = std::io::BufWriter::new(File::create(dest)?);
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82);
    t.to_rgb8().write_with_encoder(enc)?;
    Ok(())
}

/// Bicubic resize helper used by model preprocessing.
pub fn resize_exact(rgb: &RgbImage, w: u32, h: u32) -> RgbImage {
    image::imageops::resize(rgb, w, h, FilterType::CatmullRom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exif_dates() {
        assert_eq!(normalize_exif_date("2023:05:01 12:34:56").as_deref(), Some("2023-05-01 12:34:56"));
        assert_eq!(normalize_exif_date("2024:04:22T14:38:09GMT+2").as_deref(), Some("2024-04-22 14:38:09"));
        assert_eq!(normalize_exif_date("0000:00:00 00:00:00"), None);
        assert_eq!(normalize_exif_date("garbage"), None);
    }

    #[test]
    fn heic_brand_sniffing() {
        let mut b = vec![0, 0, 0, 24];
        b.extend_from_slice(b"ftypheic");
        assert!(is_heic(&b));
        b[8..12].copy_from_slice(b"avif");
        assert!(!is_heic(&b));
        assert!(!is_heic(b"\xff\xd8\xff"));
    }
}
