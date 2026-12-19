//! Soft proofing: show a picture the way another color space or a printer's profile would
//! reproduce it, and mark the colors that profile cannot show. Glint draws in sRGB, so the
//! picture is sent into the target profile and back again; what comes back changed is what the
//! target cannot hold.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use image::RgbaImage;
use moxcms::{ColorProfile, DataColorSpace, Layout, RenderingIntent, Transform16BitExecutor, TransformExecutor, TransformOptions};

/// What to proof against.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Srgb,
    DisplayP3,
    AdobeRgb,
    /// An .icc file: a printer, paper or screen profile.
    File(PathBuf),
}

impl Target {
    pub const BUILT_IN: [Target; 3] = [Target::Srgb, Target::DisplayP3, Target::AdobeRgb];

    pub fn label(&self) -> String {
        match self {
            Target::Srgb => "sRGB".into(),
            Target::DisplayP3 => "Display P3".into(),
            Target::AdobeRgb => "Adobe RGB (1998)".into(),
            Target::File(p) => p.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_else(|| "Profile".into()),
        }
    }

    /// A short text that names the target, for settings and for telling two targets apart.
    pub fn id(&self) -> String {
        match self {
            Target::Srgb => "srgb".into(),
            Target::DisplayP3 => "p3".into(),
            Target::AdobeRgb => "adobe".into(),
            Target::File(p) => format!("file:{}", p.display()),
        }
    }

    pub fn from_id(id: &str) -> Option<Target> {
        match id {
            "srgb" => Some(Target::Srgb),
            "p3" => Some(Target::DisplayP3),
            "adobe" => Some(Target::AdobeRgb),
            _ => id.strip_prefix("file:").map(|p| Target::File(PathBuf::from(p))),
        }
    }
}

/// Profiles installed on this computer (printers, papers, screens), by name.
pub fn installed_profiles() -> Vec<Target> {
    let mut dirs: Vec<PathBuf> = vec![
        PathBuf::from("/usr/share/color/icc"),
        PathBuf::from("/usr/local/share/color/icc"),
        PathBuf::from("/var/lib/colord/icc"),
        PathBuf::from("/Library/ColorSync/Profiles"),
        PathBuf::from("/System/Library/ColorSync/Profiles"),
        PathBuf::from(r"C:\Windows\System32\spool\drivers\color"),
    ];
    if let Some(d) = dirs::data_dir() {
        dirs.push(d.join("color/icc"));
        dirs.push(d.join("icc"));
    }
    if let Some(h) = dirs::home_dir() {
        dirs.push(h.join(".color/icc"));
        dirs.push(h.join("Library/ColorSync/Profiles"));
    }
    let mut found = Vec::new();
    for d in dirs {
        walk(&d, 0, &mut found);
    }
    found.sort_by_key(|t| t.label().to_lowercase());
    found.dedup_by_key(|t| t.label().to_lowercase());
    found
}

fn walk(dir: &Path, depth: u32, out: &mut Vec<Target>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() && depth < 3 {
            walk(&p, depth + 1, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("icc") || x.eq_ignore_ascii_case("icm")) {
            out.push(Target::File(p));
        }
    }
}

/// A target ready to use on pictures.
pub struct Proofer {
    to: Arc<Transform16BitExecutor>,
    back: Arc<Transform16BitExecutor>,
    /// Four values per pixel in the target space (RGBA, or CMYK).
    pub inks: bool,
}

