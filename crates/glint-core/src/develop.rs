//! The edit stack and the picture pipeline. An [`Edit`] is a small list of settings kept per
//! photo; [`render`] applies it to a picture without touching the original.
//!
//! Order: turn/flip → straighten and crop → white balance and exposure (linear light) →
//! tone → color (saturation, vibrance, HSL, black & white) → vignette → noise reduction →
//! sharpening. Spot removal runs right after the crop and local (masked) adjustments last.

use std::sync::OnceLock;

use image::{Rgba, RgbaImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::local::{self, Local, Spot};

pub const HSL_BANDS: [&str; 8] = ["Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta"];
const BAND_CENTERS: [f32; 8] = [0.0, 30.0, 60.0, 120.0, 180.0, 240.0, 275.0, 320.0];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edit {
    /// Stops, -5 to 5.
    pub exposure: f32,
    // The rest are -100 to 100 unless noted.
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
    pub temp: f32,
    pub tint: f32,
    pub vibrance: f32,
    pub saturation: f32,
    pub bw: bool,
    /// Color grading for shadows, midtones and highlights: hue (0 to 360), saturation (0 to 100),
    /// luminance (-100 to 100).
    pub grade: [[f32; 3]; 3],
    /// Moves the split between shadows and highlights, -100 to 100.
    pub grade_balance: f32,
    /// Per color band: hue, saturation, luminance.
    pub hsl: [[f32; 3]; 8],
    /// Local contrast, -100 (soft) to 100 (punchy).
    pub clarity: f32,
    /// Tone curve points (x, y from 0 to 1, sorted by x) for all channels, red, green, blue. The
    /// ends are fixed at the corners when not given. Empty means a straight line.
    pub curves: [Vec<[f32; 2]>; 4],
    /// 0 to 100
    pub sharpen: f32,
    /// 0 to 100: smooths grain in brightness while keeping edges and texture.
    pub noise: f32,
    /// 0 to 100: smooths blotches and speckles of color noise.
    pub noise_color: f32,
    pub vignette: f32,
    /// Crop as x, y, width, height, each 0 to 1 of the turned and straightened picture.
    pub crop: Option<[f32; 4]>,
    /// Degrees, -45 to 45; positive turns the picture clockwise.
    pub angle: f32,
    /// Perspective: pull converging verticals (-100 to 100) and horizontals straight.
    pub persp_v: f32,
    pub persp_h: f32,
    /// Lens fixes: distortion and color fringing (-100 to 100), and halo removal (0 to 100).
    pub lens_distortion: f32,
    pub lens_ca: f32,
    pub defringe: f32,
    /// Quarter turns clockwise, 0 to 3.
    pub rot90: u8,
    pub flip_h: bool,
    pub flip_v: bool,
    /// Masked adjustments (brush, gradients), applied after the global look.
    pub locals: Vec<Local>,
    /// Spot removal, applied before the look.
    pub spots: Vec<Spot>,
}

impl Default for Edit {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            temp: 0.0,
            tint: 0.0,
            vibrance: 0.0,
            saturation: 0.0,
            bw: false,
            grade: [[0.0; 3]; 3],
            grade_balance: 0.0,
            hsl: [[0.0; 3]; 8],
            clarity: 0.0,
            curves: Default::default(),
            sharpen: 0.0,
            noise: 0.0,
            noise_color: 0.0,
            vignette: 0.0,
            crop: None,
            angle: 0.0,
            persp_v: 0.0,
            persp_h: 0.0,
            lens_distortion: 0.0,
            lens_ca: 0.0,
            defringe: 0.0,
            rot90: 0,
            flip_h: false,
            flip_v: false,
            locals: Vec::new(),
            spots: Vec::new(),
        }
    }
}

/// Which groups of settings a paste brings along.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PasteParts {
    pub white_balance: bool,
    pub tone: bool,
    pub curve: bool,
    pub color: bool,
    pub mixer: bool,
    pub grading: bool,
    pub detail: bool,
    pub effects: bool,
    /// Crop, straighten, turn and flip.
    pub geometry: bool,
    /// Gradient and radial masks. A photo's own brush masks and spots always stay with it.
    pub masks: bool,
}

impl Default for PasteParts {
    fn default() -> Self {
        Self { white_balance: true, tone: true, curve: true, color: true, mixer: true, grading: true, detail: true, effects: true, geometry: false, masks: true }
    }
}

impl PasteParts {
    pub fn none() -> Self {
        Self { white_balance: false, tone: false, curve: false, color: false, mixer: false, grading: false, detail: false, effects: false, geometry: false, masks: false }
    }
    pub fn all() -> Self {
        Self { geometry: true, ..Default::default() }
    }
    pub fn any(&self) -> bool {
        *self != Self::none()
    }
}

impl Edit {
    /// This edit with the chosen groups of settings taken from `from`.
    pub fn paste_parts(&self, from: &Edit, p: &PasteParts) -> Edit {
        let mut e = self.clone();
        if p.white_balance {
            e.temp = from.temp;
            e.tint = from.tint;
        }
        if p.tone {
            e.exposure = from.exposure;
            e.contrast = from.contrast;
            e.highlights = from.highlights;
            e.shadows = from.shadows;
            e.whites = from.whites;
            e.blacks = from.blacks;
        }
        if p.curve {
            e.curves = from.curves.clone();
        }
        if p.color {
            e.vibrance = from.vibrance;
            e.saturation = from.saturation;
            e.bw = from.bw;
        }
        if p.mixer {
            e.hsl = from.hsl;
        }
        if p.grading {
            e.grade = from.grade;
            e.grade_balance = from.grade_balance;
        }
        if p.detail {
            e.clarity = from.clarity;
            e.sharpen = from.sharpen;
            e.noise = from.noise;
            e.noise_color = from.noise_color;
            e.defringe = from.defringe;
        }
        if p.effects {
            e.vignette = from.vignette;
        }
        if p.geometry {
            e.crop = from.crop;
            e.angle = from.angle;
            e.persp_v = from.persp_v;
            e.persp_h = from.persp_h;
            e.lens_distortion = from.lens_distortion;
            e.lens_ca = from.lens_ca;
            e.rot90 = from.rot90;
            e.flip_h = from.flip_h;
            e.flip_v = from.flip_v;
        }
        if p.masks {
            let mut locals: Vec<Local> = from.locals.iter().filter(|l| !l.is_photo_specific()).cloned().collect();
            locals.extend(self.locals.iter().filter(|l| l.is_photo_specific()).cloned());
            e.locals = locals;
        }
        e
    }

