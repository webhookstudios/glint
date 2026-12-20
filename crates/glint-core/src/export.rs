//! Output: turning photos with their edits into finished files, one or many, plus contact sheets.
//! The originals are only read. Exported files are never overwritten: a taken name gets a number.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::imageops::FilterType;
use image::{DynamicImage, Rgba, RgbaImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{Photo, develop, heic, rawdev, thumbs};

const FONT: &[u8] = include_bytes!("../assets/PublicSans-Bold.ttf");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Jpeg,
    Png,
    /// Lossless only.
    WebP,
    Tiff,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Jpeg, Format::Png, Format::WebP, Format::Tiff];
    pub fn ext(self) -> &'static str {
        match self {
            Format::Jpeg => "jpg",
            Format::Png => "png",
            Format::WebP => "webp",
            Format::Tiff => "tif",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Format::Jpeg => "JPEG",
            Format::Png => "PNG",
            Format::WebP => "WebP (lossless)",
            Format::Tiff => "TIFF",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Resize {
    Original,
    /// Longest side in pixels.
    LongEdge(u32),
    Percent(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sharpen {
    None,
    Low,
    Standard,
    High,
}

impl Sharpen {
    pub const ALL: [Sharpen; 4] = [Sharpen::None, Sharpen::Low, Sharpen::Standard, Sharpen::High];
    pub fn label(self) -> &'static str {
        match self {
            Sharpen::None => "None",
            Sharpen::Low => "Low",
            Sharpen::Standard => "Standard",
            Sharpen::High => "High",
        }
    }
    fn amount(self) -> f32 {
        match self {
            Sharpen::None => 0.0,
            Sharpen::Low => 18.0,
            Sharpen::Standard => 35.0,
            Sharpen::High => 55.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watermark {
    pub text: String,
    /// 0 top left, 1 top right, 2 bottom left, 3 bottom right.
    pub corner: u8,
    /// Text height as a percent of the picture's short side.
    pub size: f32,
    /// 0 to 100.
    pub opacity: f32,
}

impl Default for Watermark {
    fn default() -> Self {
        Self { text: String::new(), corner: 3, size: 3.0, opacity: 70.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    pub dir: String,
    pub format: Format,
    /// JPEG quality, 1 to 100.
    pub quality: u8,
    pub resize: Resize,
    /// Allow making a picture bigger than it is.
    pub enlarge: bool,
    pub sharpen: Sharpen,
    pub watermark: Option<Watermark>,
    /// Added to the file name, before the extension.
    pub suffix: String,
    /// Copy the camera, lens, settings and date into the file (JPEG, PNG, WebP and TIFF).
    pub keep_details: bool,
    /// Also copy where the picture was taken (off unless asked for).
    pub keep_location: bool,
    /// The color space pictures are saved in: a `proof::Target` id. JPEG and PNG carry the
    /// profile with them; other formats are always sRGB.
    pub space: String,
}

impl Default for ExportSettings {
    fn default() -> Self {
        let dir = dirs::picture_dir().unwrap_or_else(|| PathBuf::from(".")).join("Glint Exports");
        Self { dir: dir.to_string_lossy().into(), format: Format::Jpeg, quality: 92, resize: Resize::Original, enlarge: false, sharpen: Sharpen::None, watermark: None, suffix: String::new(), keep_details: true, keep_location: false, space: "srgb".into() }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub failed: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub files: Vec<PathBuf>,
    pub failed: usize,
    pub cancelled: bool,
}

// ---- the picture ------------------------------------------------------------------------------

/// The photo at full size, turned upright, with its edit applied.
pub fn render_full(p: &Photo) -> Option<RgbaImage> {
    let path = Path::new(&p.path);
    let mut img = if p.raw {
        let full = rawdev::develop_with(path, u32::MAX, crate::camera::resolve(p.profile.as_deref(), p.profile_colors.as_deref()).as_ref())?.to_rgba8();
        // The same starting look the editing picture has.
        let small = DynamicImage::ImageRgba8(full.clone()).thumbnail(2600, 2600).to_rgba8();
        let base = develop::raw_baseline(&small);
        DynamicImage::ImageRgba8(develop::render(&full, &base))
    } else if heic::is_heic_ext(&p.ext) {
        heic::decode(path)?
    } else {
        image::open(path).ok()?
    };
    img = thumbs::apply_orientation(img, p.orientation);
    let rgba = img.to_rgba8();
    Some(match p.edit.as_ref().filter(|e| !e.is_default()) {
        Some(e) => develop::render(&rgba, e),
        None => rgba,
    })
}

/// Size, sharpening and watermark on a finished picture.
pub fn process(img: RgbaImage, s: &ExportSettings) -> RgbaImage {
    let (w, h) = (img.width(), img.height());
    let target = match s.resize {
        Resize::Original => (w, h),
        Resize::Percent(p) => (((w as f64 * p as f64 / 100.0).round() as u32).max(1), ((h as f64 * p as f64 / 100.0).round() as u32).max(1)),
        Resize::LongEdge(e) => {
            let f = e.max(1) as f64 / w.max(h) as f64;
            (((w as f64 * f).round() as u32).max(1), ((h as f64 * f).round() as u32).max(1))
        }
    };
    let bigger = target.0 > w || target.1 > h;
    let mut out = if target != (w, h) && (s.enlarge || !bigger) { image::imageops::resize(&img, target.0, target.1, FilterType::Lanczos3) } else { img };
    if s.sharpen != Sharpen::None {
        develop::sharpen(&mut out, s.sharpen.amount());
    }
    if let Some(wm) = s.watermark.as_ref().filter(|w| !w.text.trim().is_empty()) {
        stamp(&mut out, wm);
    }
    out
}

/// Draws text with a soft shadow so it reads on light and dark pictures.
fn draw_text(img: &mut RgbaImage, text: &str, px: f32, x: i32, y: i32, color: [u8; 3], alpha: f32) {
    let Ok(font) = FontRef::try_from_slice(FONT) else { return };
    let scaled = font.as_scaled(PxScale::from(px));
    let mut pen = x as f32;
    let base = y as f32 + scaled.ascent();
    let mut prev = None;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(p) = prev {
            pen += scaled.kern(p, id);
        }
        let glyph = id.with_scale_and_position(PxScale::from(px), ab_glyph::point(pen, base));
        pen += scaled.h_advance(id);
        prev = Some(id);
        if let Some(o) = font.outline_glyph(glyph) {
            let b = o.px_bounds();
            o.draw(|gx, gy, cov| {
                let (ix, iy) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if ix < 0 || iy < 0 || ix >= img.width() as i32 || iy >= img.height() as i32 {
                    return;
                }
                let px = img.get_pixel_mut(ix as u32, iy as u32);
                let a = (cov * alpha).clamp(0.0, 1.0);
                for i in 0..3 {
                    px[i] = (px[i] as f32 * (1.0 - a) + color[i] as f32 * a) as u8;
                }
            });
        }
    }
}

fn text_width(text: &str, px: f32) -> f32 {
    let Ok(font) = FontRef::try_from_slice(FONT) else { return 0.0 };
    let s = font.as_scaled(PxScale::from(px));
    text.chars().map(|c| s.h_advance(s.glyph_id(c))).sum()
}

fn stamp(img: &mut RgbaImage, wm: &Watermark) {
    let px = (img.width().min(img.height()) as f32 * wm.size.clamp(0.5, 20.0) / 100.0).max(8.0);
    let (tw, th) = (text_width(&wm.text, px) as i32, px as i32);
    let m = (px * 0.8) as i32;
    let (w, h) = (img.width() as i32, img.height() as i32);
    let x = if wm.corner % 2 == 0 { m } else { w - tw - m };
    let y = if wm.corner < 2 { m } else { h - th - m };
    let a = (wm.opacity / 100.0).clamp(0.0, 1.0);
    let off = (px / 14.0).ceil() as i32;
    draw_text(img, &wm.text, px, x + off, y + off, [0, 0, 0], a * 0.55);
    draw_text(img, &wm.text, px, x, y, [255, 255, 255], a);
}

// ---- files ------------------------------------------------------------------------------------

/// Claims a file name that is free in `dir`, adding " 2", " 3" and so on when needed. The empty
/// file it leaves behind is what keeps two workers from picking the same name.
pub fn claim_path(dir: &Path, stem: &str, ext: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for n in 1u32.. {
        let name = if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

pub fn encode(img: &RgbaImage, format: Format, quality: u8, path: &Path) -> Result<(), String> {
    encode_with_profile(img, format, quality, path, None)
}

/// `encode`, putting a color profile (ICC bytes) in the file when the format can carry one.
pub fn encode_with_profile(img: &RgbaImage, format: Format, quality: u8, path: &Path, icc: Option<&[u8]>) -> Result<(), String> {
    use image::ImageEncoder;
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let w = std::io::BufWriter::new(file);
    let res = match format {
        Format::Jpeg => {
            // JPEG has no transparency: flatten onto white.
            let mut rgb = image::RgbImage::new(img.width(), img.height());
            for (o, p) in rgb.pixels_mut().zip(img.pixels()) {
                let a = p[3] as f32 / 255.0;
                for i in 0..3 {
                    o[i] = (p[i] as f32 * a + 255.0 * (1.0 - a)) as u8;
                }
            }
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(w, quality.clamp(1, 100));
            if let Some(b) = icc {
                let _ = enc.set_icc_profile(b.to_vec());
            }
            rgb.write_with_encoder(enc)
        }
        Format::Png => {
            let mut enc = image::codecs::png::PngEncoder::new(w);
            if let Some(b) = icc {
                let _ = enc.set_icc_profile(b.to_vec());
            }
            img.write_with_encoder(enc)
        }
        Format::WebP => img.write_with_encoder(image::codecs::webp::WebPEncoder::new_lossless(w)),
        Format::Tiff => img.write_with_encoder(image::codecs::tiff::TiffEncoder::new(w)),
    };
    res.map_err(|e| e.to_string())
}

fn stem_of(p: &Photo, s: &ExportSettings) -> String {
    let stem = Path::new(&p.name).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|| "photo".into());
    let suffix: String = s.suffix.chars().filter(|c| !matches!(c, '/' | '\\' | '\0')).collect();
    format!("{stem}{suffix}{}", if p.copy_of.is_some() { " copy" } else { "" })
}

/// Makes one finished file. Returns where it went.
pub fn export_one(p: &Photo, s: &ExportSettings) -> Result<PathBuf, String> {
    let img = render_full(p).ok_or_else(|| format!("Could not read {}", p.name))?;
    write_finished(process(img, s), &stem_of(p, s), s, Some(p))
}

fn write_finished(img: RgbaImage, stem: &str, s: &ExportSettings, from: Option<&Photo>) -> Result<PathBuf, String> {
    // A wider color space: the numbers change and the profile goes into the file (JPEG and PNG only).
    let (img, icc) = match crate::proof::Target::from_id(&s.space).filter(|t| *t != crate::proof::Target::Srgb) {
        Some(t) if matches!(s.format, Format::Jpeg | Format::Png) => {
            let (i, b) = crate::proof::to_space(&img, &t)?;
            (i, Some(b))
        }
        _ => (img, None),
    };
    let path = claim_path(Path::new(&s.dir), stem, s.format.ext()).map_err(|e| format!("Could not write to {}: {e}", s.dir))?;
    if let Err(e) = encode_with_profile(&img, s.format, s.quality, &path, icc.as_deref()) {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    if s.keep_details && let Some(p) = from && let Ok(bytes) = std::fs::read(&path) {
        let block = crate::exifout::build(p, s.keep_location);
        let with = match s.format {
            Format::Jpeg => crate::exifout::insert_into_jpeg(&bytes, &block),
            Format::Png => crate::exifout::insert_into_png(&bytes, &block),
            Format::WebP => crate::exifout::insert_into_webp(&bytes, &block, img.width(), img.height()),
            Format::Tiff => crate::exifout::insert_into_tiff(&bytes, &block),
        };
        let _ = std::fs::write(&path, with);
    }
    Ok(path)
}

fn own_format(p: &Photo) -> Option<Format> {
    if p.raw || heic::is_heic_ext(&p.ext) {
        return None;
    }
    match p.ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => Some(Format::Jpeg),
        "png" => Some(Format::Png),
        "webp" => Some(Format::WebP),
        "tif" | "tiff" => Some(Format::Tiff),
        _ => None,
    }
}

/// Writes the edited picture over the photo's own file, in the same format and at full size.
/// The old file is first copied into `backup_dir`. Camera RAW, HEIC and other formats Glint
/// cannot write are refused. Returns the file's path.
pub fn replace_original(p: &Photo, backup_dir: &Path) -> Result<PathBuf, String> {
    let format = own_format(p).ok_or_else(|| format!("{} is a {} file, which Glint cannot save over", p.name, p.ext.to_uppercase()))?;
    if p.edit.as_ref().is_none_or(|e| e.is_default()) && p.orientation <= 1 {
        return Err(format!("{} has no changes to save", p.name));
    }
    let path = Path::new(&p.path);
    let img = render_full(p).ok_or_else(|| format!("Could not read {}", p.name))?;
    // Keep the old file first.
    let stem = path.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|| "photo".into());
    let kept = claim_path(backup_dir, &stem, &p.ext.to_ascii_lowercase()).map_err(|e| format!("Could not keep a copy of {}: {e}", p.name))?;
    if let Err(e) = std::fs::copy(path, &kept) {
        let _ = std::fs::remove_file(&kept);
        return Err(format!("Could not keep a copy of {}: {e}", p.name));
    }
    let tmp = path.with_file_name(format!(".{}.glint-tmp", p.name));
    if let Err(e) = encode(&img, format, 95, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if format == Format::Jpeg && let Ok(bytes) = std::fs::read(&tmp) {
        let with = crate::exifout::insert_into_jpeg(&bytes, &crate::exifout::build(p, true));
        let _ = std::fs::write(&tmp, with);
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not replace {}: {e}", p.name)
    })?;
    Ok(path.to_path_buf())
}

/// `replace_original` for several photos, one at a time.
pub fn replace_batch(photos: &[Photo], backup_dir: &Path, cancel: &AtomicBool, progress: impl Fn(Progress)) -> Summary {
    let (mut files, mut failed) = (Vec::new(), 0);
    for (i, p) in photos.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        match replace_original(p, backup_dir) {
            Ok(f) => files.push(f),
            Err(_) => failed += 1,
        }
        progress(Progress { done: i + 1, total: photos.len(), failed });
    }
    Summary { files, failed, cancelled: cancel.load(Ordering::Relaxed) }
}

fn pool(n: usize) -> rayon::ThreadPool {
    rayon::ThreadPoolBuilder::new().num_threads(n).build().expect("thread pool")
}

/// Exports every photo. Runs a few at a time (full-size pictures are large), reports after each
/// one, and stops early when `cancel` is set.
pub fn export_batch(photos: &[Photo], s: &ExportSettings, cancel: &AtomicBool, progress: impl Fn(Progress) + Sync) -> Summary {
    let done = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    let total = photos.len();
    let files: Vec<Option<PathBuf>> = pool(3).install(|| {
        photos
            .par_iter()
            .map(|p| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let r = export_one(p, s).ok();
                if r.is_none() {
                    failed.fetch_add(1, Ordering::Relaxed);
                }
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                progress(Progress { done: d, total, failed: failed.load(Ordering::Relaxed) });
                r
            })
            .collect()
    });
    Summary { files: files.into_iter().flatten().collect(), failed: failed.load(Ordering::Relaxed), cancelled: cancel.load(Ordering::Relaxed) }
}

// ---- contact sheets ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Page {
    Letter,
    A4,
    Square,
}

impl Page {
    pub const ALL: [Page; 3] = [Page::Letter, Page::A4, Page::Square];
    pub fn label(self) -> &'static str {
        match self {
            Page::Letter => "Letter",
            Page::A4 => "A4",
            Page::Square => "Square",
        }
    }
    /// Pixels at about 150 dpi.
    pub fn size(self) -> (u32, u32) {
        match self {
            Page::Letter => (1275, 1650),
            Page::A4 => (1240, 1754),
            Page::Square => (1600, 1600),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SheetSettings {
    pub page: Page,
    pub columns: u32,
    pub names: bool,
}

impl Default for SheetSettings {
    fn default() -> Self {
        Self { page: Page::Letter, columns: 4, names: true }
    }
}

/// How many photos fit on one page.
pub fn sheet_capacity(o: &SheetSettings) -> usize {
    let (_, rows, _) = sheet_grid(o);
    (rows * o.columns.max(1)) as usize
}

fn sheet_grid(o: &SheetSettings) -> (u32, u32, u32) {
    let (w, h) = o.page.size();
    let (margin, gap) = (60u32, 20u32);
    let cols = o.columns.clamp(1, 12);
    let cell = (w - 2 * margin - gap * (cols - 1)) / cols;
    let label = if o.names { 30 } else { 0 };
    let rows = ((h - 2 * margin + gap) / (cell + label + gap)).max(1);
    (cell, rows, label)
}

/// Lays the photos out on pages (with their edits), saving each page as a picture in the
/// export folder. Returns the page files.
pub fn contact_sheets(photos: &[Photo], o: &SheetSettings, s: &ExportSettings, cancel: &AtomicBool, progress: impl Fn(Progress) + Sync) -> Result<Vec<PathBuf>, String> {
    let (cell, rows, label) = sheet_grid(o);
    let cols = o.columns.clamp(1, 12);
    let per = (rows * cols) as usize;
    let (pw, ph) = o.page.size();
    let (margin, gap) = (60u32, 20u32);
    let done = AtomicUsize::new(0);
    let total = photos.len();
    let loaded: Vec<Option<RgbaImage>> = pool(3).install(|| {
        photos
            .par_iter()
            .map(|p| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let img = thumbs::load_preview(p, cell * 2);
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                progress(Progress { done: d, total, failed: 0 });
                img
            })
            .collect()
    });
    if cancel.load(Ordering::Relaxed) {
        return Ok(vec![]);
    }
    let mut files = vec![];
    for (pi, chunk) in photos.chunks(per).enumerate() {
        let mut page = RgbaImage::from_pixel(pw, ph, Rgba([255, 255, 255, 255]));
        for (i, p) in chunk.iter().enumerate() {
            let (c, r) = ((i as u32) % cols, (i as u32) / cols);
            let (x0, y0) = (margin + c * (cell + gap), margin + r * (cell + label + gap));
            if let Some(img) = &loaded[pi * per + i] {
                let fit = DynamicImage::ImageRgba8(img.clone()).resize(cell, cell, FilterType::Lanczos3).to_rgba8();
                let (ox, oy) = (x0 + (cell - fit.width()) / 2, y0 + (cell - fit.height()) / 2);
                image::imageops::overlay(&mut page, &fit, ox as i64, oy as i64);
            }
            if o.names {
                let name = Path::new(&p.name).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
                let px = 18.0;
                let mut shown = name.clone();
                while shown.chars().count() > 3 && text_width(&shown, px) > cell as f32 {
                    shown.pop();
                }
                if shown != name {
                    shown.push('…');
                }
                draw_text(&mut page, &shown, px, x0 as i32, (y0 + cell + 6) as i32, [70, 70, 70], 1.0);
            }
        }
        let fmt = if s.format == Format::Png { Format::Png } else { Format::Jpeg };
        let path = claim_path(Path::new(&s.dir), &format!("Contact sheet {}", pi + 1), fmt.ext()).map_err(|e| e.to_string())?;
        encode(&page, fmt, 90, &path)?;
        files.push(path);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("glint-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn picture(dir: &Path, name: &str, w: u32, h: u32) -> Photo {
        let img = RgbaImage::from_fn(w, h, |x, y| Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, 90, 255]));
        let path = dir.join(name);
        DynamicImage::ImageRgba8(img).to_rgb8().save(&path).unwrap();
        Photo { path: path.to_string_lossy().into(), name: name.into(), ext: "jpg".into(), orientation: 1, ..Default::default() }
    }

    fn settings(dir: &Path) -> ExportSettings {
        ExportSettings { dir: dir.join("out").to_string_lossy().into(), ..Default::default() }
    }

    #[test]
    fn saving_over_the_original_keeps_the_old_file_and_refuses_what_it_cannot_write() {
        let d = temp("replace");
        let mut p = picture(&d, "a.jpg", 120, 80);
        let before = std::fs::read(&p.path).unwrap();
        let backup = d.join("kept");
        // Nothing changed: refused, file untouched.
        assert!(replace_original(&p, &backup).is_err());
        assert_eq!(std::fs::read(&p.path).unwrap(), before);
        // With an edit: the file changes, the old one is kept, no temp file is left behind.
        p.edit = Some(develop::Edit { exposure: 1.0, ..Default::default() });
        let out = replace_original(&p, &backup).unwrap();
        assert_ne!(std::fs::read(&out).unwrap(), before);
        assert_eq!(image::open(&out).unwrap().width(), 120);
        let kept: Vec<_> = std::fs::read_dir(&backup).unwrap().flatten().collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(kept[0].path()).unwrap(), before);
        assert!(std::fs::read_dir(&d).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".glint-tmp")));
        // RAW and HEIC are refused.
        let mut raw = p.clone();
        raw.raw = true;
        assert!(replace_original(&raw, &backup).is_err());
        let mut heic = p.clone();
        heic.ext = "heic".into();
        assert!(replace_original(&heic, &backup).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_wider_color_space_is_saved_with_its_profile_in_jpeg_and_png_only() {
        let d = temp("space");
        let p = picture(&d, "a.jpg", 60, 40);
        let has = |path: &Path, tag: &[u8]| std::fs::read(path).unwrap().windows(tag.len()).any(|w| w == tag);
        let mut s = settings(&d);
        s.keep_details = false;
        let plain = export_one(&p, &s).unwrap();
        assert!(!has(&plain, b"ICC_PROFILE"), "sRGB stays as it was");
        s.space = "adobe".into();
        let j = export_one(&p, &s).unwrap();
        assert!(has(&j, b"ICC_PROFILE"));
        assert_eq!(image::open(&j).unwrap().width(), 60);
        s.format = Format::Png;
        assert!(has(&export_one(&p, &s).unwrap(), b"iCCP"));
        s.format = Format::Tiff;
        let t = export_one(&p, &s).unwrap();
        assert!(!has(&t, b"ICC_PROFILE"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn resize_modes_give_the_right_sizes() {
        let img = RgbaImage::new(400, 200);
        let mut s = ExportSettings::default();
        s.resize = Resize::LongEdge(100);
        assert_eq!(process(img.clone(), &s).dimensions(), (100, 50));
        s.resize = Resize::Percent(50);
        assert_eq!(process(img.clone(), &s).dimensions(), (200, 100));
        s.resize = Resize::Original;
        assert_eq!(process(img, &s).dimensions(), (400, 200));
    }

    #[test]
    fn small_pictures_are_not_enlarged_unless_asked() {
        let img = RgbaImage::new(100, 50);
        let mut s = ExportSettings { resize: Resize::LongEdge(400), ..Default::default() };
        assert_eq!(process(img.clone(), &s).dimensions(), (100, 50));
        s.enlarge = true;
        assert_eq!(process(img, &s).dimensions(), (400, 200));
    }

    #[test]
    fn names_are_never_reused() {
        let d = temp("names");
        let a = claim_path(&d, "pic", "jpg").unwrap();
        let b = claim_path(&d, "pic", "jpg").unwrap();
        let c = claim_path(&d, "pic", "jpg").unwrap();
        assert_eq!(a.file_name().unwrap(), "pic.jpg");
        assert_eq!(b.file_name().unwrap(), "pic 2.jpg");
        assert_eq!(c.file_name().unwrap(), "pic 3.jpg");
    }

    #[test]
    fn every_format_writes_a_readable_file() {
        let d = temp("formats");
        let p = picture(&d, "a.jpg", 64, 48);
        for f in Format::ALL {
            let s = ExportSettings { format: f, ..settings(&d) };
            let out = export_one(&p, &s).unwrap();
            assert_eq!(out.extension().unwrap(), f.ext());
            let back = image::open(&out).unwrap();
            assert_eq!((back.width(), back.height()), (64, 48), "{f:?}");
        }
    }

    #[test]
    fn the_edit_is_in_the_exported_file() {
        let d = temp("edit");
        let mut p = picture(&d, "a.jpg", 64, 48);
        let plain = export_one(&p, &ExportSettings { format: Format::Png, ..settings(&d) }).unwrap();
        p.edit = Some(develop::Edit { exposure: 1.0, ..Default::default() });
        let bright = export_one(&p, &ExportSettings { format: Format::Png, suffix: "-b".into(), ..settings(&d) }).unwrap();
        let mean = |f: &Path| image::open(f).unwrap().to_rgb8().as_raw().iter().map(|&v| v as u64).sum::<u64>();
        assert!(mean(&bright) > mean(&plain));
    }

    #[test]
    fn the_original_is_not_touched() {
        let d = temp("orig");
        let p = picture(&d, "a.jpg", 64, 48);
        let before = std::fs::read(&p.path).unwrap();
        export_one(&p, &settings(&d)).unwrap();
        assert_eq!(before, std::fs::read(&p.path).unwrap());
    }

    #[test]
    fn watermark_only_changes_its_corner() {
        let base = RgbaImage::from_pixel(400, 300, Rgba([60, 90, 120, 255]));
        let s = ExportSettings { watermark: Some(Watermark { text: "Glint".into(), corner: 3, size: 8.0, opacity: 100.0 }), ..Default::default() };
        let out = process(base.clone(), &s);
        let changed = |x0: u32, y0: u32, x1: u32, y1: u32| (y0..y1).any(|y| (x0..x1).any(|x| out.get_pixel(x, y) != base.get_pixel(x, y)));
        assert!(changed(200, 200, 400, 300), "text should show bottom right");
        assert!(!changed(0, 0, 200, 150), "top left stays untouched");
    }

    #[test]
    fn sharpen_changes_an_edge_but_not_a_flat_area() {
        let img = RgbaImage::from_fn(100, 100, |x, _| if x < 50 { Rgba([60, 60, 60, 255]) } else { Rgba([200, 200, 200, 255]) });
        let s = ExportSettings { sharpen: Sharpen::High, ..Default::default() };
        let out = process(img.clone(), &s);
        assert_eq!(out.get_pixel(10, 50), img.get_pixel(10, 50));
        assert_ne!(out.get_pixel(49, 50), img.get_pixel(49, 50));
    }

    #[test]
    fn batch_exports_all_counts_failures_and_stops_when_cancelled() {
        let d = temp("batch");
        let mut photos: Vec<Photo> = (0..6).map(|i| picture(&d, &format!("p{i}.jpg"), 80, 60)).collect();
        photos.push(Photo { path: d.join("missing.jpg").to_string_lossy().into(), name: "missing.jpg".into(), ext: "jpg".into(), orientation: 1, ..Default::default() });
        let s = settings(&d);
        let seen = AtomicUsize::new(0);
        let sum = export_batch(&photos, &s, &AtomicBool::new(false), |_| {
            seen.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!((sum.files.len(), sum.failed, seen.load(Ordering::Relaxed)), (6, 1, 7));
        let cancelled = export_batch(&photos, &ExportSettings { suffix: "-c".into(), ..s }, &AtomicBool::new(true), |_| {});
        assert!(cancelled.files.is_empty() && cancelled.cancelled);
    }

    #[test]
    fn a_contact_sheet_page_holds_a_grid_and_more_photos_make_more_pages() {
        let d = temp("sheet");
        let o = SheetSettings { page: Page::Letter, columns: 3, names: true };
        let cap = sheet_capacity(&o);
        assert!(cap >= 6);
        let photos: Vec<Photo> = (0..cap + 2).map(|i| picture(&d, &format!("s{i}.jpg"), 90, 60)).collect();
        let files = contact_sheets(&photos, &o, &settings(&d), &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(files.len(), 2);
        let page = image::open(&files[0]).unwrap();
        assert_eq!((page.width(), page.height()), Page::Letter.size());
        // Not just a white page.
        assert!(page.to_rgb8().pixels().any(|p| p[0] < 200));
    }
}
