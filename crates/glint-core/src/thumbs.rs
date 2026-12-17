//! Thumbnails and previews. Thumbnails are small JPEGs kept in the cache folder; deleting that
//! folder is always safe, they are made again when needed.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use exif::{In, Tag};
use image::{DynamicImage, RgbaImage};

use crate::catalog::Photo;

/// Longest side of a cached thumbnail, in pixels.
pub const THUMB_EDGE: u32 = 384;

pub fn thumb_file(cache: &Path, id: i64) -> PathBuf {
    cache.join(format!("{:03}", id / 1000)).join(format!("{id}.jpg"))
}

/// Turns a picture the way its EXIF orientation says (1 = as stored).
pub fn apply_orientation(img: DynamicImage, o: u8) -> DynamicImage {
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

/// The small preview many camera files carry inside them.
fn embedded_preview(path: &Path) -> Option<DynamicImage> {
    let ex = exif::Reader::new().read_from_container(&mut BufReader::new(File::open(path).ok()?)).ok()?;
    let off = ex.get_field(Tag::JPEGInterchangeFormat, In::THUMBNAIL)?.value.get_uint(0)? as usize;
    let len = ex.get_field(Tag::JPEGInterchangeFormatLength, In::THUMBNAIL)?.value.get_uint(0)? as usize;
    let bytes = ex.buf().get(off..off.checked_add(len)?)?;
    image::load_from_memory(bytes).ok()
}

fn decode(p: &Photo) -> Option<DynamicImage> {
    if p.raw { embedded_preview(Path::new(&p.path)) } else { image::open(&p.path).ok() }
}

fn rgba(img: DynamicImage) -> RgbaImage {
    img.to_rgba8()
}

fn is_fresh(thumb: &Path, source_mtime: i64) -> bool {
    std::fs::metadata(thumb)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .is_some_and(|d| d.as_secs() as i64 >= source_mtime)
}

/// The photo's thumbnail, made and cached on first use. None when nothing can be shown (for
/// example a RAW file with no inside preview).
pub fn load_thumb(cache: &Path, p: &Photo) -> Option<RgbaImage> {
    let file = thumb_file(cache, p.id);
    if is_fresh(&file, p.mtime)
        && let Ok(img) = image::open(&file)
    {
        return Some(rgba(img));
    }
    let img = decode(p)?;
    let small = apply_orientation(img.thumbnail(THUMB_EDGE, THUMB_EDGE), p.orientation);
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(f) = File::create(&file) {
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 82);
        let _ = small.to_rgb8().write_with_encoder(enc);
    }
    Some(rgba(small))
}

/// A bigger picture for the single-photo view, fitted inside `max_edge`.
pub fn load_preview(p: &Photo, max_edge: u32) -> Option<RgbaImage> {
    let img = decode(p)?;
    let img = if img.width().max(img.height()) > max_edge { img.thumbnail(max_edge, max_edge) } else { img };
    Some(rgba(apply_orientation(img, p.orientation)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation_swaps_sides_when_turned() {
        let img = DynamicImage::new_rgb8(40, 10);
        assert_eq!(apply_orientation(img.clone(), 1).width(), 40);
        assert_eq!(apply_orientation(img.clone(), 6).width(), 10);
        assert_eq!(apply_orientation(img.clone(), 8).height(), 40);
        assert_eq!(apply_orientation(img, 3).width(), 40);
    }

    #[test]
    fn thumbnails_are_made_once_then_read_back() {
        let dir = std::env::temp_dir().join(format!("glint-test-{}-thumbs", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("big.png");
        image::RgbImage::from_fn(1000, 500, |x, _| image::Rgb([(x / 4) as u8, 40, 80])).save(&src).unwrap();
        let p = Photo { id: 7, path: src.to_string_lossy().into(), mtime: 0, orientation: 6, ..Default::default() };
        let cache = dir.join("cache");
        let t = load_thumb(&cache, &p).unwrap();
        assert_eq!((t.width(), t.height()), (192, 384));
        assert!(thumb_file(&cache, 7).exists());
        std::fs::remove_file(&src).unwrap();
        assert!(load_thumb(&cache, &p).is_some(), "second read comes from the cache");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
