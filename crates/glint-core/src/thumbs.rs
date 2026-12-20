//! Thumbnails and previews. Thumbnails are small JPEGs kept in the cache folder; deleting that
//! folder is always safe, they are made again when needed.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use exif::{In, Tag};
use image::{DynamicImage, RgbaImage};

use crate::catalog::Photo;
use crate::{develop, heic, rawdev};

/// Longest side of a cached thumbnail, in pixels.
pub const THUMB_EDGE: u32 = 384;

/// Where a photo's thumbnail lives. The stamp changes with the photo's edit, so an edited
/// photo never shows an old thumbnail.
pub fn thumb_file(cache: &Path, id: i64, stamp: u32) -> PathBuf {
    cache.join(format!("{:03}", id / 1000)).join(format!("{id}-{stamp:08x}.jpg"))
}

/// Deletes the saved thumbnail a photo has right now, so it is drawn again.
pub fn forget_thumb(cache: &Path, p: &Photo) {
    let _ = std::fs::remove_file(thumb_file(cache, p.id, stamp_of(p)));
}

fn stamp_of(p: &Photo) -> u32 {
    // RAW pictures are developed differently since 0.11, so their old pictures are not reused.
    p.edit.as_ref().map(|e| e.stamp()).unwrap_or(0) ^ if p.raw { 0x0b11_0001 } else { 0 }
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

static RAW_CACHE: OnceLock<PathBuf> = OnceLock::new();

/// Where developed RAW pictures are kept (they take seconds to make, so they are cached).
pub fn set_raw_cache(dir: PathBuf) {
    // Pictures developed by older versions (no -v2 in the name) are not used any more.
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with(".jpg") && !n.ends_with("-v2.jpg") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let _ = RAW_CACHE.set(dir);
}

/// A short fingerprint of a name, for cache file names.
fn fnv(s: &str) -> u32 {
    s.bytes().fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193))
}

/// Longest side of a developed RAW picture kept in the cache.
const RAW_EDGE: u32 = 2600;

/// A RAW photo developed from its real data, brightened to a normal starting look and kept at
/// RAW_EDGE. This is the picture editing works on.
fn raw_proxy(p: &Photo) -> Option<DynamicImage> {
    let file = RAW_CACHE.get().map(|d| d.join(format!("{}-{}{}-v2.jpg", p.copy_of.unwrap_or(p.id), p.mtime, p.profile.as_deref().map(|c| format!("-{:08x}", fnv(&format!("{c}{}", p.profile_colors.as_deref().unwrap_or_default())))).unwrap_or_default())));
    if let Some(f) = &file
        && let Ok(img) = image::open(f)
    {
        return Some(img);
    }
    let path = Path::new(&p.path);
    let Some(full) = rawdev::develop_with(path, RAW_EDGE, crate::camera::resolve(p.profile.as_deref(), p.profile_colors.as_deref()).as_ref()) else { return rawdev::embedded(path).or_else(|| embedded_preview(path)) };
    let small = full.thumbnail(RAW_EDGE, RAW_EDGE).to_rgba8();
    let out = DynamicImage::ImageRgba8(develop::render(&small, &develop::raw_baseline(&small)));
    if let Some(f) = &file {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
            // Older versions of this photo's picture are no longer wanted.
            if let Ok(rd) = std::fs::read_dir(dir) {
                let prefix = format!("{}-", p.copy_of.unwrap_or(p.id));
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().starts_with(&prefix) {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        }
        if let Ok(fh) = File::create(f) {
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(fh), 93);
            let _ = out.to_rgb8().write_with_encoder(enc);
        }
    }
    Some(out)
}

/// Full-quality picture for editing and for edited photos.
fn decode(p: &Photo) -> Option<DynamicImage> {
    if p.raw {
        raw_proxy(p)
    } else if heic::is_heic_ext(&p.ext) {
        heic::decode(Path::new(&p.path))
    } else {
        image::open(&p.path).ok()
    }
}

/// Quick picture for browsing: a RAW file's own JPEG instead of developing it.
fn decode_quick(p: &Photo) -> Option<DynamicImage> {
    if p.raw && p.edit.is_none() {
        let path = Path::new(&p.path);
        rawdev::embedded(path).or_else(|| embedded_preview(path)).or_else(|| raw_proxy(p))
    } else {
        decode(p)
    }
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
    let file = thumb_file(cache, p.id, stamp_of(p));
    if is_fresh(&file, p.mtime)
        && let Ok(img) = image::open(&file)
    {
        return Some(rgba(img));
    }
    let img = decode_quick(p)?;
    let mut small = apply_orientation(img.thumbnail(THUMB_EDGE, THUMB_EDGE), p.orientation);
    if let Some(e) = p.edit.as_ref().filter(|e| !e.is_default()) {
        small = DynamicImage::ImageRgba8(develop::render(&small.to_rgba8(), e));
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(f) = File::create(&file) {
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 82);
        let _ = small.to_rgb8().write_with_encoder(enc);
    }
    // Older thumbnails of this photo (from before an edit) are no longer wanted.
    if let Some(dir) = file.parent()
        && let Ok(rd) = std::fs::read_dir(dir)
    {
        let prefix = format!("{}-", p.id);
        for f in rd.flatten() {
            let n = f.file_name().to_string_lossy().into_owned();
            if n.starts_with(&prefix) && f.path() != file {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
    Some(rgba(small))
}

/// The photo turned upright and fitted inside `max_edge`, with no edit applied.
pub fn load_oriented(p: &Photo, max_edge: u32) -> Option<RgbaImage> {
    load_oriented_with(p, max_edge, decode(p)?)
}

fn load_oriented_with(p: &Photo, max_edge: u32, img: DynamicImage) -> Option<RgbaImage> {
    let img = if img.width().max(img.height()) > max_edge { img.thumbnail(max_edge, max_edge) } else { img };
    Some(rgba(apply_orientation(img, p.orientation)))
}

/// A bigger picture for the single-photo view, with the photo's edit applied.
pub fn load_preview(p: &Photo, max_edge: u32) -> Option<RgbaImage> {
    let img = load_oriented_with(p, max_edge, decode_quick(p)?)?;
    Some(match p.edit.as_ref().filter(|e| !e.is_default()) {
        Some(e) => develop::render(&img, e),
        None => img,
    })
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
        assert!(thumb_file(&cache, 7, 0).exists());
        std::fs::remove_file(&src).unwrap();
        assert!(load_thumb(&cache, &p).is_some(), "second read comes from the cache");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_edit_makes_a_new_thumbnail_and_retires_the_old_one() {
        let dir = std::env::temp_dir().join(format!("glint-test-{}-thumbs2", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("p.png");
        image::RgbImage::from_pixel(600, 400, image::Rgb([100, 100, 100])).save(&src).unwrap();
        let mut p = Photo { id: 3, path: src.to_string_lossy().into(), orientation: 1, ..Default::default() };
        let cache = dir.join("cache");
        let plain = load_thumb(&cache, &p).unwrap();
        p.edit = Some(develop::Edit { exposure: 1.5, crop: Some([0.0, 0.0, 0.5, 1.0]), ..Default::default() });
        let edited = load_thumb(&cache, &p).unwrap();
        assert!(edited.get_pixel(5, 5).0[0] > plain.get_pixel(5, 5).0[0] + 30);
        assert!(edited.width() < plain.width());
        assert!(!thumb_file(&cache, 3, 0).exists(), "old thumbnail should be gone");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
