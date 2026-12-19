//! Small neural networks that run on this computer to understand a picture, for masks that find
//! their own area. The files are not part of Glint: each is downloaded once, when the user asks,
//! checked against a known fingerprint, and kept in Glint's data folder. Without one, the masks
//! use the picture-based finders instead.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use image::{RgbaImage, imageops};
use sha2::{Digest, Sha256};
use tract_onnx::prelude::*;

/// A model Glint can download.
pub struct Model {
    pub id: &'static str,
    pub label: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    /// For showing before the download, in bytes.
    pub size: u64,
    pub license: &'static str,
    /// The square size the model looks at.
    pub side: usize,
}

/// Finds the main thing in a picture (U²-Net, small version).
pub const SUBJECT: Model = Model {
    id: "subject",
    label: "Subject finder",
    file: "u2netp.onnx",
    url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2netp.onnx",
    sha256: "309c8469258dda742793dce0ebea8e6dd393174f89934733ecc8b14c76f4ddd8",
    size: 4_574_861,
    license: "Apache-2.0",
    side: 320,
};

/// Finds sky, water and people (SegFormer-B2 trained on ADE20K).
pub const SCENE: Model = Model {
    id: "scene",
    label: "Sky finder",
    file: "skywater_segformer_b2_fp32.onnx",
    url: "https://huggingface.co/Realcat/skywater_seg/resolve/main/skywater_segformer_b2_fp32.onnx",
    sha256: "e4e9a6927c2d910c3243f86e392b18da715b41c03e6e6f41672f8f6b8eaa71b5",
    size: 99_310_780,
    license: "MIT",
    side: 384,
};

/// Finds faces and their eyes, nose and mouth corners (YuNet, MIT license).
pub const FACE_FIND: Model = Model {
    id: "face-find",
    label: "Face finder",
    file: "face_detection_yunet_2023mar.onnx",
    url: "https://huggingface.co/opencv/face_detection_yunet/resolve/main/face_detection_yunet_2023mar.onnx",
    sha256: "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4",
    size: 232_589,
    license: "MIT",
    side: 640,
};

/// Turns a face into 128 numbers that are close for the same person (SFace, Apache-2.0).
pub const FACE_MATCH: Model = Model {
    id: "face-match",
    label: "Face matcher",
    file: "face_recognition_sface_2021dec.onnx",
    url: "https://huggingface.co/opencv/face_recognition_sface/resolve/main/face_recognition_sface_2021dec.onnx",
    sha256: "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79",
    size: 38_696_353,
    license: "Apache-2.0",
    side: 112,
};

pub const ALL: [&Model; 4] = [&SUBJECT, &SCENE, &FACE_FIND, &FACE_MATCH];

static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where downloaded models live. Call once at start.
pub fn set_dir(dir: PathBuf) {
    *DIR.lock().unwrap() = Some(dir);
}