impl Proofer {
    pub fn new(t: &Target) -> Result<Proofer, String> {
        let srgb = ColorProfile::new_srgb();
        let profile = match t {
            Target::Srgb => ColorProfile::new_srgb(),
            Target::DisplayP3 => ColorProfile::new_display_p3(),
            Target::AdobeRgb => ColorProfile::new_adobe_rgb(),
            Target::File(p) => {
                let bytes = std::fs::read(p).map_err(|e| format!("Could not read {}: {e}", p.display()))?;
                ColorProfile::new_from_slice(&bytes).map_err(|e| format!("{} is not a usable profile: {e:?}", p.display()))?
            }
        };
        let (mid, inks) = match profile.color_space {
            DataColorSpace::Rgb => (Layout::Rgba, false),
            DataColorSpace::Cmyk => (Layout::Cmyka, true),
            _ => return Err("Only RGB and CMYK profiles can be used for proofing".into()),
        };
        let opts = TransformOptions { rendering_intent: RenderingIntent::RelativeColorimetric, ..Default::default() };
        let to = srgb.create_transform_16bit(Layout::Rgba, &profile, mid, opts).map_err(|e| format!("Could not use this profile: {e:?}"))?;
        let back = profile.create_transform_16bit(mid, &srgb, Layout::Rgba, opts).map_err(|e| format!("Could not use this profile: {e:?}"))?;
        Ok(Proofer { to, back, inks })
    }

    /// The picture as the target shows it (drawn on an sRGB screen), and a picture that is
    /// grey where the target cannot show the color and clear elsewhere.
    pub fn apply(&self, img: &RgbaImage) -> (RgbaImage, RgbaImage) {
        let src = img.as_raw();
        let mut out = vec![0u8; src.len()];
        let mut warn = vec![0u8; src.len()];
        // A band of pixels at a time keeps the 16-bit working copies small.
        const BAND: usize = 1 << 18;
        for ((s_band, o_band), w_band) in src.chunks(BAND * 4).zip(out.chunks_mut(BAND * 4)).zip(warn.chunks_mut(BAND * 4)) {
            let wide: Vec<u16> = s_band.iter().map(|v| *v as u16 * 257).collect();
            let mut mid = vec![0u16; wide.len()];
            let mut back = vec![0u16; wide.len()];
            if self.to.transform(&wide, &mut mid).is_err() || self.back.transform(&mid, &mut back).is_err() {
                return (img.clone(), RgbaImage::new(img.width(), img.height()));
            }
            for (((o, s), w), b) in o_band.chunks_exact_mut(4).zip(s_band.chunks_exact(4)).zip(w_band.chunks_exact_mut(4)).zip(back.chunks_exact(4)) {
                for i in 0..3 {
                    o[i] = ((b[i] as u32 + 128) / 257) as u8;
                }
                o[3] = s[3];
                let d = (0..3).map(|i| (o[i] as i32 - s[i] as i32).abs()).max().unwrap_or(0);
                if d > OUT_OF_RANGE {
                    w.copy_from_slice(&[140, 140, 140, 205]);
                }
            }
        }
        (RgbaImage::from_raw(img.width(), img.height(), out).unwrap(), RgbaImage::from_raw(img.width(), img.height(), warn).unwrap())
    }
}

/// The picture in an RGB profile's own numbers, with the profile's bytes to put in the file.
/// Colors the profile cannot hold are brought to its nearest edge.
pub fn to_space(img: &RgbaImage, t: &Target) -> Result<(RgbaImage, Vec<u8>), String> {
    let (profile, bytes) = match t {
        Target::Srgb => {
            let p = ColorProfile::new_srgb();
            let b = p.encode().map_err(|e| format!("{e:?}"))?;
            (p, b)
        }
        Target::DisplayP3 => {
            let p = ColorProfile::new_display_p3();
            let b = p.encode().map_err(|e| format!("{e:?}"))?;
            (p, b)
        }
        Target::AdobeRgb => {
            let p = ColorProfile::new_adobe_rgb();
            let b = p.encode().map_err(|e| format!("{e:?}"))?;
            (p, b)
        }
        Target::File(path) => {
            let b = std::fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
            (ColorProfile::new_from_slice(&b).map_err(|e| format!("{} is not a usable profile: {e:?}", path.display()))?, b)
        }
    };
    if profile.color_space != DataColorSpace::Rgb {
        return Err("Pictures can only be saved in an RGB profile".into());
    }
    let opts = TransformOptions { rendering_intent: RenderingIntent::RelativeColorimetric, ..Default::default() };
    let tr = ColorProfile::new_srgb().create_transform_8bit(Layout::Rgba, &profile, Layout::Rgba, opts).map_err(|e| format!("Could not use this profile: {e:?}"))?;
    let mut out = vec![0u8; img.as_raw().len()];
    tr.transform(img.as_raw(), &mut out).map_err(|e| format!("{e:?}"))?;
    Ok((RgbaImage::from_raw(img.width(), img.height(), out).unwrap(), bytes))
}