    /// A few words saying what differs between two edits, for the history list.
    pub fn describe_change(&self, to: &Edit) -> String {
        let nums: [(&str, f32, f32, usize); 24] = [
            ("Exposure", self.exposure, to.exposure, 2), ("Contrast", self.contrast, to.contrast, 0), ("Highlights", self.highlights, to.highlights, 0),
            ("Shadows", self.shadows, to.shadows, 0), ("Whites", self.whites, to.whites, 0), ("Blacks", self.blacks, to.blacks, 0),
            ("Temperature", self.temp, to.temp, 0), ("Tint", self.tint, to.tint, 0), ("Vibrance", self.vibrance, to.vibrance, 0),
            ("Saturation", self.saturation, to.saturation, 0), ("Clarity", self.clarity, to.clarity, 0), ("Sharpening", self.sharpen, to.sharpen, 0),
            ("Noise reduction", self.noise, to.noise, 0), ("Color noise", self.noise_color, to.noise_color, 0), ("Vignette", self.vignette, to.vignette, 0), ("Straighten", self.angle, to.angle, 1), ("Vertical perspective", self.persp_v, to.persp_v, 0), ("Horizontal perspective", self.persp_h, to.persp_h, 0), ("Distortion", self.lens_distortion, to.lens_distortion, 0), ("Color fringing", self.lens_ca, to.lens_ca, 0), ("Defringe", self.defringe, to.defringe, 0),
            ("Balance", self.grade_balance, to.grade_balance, 0), ("", 0.0, 0.0, 0), ("", 0.0, 0.0, 0),
        ];
        let mut parts: Vec<String> = nums.iter().filter(|n| !n.0.is_empty() && n.1 != n.2).map(|n| format!("{} {:+.*}", n.0, n.3, n.2)).collect();
        if self.bw != to.bw {
            parts.push(if to.bw { "Black and white".into() } else { "Color".into() });
        }
        if self.hsl != to.hsl {
            parts.push("Color mixer".into());
        }
        if self.grade != to.grade {
            parts.push("Color grading".into());
        }
        if self.curves != to.curves {
            parts.push("Tone curve".into());
        }
        if self.crop != to.crop || self.rot90 != to.rot90 || self.flip_h != to.flip_h || self.flip_v != to.flip_v {
            parts.push("Crop and turn".into());
        }
        if self.locals != to.locals {
            parts.push("Local edits".into());
        }
        if self.spots != to.spots {
            parts.push("Spot removal".into());
        }
        match parts.len() {
            0 => "No change".into(),
            1 | 2 => parts.join(", "),
            n => format!("{}, {} and {} more", parts[0], parts[1], n - 2),
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Edit::default()
    }

    pub fn has_geometry(&self) -> bool {
        self.crop.is_some() || self.angle != 0.0 || self.persp_v != 0.0 || self.persp_h != 0.0 || self.lens_distortion != 0.0 || self.lens_ca != 0.0 || self.rot90 % 4 != 0 || self.flip_h || self.flip_v
    }

    /// Copies this edit's look but takes the turn, straighten and crop from `geometry`.
    ///
    /// Things tied to one picture's contents stay with that picture: its spots and brush masks are
    /// kept, and the copied edit's are left behind. Gradients are copied.
    pub fn with_geometry_of(&self, geometry: &Edit) -> Edit {
        let mut locals: Vec<Local> = self.locals.iter().filter(|l| !l.is_photo_specific()).cloned().collect();
        locals.extend(geometry.locals.iter().filter(|l| l.is_photo_specific()).cloned());
        Edit {
            crop: geometry.crop,
            angle: geometry.angle,
            persp_v: geometry.persp_v,
            persp_h: geometry.persp_h,
            lens_distortion: geometry.lens_distortion,
            lens_ca: geometry.lens_ca,
            rot90: geometry.rot90,
            flip_h: geometry.flip_h,
            flip_v: geometry.flip_v,
            locals,
            spots: geometry.spots.clone(),
            ..self.clone()
        }
    }

    /// Only the turn, straighten and crop (what "before" shows).
    pub fn geometry_only(&self) -> Edit {
        Edit { crop: self.crop, angle: self.angle, persp_v: self.persp_v, persp_h: self.persp_h, lens_distortion: self.lens_distortion, lens_ca: self.lens_ca, rot90: self.rot90, flip_h: self.flip_h, flip_v: self.flip_v, ..Edit::default() }
    }

    /// A short stamp of the settings, used to name cached thumbnails. 0 for "no edit".
    pub fn stamp(&self) -> u32 {
        if self.is_default() {
            return 0;
        }
        let json = serde_json::to_string(self).unwrap_or_default();
        let mut h: u32 = 0x811c9dc5;
        for b in json.bytes() {
            h = (h ^ b as u32).wrapping_mul(0x01000193);
        }
        h.max(1)
    }
}

pub struct Preset {
    pub name: &'static str,
    pub edit: fn() -> Edit,
}

pub fn builtin_presets() -> Vec<Preset> {
    vec![
        Preset { name: "Punchy", edit: || Edit { contrast: 28.0, vibrance: 30.0, saturation: 8.0, highlights: -20.0, shadows: 18.0, sharpen: 25.0, ..Default::default() } },
        Preset { name: "Soft matte", edit: || Edit { contrast: -18.0, blacks: 38.0, highlights: -12.0, saturation: -10.0, temp: 6.0, ..Default::default() } },
        Preset { name: "Warm glow", edit: || Edit { temp: 28.0, tint: 6.0, exposure: 0.15, highlights: -25.0, shadows: 20.0, vibrance: 20.0, vignette: -18.0, ..Default::default() } },
        Preset { name: "Cool fade", edit: || Edit { temp: -24.0, tint: -4.0, contrast: -10.0, blacks: 25.0, saturation: -14.0, ..Default::default() } },
        Preset { name: "Golden hour", edit: || Edit { temp: 20.0, exposure: 0.1, highlights: -30.0, shadows: 18.0, vibrance: 25.0, grade: [[210.0, 10.0, 0.0], [0.0, 0.0, 0.0], [40.0, 28.0, 0.0]], vignette: -14.0, ..Default::default() } },
        Preset { name: "Airy", edit: || Edit { exposure: 0.35, contrast: -12.0, shadows: 35.0, whites: 15.0, blacks: 18.0, vibrance: 12.0, saturation: -6.0, ..Default::default() } },
        Preset { name: "Film", edit: || Edit { contrast: 12.0, blacks: 20.0, highlights: -15.0, saturation: -8.0, grade: [[200.0, 14.0, 0.0], [0.0, 0.0, 0.0], [45.0, 16.0, 0.0]], vignette: -12.0, ..Default::default() } },
        Preset { name: "Black & white", edit: || Edit { bw: true, contrast: 22.0, highlights: -15.0, shadows: 12.0, sharpen: 20.0, ..Default::default() } },
        Preset { name: "Deep mono", edit: || Edit { bw: true, contrast: 45.0, blacks: -25.0, whites: 15.0, vignette: -30.0, ..Default::default() } },
    ]
}

// ---- color math --------------------------------------------------------------------------------

fn to_linear_lut() -> &'static [f32; 256] {
    static L: OnceLock<[f32; 256]> = OnceLock::new();
    L.get_or_init(|| {
        let mut t = [0.0; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let c = i as f32 / 255.0;
            *v = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        }
        t
    })
}

const ENC_N: usize = 4096;

fn encode_lut() -> &'static [f32; ENC_N + 1] {
    static L: OnceLock<[f32; ENC_N + 1]> = OnceLock::new();
    L.get_or_init(|| {
        let mut t = [0.0; ENC_N + 1];
        for (i, v) in t.iter_mut().enumerate() {
            let c = i as f32 / ENC_N as f32;
            *v = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        }
        t
    })
}

#[inline]
fn encode(lut: &[f32; ENC_N + 1], v: f32) -> f32 {
    let x = v.clamp(0.0, 1.0) * ENC_N as f32;
    let i = x as usize;
    if i >= ENC_N {
        return lut[ENC_N];
    }
    lut[i] + (lut[i + 1] - lut[i]) * (x - i as f32)
}

#[inline]
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let h = if d <= 1e-6 {
        0.0
    } else if mx == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if mx <= 1e-6 { 0.0 } else { d / mx }, mx)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

fn band_weights(h: f32) -> [f32; 8] {
    let mut w = [0.0; 8];
    for (i, c) in BAND_CENTERS.iter().enumerate() {
        let mut d = (h - c).abs();
        if d > 180.0 {
            d = 360.0 - d;
        }
        w[i] = (1.0 - d / 48.0).max(0.0);
    }
    w
}

/// Settings turned into numbers the per-pixel loop can use directly.
struct Plan {
    mult: [f32; 3],
    tone: bool,
    contrast: f32,
    hi: f32,
    sh: f32,
    wh: f32,
    bl: f32,
    sat: f32,
    vib: f32,
    bw: bool,
    hsl: Option<[[f32; 3]; 8]>,
    vig: f32,
    /// Tone curves as 256-entry tables: all, red, green, blue. None when all are straight.
    curves: Option<Box<[[f32; 256]; 4]>>,
    /// Per range: red, green, blue shifts and brightness shift. None when no grading is set.
    grade: Option<[[f32; 4]; 3]>,
    bal: f32,
}

impl Plan {
    fn new(e: &Edit) -> Self {
        let ev = 2f32.powf(e.exposure);
        let t = e.temp / 100.0;
        let ti = e.tint / 100.0;
        let mult = [ev * 2f32.powf(0.55 * t + 0.08 * ti), ev * 2f32.powf(-0.35 * ti), ev * 2f32.powf(-0.55 * t + 0.08 * ti)];
        let hsl_on = e.hsl.iter().any(|b| b.iter().any(|v| *v != 0.0));
        Self {
            mult,
            tone: e.contrast != 0.0 || e.highlights != 0.0 || e.shadows != 0.0 || e.whites != 0.0 || e.blacks != 0.0,
            contrast: e.contrast / 100.0,
            hi: e.highlights / 100.0,
            sh: e.shadows / 100.0,
            wh: e.whites / 100.0,
            bl: e.blacks / 100.0,
            sat: e.saturation / 100.0,
            vib: e.vibrance / 100.0,
            bw: e.bw,
            hsl: hsl_on.then_some(e.hsl),
            vig: e.vignette / 100.0,
            grade: e.grade.iter().any(|g| g[1] != 0.0 || g[2] != 0.0).then(|| {
                let mut out = [[0.0; 4]; 3];
                for (o, g) in out.iter_mut().zip(&e.grade) {
                    let (r, gr, b) = hsv_to_rgb(g[0], 1.0, 1.0);
                    let m = (r + gr + b) / 3.0;
                    let k = g[1] / 100.0 * 0.4;
                    *o = [(r - m) * k, (gr - m) * k, (b - m) * k, g[2] / 100.0 * 0.22];
                }
                out
            }),
            bal: e.grade_balance / 100.0 * 0.25,
            curves: e.curves.iter().any(|c| !c.is_empty()).then(|| Box::new([curve_lut(&e.curves[0]), curve_lut(&e.curves[1]), curve_lut(&e.curves[2]), curve_lut(&e.curves[3])])),
        }
    }

    fn tone_curve(&self, p: f32) -> f32 {
        let mut v = p;
        v += self.sh * 0.45 * (1.0 - smooth(0.0, 0.6, p)) * smooth(0.0, 0.15, p).max(0.35);
        v += self.hi * 0.45 * smooth(0.4, 1.0, p);
        v += self.wh * 0.28 * smooth(0.7, 1.0, p);
        v += self.bl * 0.28 * (1.0 - smooth(0.0, 0.3, p));
        let k = self.contrast;
        if k > 0.0 {
            v += k * (smooth(0.0, 1.0, v.clamp(0.0, 1.0)) - v);
        } else if k < 0.0 {
            v += -k * ((0.5 + (v - 0.5) * 0.45) - v);
        }
        v
    }
}

