//! HEIC / HEIF pictures (what phones save), read with the pure-Rust `heic-decoder` crate.

use std::path::Path;

use image::{DynamicImage, RgbImage};

pub const EXTS: &[&str] = &["heic", "heif", "hif"];

pub fn is_heic_ext(ext: &str) -> bool {
    EXTS.contains(&ext.to_ascii_lowercase().as_str())
}

/// Size, and the raw EXIF bytes if the file has them, without decoding the picture.
pub fn probe(path: &Path) -> Option<((u32, u32), Option<Vec<u8>>)> {
    let bytes = std::fs::read(path).ok()?;
    let info = heic_decoder::probe(&bytes).ok()?;
    let exif = heic_decoder::read_metadata(&bytes).ok().and_then(|m| m.exif);
    Some(((info.width as u32, info.height as u32), exif))
}

/// The whole picture, already turned the way the file says (so its EXIF orientation must not be
/// applied again).
pub fn decode(path: &Path) -> Option<DynamicImage> {
    let bytes = std::fs::read(path).ok()?;
    let img = heic_decoder::decode(&bytes).ok()?;
    let rgb = img.to_rgb8().ok()?;
    RgbImage::from_raw(rgb.width as u32, rgb.height as u32, rgb.data).map(DynamicImage::ImageRgb8)
}