thread_local! {
    static THIS_THREAD: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Like `set_dir`, but only for the calling thread (so tests that need a model do not change
/// what other tests see).
#[doc(hidden)]
pub fn set_dir_for_this_thread(dir: PathBuf) {
    THIS_THREAD.with(|t| *t.borrow_mut() = Some(dir));
}

pub fn path_of(m: &Model) -> Option<PathBuf> {
    if let Some(d) = THIS_THREAD.with(|t| t.borrow().clone()) {
        return Some(d.join(m.file));
    }
    DIR.lock().ok()?.as_ref().map(|d| d.join(m.file))
}

pub fn installed(m: &Model) -> bool {
    path_of(m).is_some_and(|p| p.is_file())
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().tls_config(tls).https_only(true).max_redirects(5).timeout_global(Some(Duration::from_secs(300))).http_status_as_error(false).user_agent("Glint").build().new_agent()
}

/// Downloads a model into the models folder, checking its fingerprint before keeping it.
/// `on` is told bytes done and the total.
pub fn download(m: &Model, cancel: &AtomicBool, mut on: impl FnMut(u64, u64)) -> Result<(), String> {
    let dest = path_of(m).ok_or("Glint's data folder is not set up")?;
    std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut resp = agent().get(m.url).call().map_err(|e| format!("Could not reach the download: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("The download failed ({})", resp.status()));
    }
    let total = resp.body().content_length().unwrap_or(m.size);
    // A model is a few megabytes; refuse anything wildly bigger than promised.
    if total > m.size.saturating_mul(2).max(1 << 20) {
        return Err("The download is much bigger than expected, so it was stopped".into());
    }
    let tmp = dest.with_extension("part");
    let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut reader = resp.body_mut().as_reader();
    let (mut buf, mut done) = (vec![0u8; 64 * 1024], 0u64);
    let result = (|| loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Stopped".to_string());
        }
        let n = reader.read(&mut buf).map_err(|e| format!("The download was interrupted: {e}"))?;
        if n == 0 {
            return Ok(());
        }
        done += n as u64;
        if done > m.size.saturating_mul(2).max(1 << 20) {
            return Err("The download is much bigger than expected, so it was stopped".to_string());
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        on(done, total);
    })();
    drop(file);
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    keep_if_genuine(&tmp, &dest, &got, m.sha256)
}

/// Moves a finished download into place, only when its fingerprint is the expected one.
fn keep_if_genuine(tmp: &Path, dest: &Path, got: &str, expected: &str) -> Result<(), String> {
    if got != expected {
        let _ = std::fs::remove_file(tmp);
        return Err("The downloaded file is not the one Glint expected, so it was not kept".into());
    }
    std::fs::rename(tmp, dest).map_err(|e| e.to_string())
}

/// Removes a downloaded model.
pub fn remove(m: &Model) {
    if let Some(p) = path_of(m) {
        let _ = std::fs::remove_file(p);
    }
}

// ---- running a model -----------------------------------------------------------------------------

pub(crate) type Runner = Arc<TypedRunnableModel>;

static RUNNERS: Mutex<Vec<(&'static str, Runner)>> = Mutex::new(Vec::new());

pub(crate) fn load(m: &Model, side: usize) -> Option<Runner> {
    if let Some((_, r)) = RUNNERS.lock().ok()?.iter().find(|(id, _)| *id == m.id) {
        return Some(r.clone());
    }
    let path = path_of(m).filter(|p| p.is_file())?;
    let model = tract_onnx::onnx().with_ignore_value_info(true).with_ignore_output_shapes(true).model_for_path(path).ok()?.with_input_fact(0, f32::fact([1, 3, side, side]).into()).ok()?.into_optimized().ok()?.into_runnable().ok()?;
    let r: Runner = model;
    RUNNERS.lock().ok()?.push((m.id, r.clone()));
    Some(r)
}

const SIDE: usize = 320;

/// A cheap fingerprint of what a picture shows (a coarse, blurred look at it), so a tweak to
/// exposure does not run the network again but a different crop or photo does.
fn fingerprint(img: &RgbaImage) -> u64 {
    let tiny = imageops::resize(img, 12, 12, imageops::FilterType::Triangle);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ ((img.width() as u64) << 32 | img.height() as u64);
    for p in tiny.pixels() {
        for c in 0..3 {
            h ^= (p[c] >> 5) as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    }
    h
}

type Seen = Vec<(u64, Arc<Vec<f32>>)>;
static SEEN: Mutex<Seen> = Mutex::new(Vec::new());

/// How much each part of the picture looks like the main subject, 0 to 1, on a square grid of
/// `SIDE` by `SIDE`. None when the model is not downloaded or cannot run.
pub fn subject_map(img: &RgbaImage) -> Option<Arc<Vec<f32>>> {
    let key = fingerprint(img);
    if let Some((_, v)) = SEEN.lock().ok()?.iter().find(|(k, _)| *k == key) {
        return Some(v.clone());
    }
    let run = load(&SUBJECT, SUBJECT.side)?;
    let small = imageops::resize(img, SIDE as u32, SIDE as u32, imageops::FilterType::Triangle);
    // Scaled by the brightest value, then by the usual per-channel mean and spread.
    let top = small.pixels().flat_map(|p| [p[0], p[1], p[2]]).max().unwrap_or(255).max(1) as f32;
    let (mean, std) = ([0.485f32, 0.456, 0.406], [0.229f32, 0.224, 0.225]);
    let input: Tensor = tract_ndarray::Array4::from_shape_fn((1, 3, SIDE, SIDE), |(_, c, y, x)| (small.get_pixel(x as u32, y as u32)[c] as f32 / top - mean[c]) / std[c]).into();
    let out = run.run(tvec!(input.into())).ok()?;
    let view = out.first()?.to_plain_array_view::<f32>().ok()?;
    let flat: Vec<f32> = view.iter().copied().collect();
    if flat.len() < SIDE * SIDE {
        return None;
    }
    let flat = &flat[..SIDE * SIDE];
    let (lo, hi) = flat.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    let span = (hi - lo).max(1e-6);
    let v: Arc<Vec<f32>> = Arc::new(flat.iter().map(|x| (x - lo) / span).collect());
    let mut seen = SEEN.lock().ok()?;
    seen.push((key, v.clone()));
    if seen.len() > 6 {
        seen.remove(0);
    }
    Some(v)
}

pub fn side() -> usize {
    SIDE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_with_the_wrong_fingerprint_is_thrown_away() {
        let d = std::env::temp_dir().join(format!("glint-test-{}-ai", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (tmp, dest) = (d.join("m.part"), d.join("m.onnx"));
        std::fs::write(&tmp, b"something else").unwrap();
        assert!(keep_if_genuine(&tmp, &dest, "aaaa", "bbbb").is_err());
        assert!(!tmp.exists() && !dest.exists());
        std::fs::write(&tmp, b"right").unwrap();
        keep_if_genuine(&tmp, &dest, "cccc", "cccc").unwrap();
        assert!(dest.exists() && !tmp.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_fingerprint_survives_a_brightness_tweak_but_not_a_different_picture() {
        let flat = |c: [u8; 4]| RgbaImage::from_pixel(200, 120, image::Rgba(c));
        let (a, slightly_brighter, other) = (flat([70, 130, 200, 255]), flat([73, 133, 203, 255]), flat([220, 40, 30, 255]));
        assert_eq!(fingerprint(&a), fingerprint(&slightly_brighter));
        assert_ne!(fingerprint(&a), fingerprint(&other));
    }

    /// Runs only where the scene model has been downloaded (set GLINT_MODEL_DIR to its folder).
    #[test]
    fn with_the_scene_model_the_top_of_a_blue_sky_picture_is_sky_and_the_ground_is_not() {
        let Some(dir) = std::env::var_os("GLINT_MODEL_DIR") else { return };
        set_dir_for_this_thread(PathBuf::from(dir));
        if !installed(&SCENE) {
            return;
        }
        let outdoors = RgbaImage::from_fn(400, 300, |x, y| {
            if y < 150 { image::Rgba([(110 + y / 3) as u8, (170 + y / 4) as u8, 235, 255]) } else { image::Rgba([70 + (x % 9) as u8, 110 + (y % 7) as u8, 60, 255]) }
        });
        let s = scene(&outdoors).expect("the model runs");
        let (w, h) = (s.w, s.h);
        assert!(s.sky()[(h / 8) * w + w / 2] > 0.6, "top {}", s.sky()[(h / 8) * w + w / 2]);
        assert!(s.sky()[(h * 7 / 8) * w + w / 2] < 0.3, "bottom {}", s.sky()[(h * 7 / 8) * w + w / 2]);
    }

    /// Runs only where the subject model has been downloaded (set GLINT_MODEL_DIR to its folder).
    #[test]
    fn with_the_model_a_clear_subject_is_found() {
        let Some(dir) = std::env::var_os("GLINT_MODEL_DIR") else { return };
        set_dir_for_this_thread(PathBuf::from(dir));
        if !installed(&SUBJECT) {
            return;
        }
        // A bright disc on a plain dark background.
        let img = RgbaImage::from_fn(400, 300, |x, y| {
            let d = (((x as f32 - 200.0).powi(2) + (y as f32 - 150.0).powi(2)).sqrt()) as u32;
            if d < 80 { image::Rgba([230, 200, 60, 255]) } else { image::Rgba([30, 40, 70, 255]) }
        });
        let m = subject_map(&img).expect("the model runs");
        let s = side();
        assert_eq!(m.len(), s * s);
        assert!(m[(s / 2) * s + s / 2] > 0.6, "centre {}", m[(s / 2) * s + s / 2]);
        assert!(m[5 * s + 5] < 0.3, "corner {}", m[5 * s + 5]);
    }
}

/// What each part of a picture is, as the scene model sees it.
pub struct Scene {
    pub w: usize,
    pub h: usize,
    /// Chances per pixel for: other, sky, water, person (four planes, each `w * h`).
    pub p: Vec<f32>,
}

impl Scene {
    pub fn sky(&self) -> &[f32] {
        &self.p[self.w * self.h..2 * self.w * self.h]
    }
    pub fn person(&self) -> &[f32] {
        &self.p[3 * self.w * self.h..4 * self.w * self.h]
    }
}

static SEEN_SCENE: Mutex<Vec<(u64, Arc<Scene>)>> = Mutex::new(Vec::new());

/// Runs the scene model. None when it is not downloaded or cannot run.
pub fn scene(img: &RgbaImage) -> Option<Arc<Scene>> {
    let key = fingerprint(img);
    if let Some((_, v)) = SEEN_SCENE.lock().ok()?.iter().find(|(k, _)| *k == key) {
        return Some(v.clone());
    }
    let side = SCENE.side;
    let run = load(&SCENE, side)?;
    let small = imageops::resize(img, side as u32, side as u32, imageops::FilterType::Triangle);
    let (mean, std) = ([0.485f32, 0.456, 0.406], [0.229f32, 0.224, 0.225]);
    let input: Tensor = tract_ndarray::Array4::from_shape_fn((1, 3, side, side), |(_, c, y, x)| (small.get_pixel(x as u32, y as u32)[c] as f32 / 255.0 - mean[c]) / std[c]).into();
    let out = run.run(tvec!(input.into())).ok()?;
    let view = out.first()?.to_plain_array_view::<f32>().ok()?;
    let shape = view.shape().to_vec();
    if shape.len() != 4 || shape[1] != 4 {
        return None;
    }
    let (h, w) = (shape[2], shape[3]);
    let mut p = vec![0f32; 4 * w * h];
    for y in 0..h {
        for x in 0..w {
            let l: [f32; 4] = std::array::from_fn(|c| view[[0, c, y, x]]);
            let m = l.iter().cloned().fold(f32::MIN, f32::max);
            let e: [f32; 4] = std::array::from_fn(|c| (l[c] - m).exp());
            let sum: f32 = e.iter().sum();
            for c in 0..4 {
                p[c * w * h + y * w + x] = e[c] / sum;
            }
        }
    }
    let v = Arc::new(Scene { w, h, p });
    let mut seen = SEEN_SCENE.lock().ok()?;
    seen.push((key, v.clone()));
    if seen.len() > 4 {
        seen.remove(0);
    }
    Some(v)
}