/// A smooth curve through the points (monotone, so it never overshoots), as a 256-entry table.
/// The corners (0,0) and (1,1) are used when the points do not start or end there.
pub fn curve_lut(points: &[[f32; 2]]) -> [f32; 256] {
    let mut pts: Vec<[f32; 2]> = points.iter().map(|p| [p[0].clamp(0.0, 1.0), p[1].clamp(0.0, 1.0)]).collect();
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-4);
    if pts.first().is_none_or(|p| p[0] > 1e-4) {
        pts.insert(0, [0.0, 0.0]);
    }
    if pts.last().is_none_or(|p| p[0] < 1.0 - 1e-4) {
        pts.push([1.0, 1.0]);
    }
    let n = pts.len();
    let h: Vec<f32> = (0..n - 1).map(|i| pts[i + 1][0] - pts[i][0]).collect();
    let d: Vec<f32> = (0..n - 1).map(|i| (pts[i + 1][1] - pts[i][1]) / h[i]).collect();
    // Fritsch-Carlson tangents.
    let mut m = vec![0f32; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        m[i] = if d[i - 1] * d[i] <= 0.0 { 0.0 } else { (d[i - 1] + d[i]) / 2.0 };
    }
    for i in 0..n - 1 {
        if d[i].abs() < 1e-9 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let (a, b) = (m[i] / d[i], m[i + 1] / d[i]);
            let r = a * a + b * b;
            if r > 9.0 {
                let t = 3.0 / r.sqrt();
                m[i] = t * a * d[i];
                m[i + 1] = t * b * d[i];
            }
        }
    }
    let mut out = [0f32; 256];
    let mut seg = 0;
    for (i, o) in out.iter_mut().enumerate() {
        let x = i as f32 / 255.0;
        while seg < n - 2 && x > pts[seg + 1][0] {
            seg += 1;
        }
        let t = ((x - pts[seg][0]) / h[seg]).clamp(0.0, 1.0);
        let (t2, t3) = (t * t, t * t * t);
        *o = ((2.0 * t3 - 3.0 * t2 + 1.0) * pts[seg][1] + (t3 - 2.0 * t2 + t) * h[seg] * m[seg] + (-2.0 * t3 + 3.0 * t2) * pts[seg + 1][1] + (t3 - t2) * h[seg] * m[seg + 1]).clamp(0.0, 1.0);
    }
    out
}

#[inline]
fn lut_at(t: &[f32; 256], v: f32) -> f32 {
    let x = v.clamp(0.0, 1.0) * 255.0;
    let i = (x as usize).min(254);
    t[i] + (t[i + 1] - t[i]) * (x - i as f32)
}