/// How far a channel must move on the way through the target to count as out of range.
const OUT_OF_RANGE: i32 = 10;

#[cfg(test)]
mod tests {
    use super::*;

    fn swatches() -> RgbaImage {
        // Grey, a muted color and two very saturated ones.
        let px = [[128, 128, 128, 255], [150, 120, 110, 255], [0, 255, 0, 255], [0, 80, 255, 255]];
        RgbaImage::from_fn(4, 1, |x, _| image::Rgba(px[x as usize]))
    }

    #[test]
    fn a_wider_space_shows_an_srgb_picture_unchanged_and_names_roundtrip() {
        for t in Target::BUILT_IN {
            let p = Proofer::new(&t).unwrap();
            let (out, warn) = p.apply(&swatches());
            for (a, b) in out.pixels().zip(swatches().pixels()) {
                for i in 0..3 {
                    assert!((a[i] as i32 - b[i] as i32).abs() <= 3, "{:?}: {a:?} vs {b:?}", t);
                }
            }
            assert!(warn.pixels().all(|p| p[3] == 0), "{:?}", t);
            assert_eq!(Target::from_id(&t.id()), Some(t.clone()));
        }
        assert_eq!(Target::from_id("file:/x/y.icc"), Some(Target::File("/x/y.icc".into())));
    }

    #[test]
    fn a_print_profile_dulls_saturated_colors_and_marks_them() {
        // Uses a CMYK profile from this computer when there is one.
        let Some(t) = installed_profiles().into_iter().find(|t| matches!(t, Target::File(p) if p.to_string_lossy().contains("SWOP") || p.to_string_lossy().contains("FOGRA39"))) else { eprintln!("no print profile installed, skipped"); return };
        let p = Proofer::new(&t).unwrap();
        assert!(p.inks);
        let (out, warn) = p.apply(&swatches());
        assert_eq!(warn.get_pixel(0, 0)[3], 0, "grey is printable");
        assert!(warn.get_pixel(2, 0)[3] > 0, "pure green is not");
        assert!(out.get_pixel(2, 0)[1] < 250 && out.get_pixel(2, 0)[0] > 10, "and prints duller");
    }

    #[test]
    fn saving_in_another_space_changes_the_numbers_and_carries_the_profile() {
        let img = RgbaImage::from_fn(2, 1, |x, _| image::Rgba(if x == 0 { [128, 128, 128, 255] } else { [220, 60, 40, 200] }));
        let (out, icc) = to_space(&img, &Target::DisplayP3).unwrap();
        assert!(icc.len() > 100 && &icc[36..40] == b"acsp", "a real profile");
        // The same red looks less saturated in the wider space, so its numbers move toward grey; alpha stays.
        let (a, b) = (img.get_pixel(1, 0), out.get_pixel(1, 0));
        assert!(b[0] < a[0] && b[1] > a[1] && b[3] == 200, "{a:?} -> {b:?}");
        assert!((out.get_pixel(0, 0)[0] as i32 - 128).abs() <= 2, "grey stays grey");
        assert!(to_space(&img, &Target::File("/nowhere.icc".into())).is_err());
    }

    #[test]
    fn something_that_is_not_a_profile_is_refused() {
        let d = std::env::temp_dir().join(format!("glint-test-{}-badicc", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("x.icc");
        std::fs::write(&f, b"not a profile").unwrap();
        assert!(Proofer::new(&Target::File(f)).is_err());
        assert!(Proofer::new(&Target::File(d.join("missing.icc"))).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