#[inline]
fn pixel(plan: &Plan, lin: &[f32; 256], enc: &[f32; ENC_N + 1], px: [u8; 3], vig_gain: f32) -> [u8; 3] {
    let mut c = [encode(enc, lin[px[0] as usize] * plan.mult[0]), encode(enc, lin[px[1] as usize] * plan.mult[1]), encode(enc, lin[px[2] as usize] * plan.mult[2])];
    if plan.tone {
        let p = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        let p2 = plan.tone_curve(p);
        if p < 0.03 {
            for v in &mut c {
                *v += p2 - p;
            }
        } else {
            let g = (p2 / p).clamp(0.0, 4.0);
            for v in &mut c {
                *v *= g;
            }
        }
        for v in &mut c {
            *v = v.clamp(0.0, 1.0);
        }
    }
    if let Some(t) = &plan.curves {
        for (k, v) in c.iter_mut().enumerate() {
            *v = lut_at(&t[k + 1], lut_at(&t[0], *v));
        }
    }
    if let Some(gr) = &plan.grade {
        let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        let ws = 1.0 - smooth(0.2 + plan.bal, 0.6 + plan.bal, l);
        let wh = smooth(0.4 + plan.bal, 0.8 + plan.bal, l);
        let w = [ws, (1.0 - ws - wh).max(0.0), wh];
        for k in 0..3 {
            for i in 0..3 {
                c[i] += w[k] * (gr[k][i] + gr[k][3]);
            }
        }
        for v in &mut c {
            *v = v.clamp(0.0, 1.0);
        }
    }
    if plan.bw {
        let mut g = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        if let Some(h) = &plan.hsl {
            let (hue, s, _) = rgb_to_hsv(c[0], c[1], c[2]);
            let w = band_weights(hue);
            let mix: f32 = (0..8).map(|i| w[i] * h[i][2] / 100.0).sum();
            g = (g * (1.0 + 0.8 * mix * s.max(0.2))).clamp(0.0, 1.0);
        }
        c = [g, g, g];
    } else if plan.sat != 0.0 || plan.vib != 0.0 || plan.hsl.is_some() {
        let (mut h, mut s, mut v) = rgb_to_hsv(c[0], c[1], c[2]);
        if let Some(hs) = &plan.hsl {
            let w = band_weights(h);
            let (mut dh, mut ds, mut dl) = (0.0, 0.0, 0.0);
            for i in 0..8 {
                dh += w[i] * hs[i][0] / 100.0 * 30.0;
                ds += w[i] * hs[i][1] / 100.0;
                dl += w[i] * hs[i][2] / 100.0;
            }
            h += dh;
            s = (s * (1.0 + ds)).clamp(0.0, 1.0);
            v = (v * (1.0 + 0.5 * dl * s.max(0.15))).clamp(0.0, 1.0);
        }
        s = (s * (1.0 + plan.sat) * (1.0 + plan.vib * (1.0 - s))).clamp(0.0, 1.0);
        let (r, g, b) = hsv_to_rgb(h, s, v);
        c = [r, g, b];
    }
    if vig_gain != 1.0 {
        for v in &mut c {
            *v *= vig_gain;
        }
    }
    [(c[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8, (c[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8, (c[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8]
}

/// Temperature and tint (-200 to 200) that make the picture's average color neutral. Looks at
/// the mid-brightness, not very colorful pixels, so a big blue sky or a clipped window does not
/// fool it.
pub fn auto_white_balance(img: &RgbaImage) -> (f32, f32) {
    let lin = to_linear_lut();
    let step = (img.width() as usize * img.height() as usize / 40_000).max(1);
    // First pass: pixels that are close to grey, not too dark and not blown out. Sky, foliage and
    // painted walls are colorful on their own and must not be taken for a color cast.
    let mut cand: Vec<[f32; 3]> = Vec::new();
    let mut total = 0usize;
    for p in img.as_raw().chunks_exact(4).step_by(step) {
        total += 1;
        let (hr, hg, hb) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        let l = 0.299 * hr + 0.587 * hg + 0.114 * hb;
        let (_, s, _) = rgb_to_hsv(hr, hg, hb);
        if !(0.12..0.92).contains(&l) || s > 0.30 || p[3] < 255 || p[0].max(p[1]).max(p[2]) >= 250 {
            continue;
        }
        cand.push([lin[p[0] as usize], lin[p[1] as usize], lin[p[2] as usize]]);
    }
    // Too little grey to judge: leave the picture as the camera saw it.
    if total == 0 || (cand.len() as f32) < total as f32 * 0.03 || cand.len() < 50 {
        return (0.0, 0.0);
    }
    // Second pass: keep what agrees with the typical tint of those pixels (the real cast), so a few
    // colorful objects do not pull it.
    let mean = |v: &[[f32; 3]]| {
        let n = v.len() as f64;
        let s = v.iter().fold([0f64; 3], |a, c| [a[0] + c[0] as f64, a[1] + c[1] as f64, a[2] + c[2] as f64]);
        [s[0] / n, s[1] / n, s[2] / n]
    };
    let m = mean(&cand);
    let (rg, bg) = (m[0] / m[1].max(1e-9), m[2] / m[1].max(1e-9));
    let kept: Vec<[f32; 3]> = cand.iter().copied().filter(|c| (c[0] / c[1].max(1e-9) / rg as f32 - 1.0).abs() < 0.18 && (c[2] / c[1].max(1e-9) / bg as f32 - 1.0).abs() < 0.18).collect();
    let m = if kept.len() >= 30 { mean(&kept) } else { m };
    let (r, g, b) = (m[0], m[1], m[2]);
    if r <= 0.0 || g <= 0.0 || b <= 0.0 {
        return (0.0, 0.0);
    }
    wb_from_linear(r, g, b)
}

/// The gains that bring red and blue to green, in stops, then the temp and tint that make them
/// (see Plan::new: red moves 0.55 t + 0.43 tint, blue -0.55 t + 0.43 tint).
/// How far the temperature and tint sliders go either way.
pub const WB_MAX: f32 = 200.0;

/// A rough color temperature in Kelvin for a temperature slider value, on the scale people know
/// (higher is warmer). Pictures carry no real temperature, so this is a guide around daylight.
pub fn kelvin_for(temp: f32) -> f32 {
    (5500.0 * 2f32.powf(0.9 * temp / 100.0) / 50.0).round() * 50.0
}

fn wb_from_linear(r: f64, g: f64, b: f64) -> (f32, f32) {
    let gr = (g / r).log2() as f32;
    let gb = (g / b).log2() as f32;
    let t = (gr - gb) / 1.1;
    let ti = (gr + gb) / 0.86;
    ((t * 100.0).clamp(-WB_MAX, WB_MAX).round(), (ti * 100.0).clamp(-WB_MAX, WB_MAX).round())
}

/// Temperature and tint that turn the spot at (x, y) (fractions of the picture) neutral grey, for
/// clicking something that should be white or grey. `img` must be the picture before any white
/// balance change.
pub fn white_balance_at(img: &RgbaImage, x: f32, y: f32) -> Option<(f32, f32)> {
    let lin = to_linear_lut();
    let (w, h) = img.dimensions();
    let (px, py) = (((x * w as f32) as i32).clamp(0, w as i32 - 1), ((y * h as f32) as i32).clamp(0, h as i32 - 1));
    let (mut r, mut g, mut b, mut n) = (0f64, 0f64, 0f64, 0f64);
    for dy in -3i32..=3 {
        for dx in -3i32..=3 {
            let p = img.get_pixel((px + dx).clamp(0, w as i32 - 1) as u32, (py + dy).clamp(0, h as i32 - 1) as u32).0;
            if p[3] == 0 {
                continue;
            }
            r += lin[p[0] as usize] as f64;
            g += lin[p[1] as usize] as f64;
            b += lin[p[2] as usize] as f64;
            n += 1.0;
        }
    }
    if n < 5.0 || r <= 1e-6 || g <= 1e-6 || b <= 1e-6 {
        return None;
    }
    // A spot that is blown out or nearly black says nothing about the light.
    let brightest = r.max(g).max(b) / n;
    if brightest > 0.90 || brightest < 0.004 {
        return None;
    }
    let (t0, ti0) = wb_from_linear(r, g, b);
    // The sliders are not perfectly linear in grey balance, so check the result on the spot's own
    // color and nudge it until it is neutral.
    let to8 = |v: f64| (v.powf(1.0 / 2.2).clamp(0.0, 1.0) * 255.0) as u8;
    let patch = RgbaImage::from_pixel(4, 4, Rgba([to8(r / n), to8(g / n), to8(b / n), 255]));
    let (mut t, mut ti) = (t0, ti0);
    for _ in 0..3 {
        let o = color(&patch, &Edit { temp: t, tint: ti, ..Edit::default() }).get_pixel(0, 0).0;
        let (lr, lg, lb) = (lin[o[0] as usize] as f64, lin[o[1] as usize] as f64, lin[o[2] as usize] as f64);
        if lr <= 1e-6 || lg <= 1e-6 || lb <= 1e-6 {
            break;
        }
        let (dt, dti) = wb_from_linear(lr, lg, lb);
        if dt.abs() < 1.0 && dti.abs() < 1.0 {
            break;
        }
        t = (t + dt).clamp(-WB_MAX, WB_MAX);
        ti = (ti + dti).clamp(-WB_MAX, WB_MAX);
    }
    Some((t, ti))
}

/// A reasonable starting point for the light: exposure, contrast, highlights, shadows, whites and
/// blacks worked out from the picture's own brightness spread. Not a finished look, just a clean
/// base to adjust.
pub fn auto_tone(img: &RgbaImage) -> [f32; 6] {
    let mut e = Edit::default();
    let step = (img.width() as usize * img.height() as usize / 40_000).max(1);
    let small = if step > 1 {
        let k = 1.0 / (step as f32).sqrt();
        image::imageops::resize(img, ((img.width() as f32 * k) as u32).max(1), ((img.height() as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle)
    } else {
        img.clone()
    };
    let spread = |o: &RgbaImage| -> (f32, f32, f32) {
        let mut l: Vec<f32> = o.as_raw().chunks_exact(4).filter(|p| p[3] > 0).map(|p| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0).collect();
        if l.is_empty() {
            return (0.45, 0.02, 0.98);
        }
        l.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let at = |q: f32| l[((l.len() - 1) as f32 * q) as usize];
        (at(0.5), at(0.01), at(0.99))
    };
    for _ in 0..4 {
        let (m, _, _) = spread(&color(&small, &e));
        let want = 0.42f32;
        if (m / want).ln().abs() < 0.04 {
            break;
        }
        e.exposure = (e.exposure + (want / m.max(0.01)).log2().clamp(-1.5, 1.5) * 0.9).clamp(-3.0, 3.0);
    }
    let (_, lo, hi) = spread(&color(&small, &e));
    if hi > 0.96 {
        e.highlights = -(((hi - 0.96) / 0.04) * 55.0).min(70.0);
    }
    if lo < 0.04 {
        e.shadows = (((0.04 - lo) / 0.04) * 45.0).min(60.0);
    }
    let (_, lo, hi) = spread(&color(&small, &e));
    if hi < 0.93 {
        e.whites = ((0.95 - hi) * 200.0).clamp(0.0, 30.0);
    }
    if lo > 0.05 {
        e.blacks = -((lo - 0.03) * 300.0).clamp(0.0, 25.0);
    }
    e.contrast = 8.0;
    [e.exposure, e.contrast, e.highlights, e.shadows, e.whites, e.blacks].map(|v| (v * 100.0).round() / 100.0)
}

/// How bright a picture looks: the middle brightness of its pixels, 0 (black) to 1 (white).
pub fn median_brightness(img: &RgbaImage) -> f32 {
    let step = (img.width() as usize * img.height() as usize / 40_000).max(1);
    let mut l: Vec<f32> = img.as_raw().chunks_exact(4).step_by(step).filter(|p| p[3] > 0).map(|p| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0).collect();
    if l.is_empty() {
        return 0.45;
    }
    l.sort_by(|a, b| a.total_cmp(b));
    l[l.len() / 2]
}

/// The exposure (in stops) that makes this picture, developed with `edit`, look as bright as
/// `want` (a `median_brightness`). Everything else in `edit` stays as it is.
pub fn exposure_to_match(base: &RgbaImage, edit: &Edit, want: f32) -> f32 {
    let small = small_copy(base);
    let mut e = edit.clone();
    for _ in 0..4 {
        let b = median_brightness(&render(&small, &e));
        if (b.max(0.01) / want.max(0.01)).ln().abs() < 0.03 {
            break;
        }
        e.exposure = (e.exposure + (want.max(0.01) / b.max(0.01)).log2().clamp(-2.0, 2.0) * 0.9).clamp(-4.0, 4.0);
    }
    (e.exposure * 100.0).round() / 100.0
}

// ---- geometry ----------------------------------------------------------------------------------

/// The largest crop with the picture's own shape that fits inside the picture after it is
/// straightened by `angle` degrees. x, y, width, height as fractions.
pub fn inscribed_crop(w: f32, h: f32, angle: f32) -> [f32; 4] {
    let a = angle.abs().to_radians();
    let ar = w / h;
    let s = (1.0 / (a.cos() + a.sin() / ar)).min(1.0 / (a.cos() + a.sin() * ar)).clamp(0.05, 1.0);
    [(1.0 - s) / 2.0, (1.0 - s) / 2.0, s, s]
}

/// Size of a picture after turning (quarter turns swap the sides).
pub fn turned_size(w: u32, h: u32, e: &Edit) -> (u32, u32) {
    if e.rot90 % 2 == 1 { (h, w) } else { (w, h) }
}

pub(crate) fn bilinear(img: &RgbaImage, x: f32, y: f32) -> Rgba<u8> {
    let (w, h) = img.dimensions();
    let x = x - 0.5;
    let y = y - 0.5;
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let at = |xx: i32, yy: i32| img.get_pixel(xx.clamp(0, w as i32 - 1) as u32, yy.clamp(0, h as i32 - 1) as u32).0;
    let (x0, y0) = (x0 as i32, y0 as i32);
    let (p00, p10, p01, p11) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
    let mut o = [0u8; 4];
    for i in 0..4 {
        let top = p00[i] as f32 * (1.0 - fx) + p10[i] as f32 * fx;
        let bot = p01[i] as f32 * (1.0 - fx) + p11[i] as f32 * fx;
        o[i] = (top * (1.0 - fy) + bot * fy + 0.5) as u8;
    }
    Rgba(o)
}

/// Turn, flip, straighten and (when `with_crop`) crop. Corners the straightened picture does not
/// cover are transparent.
pub fn geometry(src: &RgbaImage, e: &Edit, with_crop: bool) -> RgbaImage {
    let mut img = match e.rot90 % 4 {
        1 => image::imageops::rotate90(src),
        2 => image::imageops::rotate180(src),
        3 => image::imageops::rotate270(src),
        _ => src.clone(),
    };
    if e.flip_h {
        image::imageops::flip_horizontal_in_place(&mut img);
    }
    if e.flip_v {
        image::imageops::flip_vertical_in_place(&mut img);
    }
    if e.lens_distortion != 0.0 || e.lens_ca != 0.0 {
        img = crate::lens::apply(&img, e.lens_distortion, e.lens_ca);
    }
    if e.persp_v != 0.0 || e.persp_h != 0.0 {
        img = crate::persp::apply(&img, e.persp_v, e.persp_h);
    }
    let crop = if with_crop { e.crop } else { None };
    if e.angle == 0.0 && crop.is_none() {
        return img;
    }
    let (cw, ch) = (img.width() as f32, img.height() as f32);
    let [cx, cy, cwf, chf] = crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let (px, py, pw, ph) = (cx * cw, cy * ch, (cwf * cw).max(1.0), (chf * ch).max(1.0));
    let (ow, oh) = (pw.round().max(1.0) as u32, ph.round().max(1.0) as u32);
    let (sin, cos) = (-e.angle).to_radians().sin_cos();
    let straight = e.angle != 0.0;
    let mut out = RgbaImage::new(ow, oh);
    out.par_chunks_mut(ow as usize * 4).enumerate().for_each(|(oy, row)| {
        for ox in 0..ow as usize {
            let x = px + (ox as f32 + 0.5) * pw / ow as f32;
            let y = py + (oy as f32 + 0.5) * ph / oh as f32;
            let (sx, sy) = if straight {
                let (dx, dy) = (x - cw / 2.0, y - ch / 2.0);
                (cw / 2.0 + dx * cos - dy * sin, ch / 2.0 + dx * sin + dy * cos)
            } else {
                (x, y)
            };
            let o = if sx < 0.0 || sy < 0.0 || sx >= cw || sy >= ch { Rgba([0, 0, 0, 0]) } else { bilinear(&img, sx, sy) };
            row[ox * 4..ox * 4 + 4].copy_from_slice(&o.0);
        }
    });
    out
}

// ---- detail ------------------------------------------------------------------------------------

fn blur(img: &RgbaImage, radius: f32) -> RgbaImage {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let r = radius.ceil().max(1.0) as usize;
    let sigma = radius.max(0.3);
    let mut k: Vec<f32> = (0..=2 * r as i32).map(|i| (-((i - r as i32) * (i - r as i32)) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f32 = k.iter().sum();
    k.iter_mut().for_each(|v| *v /= sum);
    let src = img.as_raw();
    // Horizontal pass into floats, one padded row at a time.
    let mut tmp = vec![0f32; w * h * 3];
    tmp.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
        let mut pad = vec![0f32; (w + 2 * r) * 3];
        for x in 0..w + 2 * r {
            let sx = x.saturating_sub(r).min(w - 1);
            let i = (y * w + sx) * 4;
            pad[x * 3] = src[i] as f32;
            pad[x * 3 + 1] = src[i + 1] as f32;
            pad[x * 3 + 2] = src[i + 2] as f32;
        }
        for (x, out) in row.chunks_exact_mut(3).enumerate() {
            let win = &pad[x * 3..(x + 2 * r + 1) * 3];
            let (mut a0, mut a1, mut a2) = (0f32, 0f32, 0f32);
            for (kv, px) in k.iter().zip(win.chunks_exact(3)) {
                a0 += px[0] * kv;
                a1 += px[1] * kv;
                a2 += px[2] * kv;
            }
            out[0] = a0;
            out[1] = a1;
            out[2] = a2;
        }
    });
    // Vertical pass: add whole weighted rows, which the compiler can vectorize.
    let mut out = RgbaImage::new(w as u32, h as u32);
    out.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        let mut acc = vec![0f32; w * 3];
        for (j, kv) in k.iter().enumerate() {
            let yy = (y + j).saturating_sub(r).min(h - 1);
            for (a, t) in acc.iter_mut().zip(&tmp[yy * w * 3..(yy + 1) * w * 3]) {
                *a += t * kv;
            }
        }
        for x in 0..w {
            row[x * 4] = (acc[x * 3] + 0.5) as u8;
            row[x * 4 + 1] = (acc[x * 3 + 1] + 0.5) as u8;
            row[x * 4 + 2] = (acc[x * 3 + 2] + 0.5) as u8;
            row[x * 4 + 3] = src[(y * w + x) * 4 + 3];
        }
    });
    out
}

/// Local contrast: the difference between each pixel and its wide surroundings is boosted (or
/// reduced), mostly in the midtones. The surroundings come from a small copy, so it stays quick.
fn clarity(img: &mut RgbaImage, amount: f32) {
    let (w, h) = (img.width(), img.height());
    let long = w.max(h);
    let f = ((long as f32 / 1000.0).round() as u32).max(1);
    let (sw, sh) = ((w / f).max(1), (h / f).max(1));
    let small = image::imageops::resize(img, sw, sh, image::imageops::FilterType::Triangle);
    let radius = (long as f32 / f as f32 * 0.02).max(2.0);
    let soft = blur(&small, radius);
    let k = amount / 100.0 * 1.0;
    let (fx, fy) = (sw as f32 / w as f32, sh as f32 / h as f32);
    let wu = w as usize;
    img.par_chunks_mut(wu * 4).enumerate().for_each(|(y, row)| {
        let sy = (y as f32 + 0.5) * fy - 0.5;
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let q = bilinear(&soft, (x as f32 + 0.5) * fx - 0.5, sy).0;
            let l = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0;
            let lb = (0.299 * q[0] as f32 + 0.587 * q[1] as f32 + 0.114 * q[2] as f32) / 255.0;
            let mid = 1.0 - (2.0 * l - 1.0).powi(2) * 0.7;
            let d = (l - lb) * k * mid * 255.0;
            for v in &mut p[..3] {
                *v = (*v as f32 + d).clamp(0.0, 255.0) as u8;
            }
        }
    });
}

fn long_edge_scale(img: &RgbaImage) -> f32 {
    (img.width().max(img.height()) as f32 / 1800.0).clamp(0.4, 4.0)
}

/// Smooths grain in brightness with a non-local average: each pixel is replaced by a mix of
/// nearby pixels whose surroundings look like its own, so edges and texture stay while flat
/// grainy areas calm down. Only brightness changes; colors are left to `denoise_color`.
fn denoise(img: &mut RgbaImage, amount: f32) {
    const PAD: usize = 4;
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return;
    }
    let search: i32 = if amount > 55.0 { 3 } else { 2 };
    let strength = (amount / 100.0 * 30.0).max(1.0);
    let inv_h2 = 1.0 / (strength * strength);
    // weight as a function of (patch difference / h^2), in 1/16 steps up to 8.
    let lut: Vec<f32> = (0..=128).map(|i| (-(i as f32) / 16.0).exp()).collect();
    let pw = w + 2 * PAD;
    let mut y = vec![0f32; pw * (h + 2 * PAD)];
    let raw = img.as_raw();
    for py in 0..h + 2 * PAD {
        let sy = py.saturating_sub(PAD).min(h - 1);
        for px in 0..pw {
            let sx = px.saturating_sub(PAD).min(w - 1);
            let i = (sy * w + sx) * 4;
            y[py * pw + px] = 0.299 * raw[i] as f32 + 0.587 * raw[i + 1] as f32 + 0.114 * raw[i + 2] as f32;
        }
    }
    let deltas: Vec<f32> = (0..h)
        .into_par_iter()
        .flat_map_iter(|row| {
            let y = &y;
            let lut = &lut;
            (0..w).map(move |x| {
                let (cx, cy) = (x + PAD, row + PAD);
                let mut centre = [0f32; 9];
                for (k, c) in centre.iter_mut().enumerate() {
                    *c = y[(cy + k / 3 - 1) * pw + cx + k % 3 - 1];
                }
                let (mut sum, mut wsum, mut wmax) = (0f32, 0f32, 0f32);
                for dy in -search..=search {
                    for dx in -search..=search {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let (nx, ny) = ((cx as i32 + dx) as usize, (cy as i32 + dy) as usize);
                        let mut d2 = 0f32;
                        for (k, c) in centre.iter().enumerate() {
                            let v = y[(ny + k / 3 - 1) * pw + nx + k % 3 - 1];
                            d2 += (c - v) * (c - v);
                        }
                        let bin = (d2 / 9.0 * inv_h2 * 16.0) as usize;
                        let wgt = if bin >= lut.len() { 0.0 } else { lut[bin] };
                        sum += wgt * y[ny * pw + nx];
                        wsum += wgt;
                        wmax = wmax.max(wgt);
                    }
                }
                // The pixel itself counts as much as its best match.
                let wc = wmax.max(0.05);
                let own = y[cy * pw + cx];
                ((sum + wc * own) / (wsum + wc)) - own
            })
        })
        .collect();
    img.par_chunks_mut(4).zip(deltas.par_iter()).for_each(|(p, d)| {
        for v in &mut p[..3] {
            *v = (*v as f32 + d).clamp(0.0, 255.0) as u8;
        }
    });
}

/// Smooths blotches and speckles of color noise: the color of each pixel is blended toward the
/// color of its neighbourhood, except at real edges, where the color change is kept.
fn denoise_color(img: &mut RgbaImage, amount: f32) {
    let b = blur(img, (1.5 * long_edge_scale(img)).max(1.5) + amount / 100.0 * 5.0);
    let a = (amount / 100.0).clamp(0.0, 1.0);
    img.par_chunks_mut(4).zip(b.as_raw().par_chunks(4)).for_each(|(p, q)| {
        let luma = |c: &[u8]| 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32;
        let (yp, yq) = (luma(p), luma(q));
        let mut dc = 0f32;
        for i in 0..3 {
            dc += ((p[i] as f32 - yp) - (q[i] as f32 - yq)).abs();
        }
        let guard = (1.0 - smooth(70.0, 170.0, dc)) * (1.0 - smooth(30.0, 90.0, (yp - yq).abs()));
        let w = a * guard;
        for i in 0..3 {
            let chroma = (p[i] as f32 - yp) * (1.0 - w) + (q[i] as f32 - yq) * w;
            p[i] = (yp + chroma).clamp(0.0, 255.0) as u8;
        }
    });
}

pub(crate) fn sharpen(img: &mut RgbaImage, amount: f32) {
    let b = blur(img, (1.0 * long_edge_scale(img)).clamp(0.7, 3.5));
    let k = amount / 100.0 * 1.6;
    img.par_chunks_mut(4).zip(b.as_raw().par_chunks(4)).for_each(|(p, q)| {
        let d = (p[0] as f32 - q[0] as f32).abs() + (p[1] as f32 - q[1] as f32).abs() + (p[2] as f32 - q[2] as f32).abs();
        let gate = smooth(2.0, 14.0, d / 3.0);
        for i in 0..3 {
            let v = p[i] as f32 + (p[i] as f32 - q[i] as f32) * k * gate;
            p[i] = v.clamp(0.0, 255.0) as u8;
        }
    });
}

// ---- the pipeline ------------------------------------------------------------------------------

/// Colors, vignette and detail on a picture that is already turned and cropped.
pub fn color(src: &RgbaImage, e: &Edit) -> RgbaImage {
    let plan = Plan::new(e);
    let (w, h) = (src.width() as usize, src.height() as usize);
    let lin = to_linear_lut();
    let enc = encode_lut();
    let mut out = RgbaImage::new(w as u32, h as u32);
    let vig_lut: Vec<f32> = (0..256).map(|i| 2f32.powf(plan.vig * 1.6 * smooth(0.3, 1.0, i as f32 / 255.0))).collect();
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let norm = (cx * cx + cy * cy).sqrt().max(1.0);
    out.par_chunks_mut(w * 4).zip(src.as_raw().par_chunks(w * 4)).enumerate().for_each(|(y, (orow, irow))| {
        for x in 0..w {
            let i = x * 4;
            let a = irow[i + 3];
            if a == 0 {
                continue;
            }
            let vg = if plan.vig != 0.0 {
                let d = (((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / norm).clamp(0.0, 1.0);
                vig_lut[(d * 255.0) as usize]
            } else {
                1.0
            };
            let px = pixel(&plan, lin, enc, [irow[i], irow[i + 1], irow[i + 2]], vg);
            orow[i..i + 4].copy_from_slice(&[px[0], px[1], px[2], a]);
        }
    });
    if e.defringe > 0.0 {
        crate::lens::defringe(&mut out, e.defringe);
    }
    if e.noise_color > 0.0 {
        denoise_color(&mut out, e.noise_color);
    }
    if e.noise > 0.0 {
        denoise(&mut out, e.noise);
    }
    if e.clarity != 0.0 {
        clarity(&mut out, e.clarity);
    }
    if e.sharpen > 0.0 {
        sharpen(&mut out, e.sharpen);
    }
    out
}

/// One pixel of a picture at a fractional position, smoothly blended.
pub fn sample(img: &RgbaImage, x: f32, y: f32) -> [u8; 4] {
    bilinear(img, x, y).0
}

/// Everything: turn, straighten, crop, spot removal, the look, then local adjustments.
pub fn render(src: &RgbaImage, e: &Edit) -> RgbaImage {
    render_with_pre(src, e, false).0
}

/// Like `render`, and also hands back a small copy of the picture as it was just before the local
/// masks were applied, which is what masks that find their own area look at.
pub fn render_with_pre(src: &RgbaImage, e: &Edit, want_pre: bool) -> (RgbaImage, Option<RgbaImage>) {
    if e.is_default() {
        return (src.clone(), want_pre.then(|| small_copy(src)));
    }
    let mut g = geometry(src, e, true);
    if !e.spots.is_empty() {
        local::apply_spots(&mut g, &e.spots);
    }
    let mut out = color(&g, e);
    let pre = (want_pre && !e.locals.is_empty()).then(|| small_copy(&out));
    if !e.locals.is_empty() {
        local::apply_locals(&mut out, &e.locals);
    }
    (out, pre)
}

pub fn small_copy(img: &RgbaImage) -> RgbaImage {
    let long = img.width().max(img.height());
    if long <= 512 {
        return img.clone();
    }
    let k = 512.0 / long as f32;
    image::imageops::resize(img, ((img.width() as f32 * k).round() as u32).max(1), ((img.height() as f32 * k).round() as u32).max(1), image::imageops::FilterType::Triangle)
}

/// A starting look for a freshly developed RAW picture, which comes out dark and flat: brightens
/// toward a normal exposure and adds a little contrast. Worked out from the picture itself.
pub fn raw_baseline(img: &RgbaImage) -> Edit {
    let step = (img.width() as usize * img.height() as usize / 60_000).max(1);
    let mut lumas: Vec<f32> = img.as_raw().chunks(4).step_by(step).map(|p| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0).collect();
    if lumas.is_empty() {
        return Edit::default();
    }
    lumas.sort_by(|a, b| a.total_cmp(b));
    let median = lumas[lumas.len() / 2].max(0.02);
    // Raw pictures are already given a normal brightness when they are developed; this only
    // helps a picture that is still far too dark or too bright, and adds a little color.
    let by_median = if (0.28..0.7).contains(&median) { 0.0 } else { (0.45f32.powf(2.2) / median.powf(2.2)).log2() };
        Edit { exposure: by_median.clamp(-1.0, 1.8), vibrance: 10.0, ..Default::default() }
}

/// 64-bin histograms of red, green, blue and brightness.
pub fn histogram(img: &RgbaImage) -> [[u32; 64]; 4] {
    let mut hist = [[0u32; 64]; 4];
    let step = (img.width() as usize * img.height() as usize / 400_000).max(1);
    for p in img.as_raw().chunks(4).step_by(step) {
        if p[3] == 0 {
            continue;
        }
        let l = ((299 * p[0] as u32 + 587 * p[1] as u32 + 114 * p[2] as u32) / 1000) as usize;
        hist[0][p[0] as usize >> 2] += 1;
        hist[1][p[1] as usize >> 2] += 1;
        hist[2][p[2] as usize >> 2] += 1;
        hist[3][l.min(255) >> 2] += 1;
    }
    hist
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| Rgba([(x * 255 / w.max(1)) as u8, (y * 255 / h.max(1)) as u8, 120, 255]))
    }

    fn mean(img: &RgbaImage) -> f32 {
        img.as_raw().chunks(4).map(|p| (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0).sum::<f32>() / (img.width() * img.height()) as f32
    }

    #[test]
    fn untouched_edit_changes_nothing_even_through_the_color_pipeline() {
        let src = gradient(40, 30);
        assert_eq!(render(&src, &Edit::default()), src);
        let out = color(&src, &Edit::default());
        let worst = src.as_raw().iter().zip(out.as_raw()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
        assert!(worst <= 1, "round trip drifted by {worst}");
    }

    #[test]
    fn exposure_moves_brightness_the_right_way() {
        let src = gradient(40, 30);
        let base = mean(&src);
        assert!(mean(&render(&src, &Edit { exposure: 1.0, ..Default::default() })) > base + 15.0);
        assert!(mean(&render(&src, &Edit { exposure: -1.0, ..Default::default() })) < base - 15.0);
    }

    #[test]
    fn shadows_lift_darks_more_than_brights() {
        let dark = RgbaImage::from_pixel(8, 8, Rgba([30, 30, 30, 255]));
        let bright = RgbaImage::from_pixel(8, 8, Rgba([230, 230, 230, 255]));
        let e = Edit { shadows: 80.0, ..Default::default() };
        let d = render(&dark, &e).get_pixel(0, 0).0[0] as i32 - 30;
        let b = render(&bright, &e).get_pixel(0, 0).0[0] as i32 - 230;
        assert!(d > 12, "shadows barely moved darks: {d}");
        assert!(b.abs() < d / 2, "shadows changed brights too much: {b}");
    }

    #[test]
    fn black_and_white_removes_color_and_saturation_slider_works() {
        let src = RgbaImage::from_pixel(8, 8, Rgba([200, 80, 40, 255]));
        let g = render(&src, &Edit { bw: true, ..Default::default() });
        let p = g.get_pixel(1, 1).0;
        assert!(p[0] == p[1] && p[1] == p[2]);
        let flat = render(&src, &Edit { saturation: -100.0, ..Default::default() });
        let p = flat.get_pixel(1, 1).0;
        assert!((p[0] as i32 - p[2] as i32).abs() <= 2);
    }

    #[test]
    fn warm_temperature_pushes_red_over_blue() {
        let src = RgbaImage::from_pixel(8, 8, Rgba([128, 128, 128, 255]));
        let p = render(&src, &Edit { temp: 60.0, ..Default::default() }).get_pixel(0, 0).0;
        assert!(p[0] > p[2] + 20);
    }

    #[test]
    fn hsl_blue_band_only_touches_blues() {
        let blue = RgbaImage::from_pixel(4, 4, Rgba([40, 80, 220, 255]));
        let red = RgbaImage::from_pixel(4, 4, Rgba([220, 50, 40, 255]));
        let mut e = Edit::default();
        e.hsl[5][1] = -100.0;
        let b = render(&blue, &e).get_pixel(0, 0).0;
        let r = render(&red, &e).get_pixel(0, 0).0;
        assert!((b[0] as i32 - b[2] as i32).abs() < 70, "blue not desaturated: {b:?}");
        assert!((r[0] as i32 - 220).abs() <= 2 && (r[2] as i32 - 40).abs() <= 2, "red changed: {r:?}");
    }

    #[test]
    fn turn_flip_and_crop_change_the_shape() {
        let src = gradient(40, 20);
        assert_eq!(geometry(&src, &Edit { rot90: 1, ..Default::default() }, true).dimensions(), (20, 40));
        let f = geometry(&src, &Edit { flip_h: true, ..Default::default() }, true);
        assert_eq!(f.get_pixel(0, 0), src.get_pixel(39, 0));
        let c = render(&src, &Edit { crop: Some([0.25, 0.0, 0.5, 1.0]), ..Default::default() });
        assert_eq!(c.dimensions(), (20, 20));
        assert_eq!(turned_size(40, 20, &Edit { rot90: 3, ..Default::default() }), (20, 40));
    }

    #[test]
    fn straightening_leaves_corners_empty_until_cropped_in() {
        let src = RgbaImage::from_pixel(100, 60, Rgba([200, 100, 50, 255]));
        let e = Edit { angle: 10.0, ..Default::default() };
        assert_eq!(geometry(&src, &e, false).get_pixel(0, 0).0[3], 0);
        let [x, y, w, h] = inscribed_crop(100.0, 60.0, 10.0);
        let cropped = geometry(&src, &Edit { crop: Some([x, y, w, h]), ..e }, true);
        assert!(cropped.pixels().all(|p| p.0[3] == 255), "inscribed crop still shows empty corners");
        assert!((w / h * 100.0 / 60.0 - 100.0 / 60.0).abs() < 0.01);
    }

    /// A flat two-tone picture with grain: brightness noise and color noise from a fixed sequence.
    fn grainy(luma_noise: f32, color_noise: f32) -> (RgbaImage, RgbaImage) {
        let (w, h) = (96u32, 64u32);
        let mut seed = 12345u32;
        let mut rnd = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed >> 8) as f32 / 16777216.0) * 2.0 - 1.0
        };
        let clean = RgbaImage::from_fn(w, h, |x, _| if x < w / 2 { Rgba([90, 100, 110, 255]) } else { Rgba([170, 160, 150, 255]) });
        let noisy = RgbaImage::from_fn(w, h, |x, y| {
            let c = clean.get_pixel(x, y).0;
            let l = rnd() * luma_noise;
            let ch = [rnd() * color_noise, rnd() * color_noise, rnd() * color_noise];
            Rgba([0, 1, 2].map(|i| (c[i] as f32 + l + ch[i]).clamp(0.0, 255.0) as u8).into_iter().chain([255]).collect::<Vec<u8>>().try_into().unwrap())
        });
        (clean, noisy)
    }

    fn mse(a: &RgbaImage, b: &RgbaImage) -> f32 {
        let mut t = 0f32;
        for (p, q) in a.pixels().zip(b.pixels()) {
            for i in 0..3 {
                t += (p.0[i] as f32 - q.0[i] as f32).powi(2);
            }
        }
        t / (a.width() * a.height() * 3) as f32
    }

    #[test]
    fn noise_reduction_calms_grain_and_keeps_edges() {
        let (clean, noisy) = grainy(30.0, 0.0);
        let mut out = noisy.clone();
        denoise(&mut out, 60.0);
        assert!(mse(&clean, &out) < mse(&clean, &noisy) * 0.35, "{} vs {}", mse(&clean, &out), mse(&clean, &noisy));
        // The step between the two halves is still there, close to its full height of 80.
        let mean = |img: &RgbaImage, x0: u32, x1: u32| {
            let mut t = 0f32;
            let mut n = 0f32;
            for y in 8..56 {
                for x in x0..x1 {
                    t += img.get_pixel(x, y).0[0] as f32;
                    n += 1.0;
                }
            }
            t / n
        };
        let step = mean(&out, 50, 54) - mean(&out, 42, 46);
        assert!(step > 70.0, "step {step}");
    }

    #[test]
    fn color_noise_reduction_smooths_color_but_not_a_colored_edge() {
        let (clean, noisy) = grainy(0.0, 36.0);
        let mut out = noisy.clone();
        denoise_color(&mut out, 70.0);
        // Color noise only: compare the color part (each channel minus brightness).
        let chroma = |img: &RgbaImage| {
            RgbaImage::from_fn(img.width(), img.height(), |x, y| {
                let p = img.get_pixel(x, y).0;
                let l = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
                Rgba([0, 1, 2].map(|i| (128.0 + p[i] as f32 - l).clamp(0.0, 255.0) as u8).into_iter().chain([255]).collect::<Vec<u8>>().try_into().unwrap())
            })
        };
        let (cc, cn, co) = (chroma(&clean), chroma(&noisy), chroma(&out));
        assert!(mse(&cc, &co) < mse(&cc, &cn) * 0.3, "{} vs {}", mse(&cc, &co), mse(&cc, &cn));
        let (l, r) = (out.get_pixel(30, 30).0, out.get_pixel(66, 30).0);
        assert!(l[2] > l[0] && r[0] > r[2], "the blue-ish left and orange-ish right keep their colors");
        let mut e = Edit::default();
        e.noise_color = 0.0;
        assert_eq!(render(&noisy, &e), render(&noisy, &Edit::default()));
    }

    #[test]
    fn detail_tools_keep_size_and_do_something() {
        let src = gradient(64, 48);
        let s = render(&src, &Edit { sharpen: 80.0, noise: 50.0, vignette: -60.0, ..Default::default() });
        assert_eq!(s.dimensions(), src.dimensions());
        assert!(s.get_pixel(0, 0).0[0] < src.get_pixel(0, 0).0[0].max(1) + 1);
        let v = render(&RgbaImage::from_pixel(40, 40, Rgba([160, 160, 160, 255])), &Edit { vignette: -80.0, ..Default::default() });
        assert!(v.get_pixel(0, 0).0[0] + 20 < v.get_pixel(20, 20).0[0]);
    }

    #[test]
    fn edits_survive_saving_and_get_stable_stamps() {
        let e = Edit { exposure: 0.7, crop: Some([0.1, 0.1, 0.8, 0.8]), ..Default::default() };
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(serde_json::from_str::<Edit>(&json).unwrap(), e);
        assert_eq!(serde_json::from_str::<Edit>("{\"exposure\":1.5}").unwrap().exposure, 1.5);
        assert_eq!(Edit::default().stamp(), 0);
        assert_eq!(e.stamp(), e.clone().stamp());
        assert_ne!(e.stamp(), Edit { exposure: 0.8, ..e.clone() }.stamp());
        assert!(builtin_presets().iter().all(|p| !(p.edit)().is_default()));
    }

    #[test]
    fn raw_baseline_brightens_dark_pictures_and_leaves_bright_ones_alone() {
        let dark = RgbaImage::from_pixel(50, 50, Rgba([40, 40, 40, 255]));
        let bright = RgbaImage::from_pixel(50, 50, Rgba([240, 240, 240, 255]));
        assert!(raw_baseline(&dark).exposure > 1.0);
        assert!(raw_baseline(&bright).exposure < 0.1);
        assert!(mean(&render(&dark, &raw_baseline(&dark))) > mean(&dark) + 30.0);
    }

    #[test]
    fn histogram_counts_pixels() {
        let h = histogram(&RgbaImage::from_pixel(10, 10, Rgba([255, 0, 0, 255])));
        assert_eq!((h[0][63], h[1][0], h[2][0]), (100, 100, 100));
    }

    // Timing depends on the machine's load, so it only runs when asked: cargo test --release -- --ignored
    #[test]
    #[ignore]
    fn a_half_size_draft_is_fast_enough_to_follow_a_slider() {
        let src = gradient(900, 600);
        let mut e = Edit { exposure: 0.4, contrast: 20.0, highlights: -30.0, shadows: 30.0, vibrance: 25.0, sharpen: 40.0, noise: 30.0, vignette: -20.0, angle: 2.0, crop: Some([0.05, 0.05, 0.9, 0.9]), ..Default::default() };
        e.hsl[0][1] = 20.0;
        let t = std::time::Instant::now();
        for _ in 0..3 {
            render(&src, &e);
        }
        let ms = t.elapsed().as_millis() / 3;
        println!("full render of 900x600: {ms} ms");
        assert!(ms < 150, "too slow: {ms} ms");
    }
}

#[cfg(test)]
mod timing {
    use super::*;
    #[test]
    #[ignore]
    fn stages() {
        let src = RgbaImage::from_fn(900, 600, |x, y| Rgba([(x / 4) as u8, (y / 3) as u8, 90, 255]));
        let t = |name: &str, f: &dyn Fn()| {
            let s = std::time::Instant::now();
            for _ in 0..3 {
                f();
            }
            println!("{name}: {} ms", s.elapsed().as_millis() / 3);
        };
        t("geometry straighten+crop", &|| {
            geometry(&src, &Edit { angle: 2.0, crop: Some([0.05, 0.05, 0.9, 0.9]), ..Default::default() }, true);
        });
        t("color basic", &|| {
            color(&src, &Edit { exposure: 0.4, contrast: 20.0, highlights: -30.0, shadows: 30.0, ..Default::default() });
        });
        t("color vibrance+hsl", &|| {
            let mut e = Edit { vibrance: 25.0, ..Default::default() };
            e.hsl[0][1] = 20.0;
            color(&src, &e);
        });
        t("vignette", &|| {
            color(&src, &Edit { vignette: -20.0, ..Default::default() });
        });
        t("noise", &|| {
            color(&src, &Edit { noise: 30.0, ..Default::default() });
        });
        t("sharpen", &|| {
            color(&src, &Edit { sharpen: 40.0, ..Default::default() });
        });
    }

    #[test]
    fn a_curve_with_no_points_is_straight_and_points_bend_it_smoothly() {
        let l = curve_lut(&[]);
        assert!((0..256).all(|i| (l[i] - i as f32 / 255.0).abs() < 0.002));
        let up = curve_lut(&[[0.5, 0.7]]);
        assert!((up[128] - 0.7).abs() < 0.01 && up[0] == 0.0 && (up[255] - 1.0).abs() < 1e-4);
        assert!((1..256).all(|i| up[i] >= up[i - 1]), "never goes backwards");
        // A steep S shape must not overshoot.
        let s = curve_lut(&[[0.25, 0.1], [0.75, 0.9]]);
        assert!(s.iter().all(|v| (0.0..=1.0).contains(v)) && (1..256).all(|i| s[i] >= s[i - 1]));
    }

    #[test]
    fn the_tone_curve_changes_pixels_and_a_channel_curve_tints() {
        let src = RgbaImage::from_pixel(8, 8, Rgba([128, 128, 128, 255]));
        let mut e = Edit::default();
        e.curves[0] = vec![[0.5, 0.75]];
        let lifted = render(&src, &e);
        assert!(lifted.get_pixel(3, 3)[0] > 170);
        let mut e = Edit::default();
        e.curves[1] = vec![[0.5, 0.75]];
        let red = render(&src, &e);
        let px = red.get_pixel(3, 3);
        assert!(px[0] > 170 && px[1] == 128 && px[2] == 128);
        assert!(!Edit { curves: e.curves.clone(), ..Default::default() }.is_default());
    }

    #[test]
    fn clarity_adds_local_contrast_softens_and_leaves_flat_areas_alone() {
        let src = RgbaImage::from_fn(200, 200, |x, y| {
            let v = if (x / 10 + y / 10) % 2 == 0 { 110 } else { 150 };
            Rgba([v, v, v, 255])
        });
        let range = |img: &RgbaImage| {
            let v: Vec<f32> = img.pixels().map(|p| p[0] as f32).collect();
            let m = v.iter().sum::<f32>() / v.len() as f32;
            (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32 * 100.0) as i32
        };
        let up = render(&src, &Edit { clarity: 80.0, ..Default::default() });
        let down = render(&src, &Edit { clarity: -80.0, ..Default::default() });
        assert!(range(&up) > range(&src) && range(&down) < range(&src), "{} {} {}", range(&up), range(&src), range(&down));
        let flat = RgbaImage::from_pixel(64, 64, Rgba([120, 120, 120, 255]));
        assert_eq!(render(&flat, &Edit { clarity: 100.0, ..Default::default() }).get_pixel(30, 30)[0], 120);
    }

    #[test]
    fn auto_white_balance_neutralizes_a_color_cast_and_leaves_neutral_alone() {
        let neutral = RgbaImage::from_pixel(64, 64, Rgba([128, 128, 128, 255]));
        assert_eq!(auto_white_balance(&neutral), (0.0, 0.0));
        // A warm (orange) cast: the fix must cool it, and the result must be near neutral.
        let warm = RgbaImage::from_pixel(64, 64, Rgba([142, 128, 114, 255]));
        let (t, ti) = auto_white_balance(&warm);
        assert!(t < -10.0, "{t}");
        let fixed = render(&warm, &Edit { temp: t, tint: ti, ..Default::default() });
        let p = fixed.get_pixel(5, 5);
        let spread = p[0].max(p[1]).max(p[2]) as i32 - p[0].min(p[1]).min(p[2]) as i32;
        assert!(spread < 8, "{p:?}");
        let cold = RgbaImage::from_pixel(64, 64, Rgba([112, 128, 146, 255]));
        assert!(auto_white_balance(&cold).0 > 10.0);
    }

    #[test]
    fn color_grading_tints_the_chosen_range_only() {
        let dark = RgbaImage::from_pixel(8, 8, Rgba([30, 30, 30, 255]));
        let bright = RgbaImage::from_pixel(8, 8, Rgba([225, 225, 225, 255]));
        let mut e = Edit::default();
        e.grade[0] = [240.0, 80.0, 0.0]; // blue shadows
        let (d, b) = (render(&dark, &e), render(&bright, &e));
        let p = d.get_pixel(2, 2);
        assert!(p[2] > p[0] + 8, "{p:?}");
        assert_eq!(b.get_pixel(2, 2), bright.get_pixel(2, 2));
        let mut e = Edit::default();
        e.grade[2] = [40.0, 80.0, 0.0]; // warm highlights
        let q = *render(&bright, &e).get_pixel(2, 2);
        assert!(q[0] > q[2] + 5, "{q:?}");
        assert_eq!(render(&dark, &e).get_pixel(2, 2), dark.get_pixel(2, 2));
    }

    #[test]
    fn pasting_parts_takes_only_the_chosen_groups() {
        let from = Edit { exposure: 1.0, temp: 20.0, clarity: 30.0, crop: Some([0.1, 0.1, 0.5, 0.5]), vignette: -20.0, ..Default::default() };
        let me = Edit { exposure: -1.0, contrast: 40.0, angle: 3.0, ..Default::default() };
        let tone = me.paste_parts(&from, &PasteParts { tone: true, ..PasteParts::none() });
        assert_eq!((tone.exposure, tone.temp, tone.clarity, tone.contrast), (1.0, 0.0, 0.0, 0.0));
        assert_eq!(tone.angle, 3.0, "geometry stays");
        let all = me.paste_parts(&from, &PasteParts::default());
        assert_eq!((all.temp, all.clarity, all.vignette, all.crop), (20.0, 30.0, -20.0, None));
        assert_eq!(me.paste_parts(&from, &PasteParts::all()).crop, from.crop);
        assert_eq!(me.paste_parts(&from, &PasteParts::none()), me);
        // The old "paste everything but the crop" behavior is the default choice.
        assert_eq!(me.paste_parts(&from, &PasteParts::default()), from.with_geometry_of(&me));
    }

    #[test]
    fn changes_are_described_in_words() {
        let a = Edit::default();
        assert_eq!(a.describe_change(&Edit { exposure: 0.4, ..Default::default() }), "Exposure +0.40");
        assert_eq!(a.describe_change(&Edit { contrast: -10.0, bw: true, ..Default::default() }), "Contrast -10, Black and white");
        assert!(a.describe_change(&Edit { contrast: 1.0, tint: 2.0, saturation: 3.0, clarity: 4.0, ..Default::default() }).contains("and 2 more"));
        assert_eq!(a.describe_change(&a), "No change");
    }

    #[test]
    fn white_balance_at_neutralizes_a_warm_grey() {
        let warm = RgbaImage::from_pixel(40, 40, Rgba([150, 128, 108, 255]));
        let (t, ti) = white_balance_at(&warm, 0.5, 0.5).unwrap();
        assert!(t < -15.0, "should cool: {t}");
        let fixed = color(&warm, &Edit { temp: t, tint: ti, ..Edit::default() });
        let p = fixed.get_pixel(20, 20).0;
        assert!((p[0] as i32 - p[2] as i32).abs() < 8 && (p[1] as i32 - p[2] as i32).abs() < 8, "{p:?}");
        // A cast beyond the slider is corrected as far as it goes.
        let extreme = RgbaImage::from_pixel(40, 40, Rgba([200, 128, 60, 255]));
        assert_eq!(white_balance_at(&extreme, 0.5, 0.5).unwrap().0, -WB_MAX);
        // A strong but realistic cast (170/128/96), out of reach of the old +-100, is now fully fixed.
        let strong = RgbaImage::from_pixel(40, 40, Rgba([170, 128, 96, 255]));
        let (t, ti) = white_balance_at(&strong, 0.5, 0.5).unwrap();
        assert!(t < -100.0, "{t}");
        let p = color(&strong, &Edit { temp: t, tint: ti, ..Edit::default() }).get_pixel(5, 5).0;
        assert!((p[0] as i32 - p[2] as i32).abs() < 8 && (p[1] as i32 - p[2] as i32).abs() < 8, "{p:?}");
        assert!(kelvin_for(0.0) == 5500.0 && kelvin_for(50.0) > 5500.0 && kelvin_for(-50.0) < 5500.0);
    }

    #[test]
    fn matching_brightness_pulls_a_dark_picture_up_to_a_bright_one() {
        let flat = |v: u8| RgbaImage::from_fn(60, 40, |x, _| { let g = (v as u32 + x / 2).min(255) as u8; Rgba([g, g, g, 255]) });
        let (dark, bright) = (flat(40), flat(110));
        let want = median_brightness(&render(&bright, &Edit::default()));
        let ex = exposure_to_match(&dark, &Edit::default(), want);
        assert!(ex > 0.5, "should brighten: {ex}");
        let got = median_brightness(&render(&dark, &Edit { exposure: ex, ..Edit::default() }));
        assert!((got - want).abs() < 0.04, "{got} vs {want}");
        // Already matching: nothing to do.
        assert!(exposure_to_match(&bright, &Edit::default(), want).abs() < 0.1);
        // Other settings are left alone.
        let ex2 = exposure_to_match(&dark, &Edit { contrast: 20.0, ..Edit::default() }, want);
        assert!(ex2 > 0.3);
    }

    #[test]
    fn auto_tone_lifts_dark_and_tames_bright() {
        let ramp = |lo: f32, hi: f32| RgbaImage::from_fn(200, 100, |x, _| {
            let v = ((lo + (hi - lo) * x as f32 / 199.0) * 255.0) as u8;
            Rgba([v, v, v, 255])
        });
        let dark = auto_tone(&ramp(0.0, 0.35));
        assert!(dark[0] > 0.4, "dark picture gets brighter: {dark:?}");
        let bright = auto_tone(&ramp(0.55, 1.0));
        assert!(bright[0] < -0.2, "bright picture gets darker: {bright:?}");
        let ok = auto_tone(&ramp(0.03, 0.95));
        assert!(ok[0].abs() < 0.7, "an even picture barely moves: {ok:?}");
    }

    #[test]
    fn auto_white_balance_is_not_fooled_by_a_blue_sky() {
        // Top half: strong blue sky. Bottom: grey ground with a slight warm cast.
        let img = RgbaImage::from_fn(200, 200, |_, y| if y < 100 { Rgba([70, 130, 230, 255]) } else { Rgba([138, 128, 118, 255]) });
        let (t, _) = auto_white_balance(&img);
        assert!(t < -20.0 && t > -70.0, "should cool the warm grey and ignore the sky, got {t}");
        // Nothing grey at all: no correction rather than a wild guess.
        let sea = RgbaImage::from_pixel(100, 100, Rgba([40, 120, 220, 255]));
        assert_eq!(auto_white_balance(&sea), (0.0, 0.0));
    }

    #[test]
    fn eyedropper_refuses_blown_out_and_black_spots() {
        assert!(white_balance_at(&RgbaImage::from_pixel(20, 20, Rgba([255, 250, 245, 255])), 0.5, 0.5).is_none());
        assert!(white_balance_at(&RgbaImage::from_pixel(20, 20, Rgba([2, 2, 2, 255])), 0.5, 0.5).is_none());
    }
}
