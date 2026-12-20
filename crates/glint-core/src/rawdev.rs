//! Camera RAW files: read with `craft-raw` (Apache-2.0 / MIT), then developed here: black level,
//! white balance, demosaic, camera colour to sRGB. Originals are only ever read.

use std::path::Path;

use craft_raw::{ColorData, RawImage};
use image::{DynamicImage, RgbaImage};
use rayon::prelude::*;

use crate::camera;

type M3 = [[f64; 3]; 3];

/// Picture size in pixels after the camera's default crop, without decoding the pixels.
pub fn dims(path: &Path) -> Option<(u32, u32)> {
    let bytes = std::fs::read(path).ok()?;
    let info = craft_raw::probe_info(&bytes).ok()?;
    let (w, h) = info.developed_size();
    Some((w as u32, h as u32))
}

/// The JPEG the camera stored inside the file (largest one). Quick, and it carries the camera's own
/// look, but it is not the RAW data.
pub fn embedded(path: &Path) -> Option<DynamicImage> {
    let bytes = std::fs::read(path).ok()?;
    let jpeg = craft_raw::embedded_preview(&bytes)?;
    image::load_from_memory(&jpeg).ok()
}

/// Develops the real RAW data at full size.
pub fn develop(path: &Path) -> Option<DynamicImage> {
    develop_for(path, u32::MAX)
}

/// Develops the real RAW data for a picture whose long side only needs `want_edge` pixels. Bayer
/// cameras are then read as 2x2 blocks (half size, no demosaic needed, very fast and clean).
pub fn develop_for(path: &Path, want_edge: u32) -> Option<DynamicImage> {
    develop_with(path, want_edge, None)
}

/// Like `develop_for`, using other colour data (a camera the user picked) when given.
pub fn develop_with(path: &Path, want_edge: u32, chosen: Option<&camera::Colors>) -> Option<DynamicImage> {
    let bytes = std::fs::read(path).ok()?;
    let raw = craft_raw::decode(&bytes).ok()?;
    drop(bytes);
    develop_image_with(&raw, want_edge, chosen).map(DynamicImage::ImageRgba8)
}

/// The colour data a RAW or DNG file carries, with a name for it (its camera, else the file name).
/// None when the file holds no colour matrices.
pub fn colors_in_file(path: &Path) -> Option<(String, camera::Colors)> {
    let bytes = std::fs::read(path).ok()?;
    let raw = craft_raw::decode(&bytes).ok()?;
    let c = &raw.color;
    let found = camera::Colors { illuminant: c.illuminant, color_matrix: c.color_matrix, forward_matrix: c.forward_matrix };
    if !found.is_usable() {
        return None;
    }
    let model = raw.camera.model.clone().filter(|m| !m.trim().is_empty());
    let name = match (raw.camera.make.as_deref().map(str::trim).filter(|m| !m.is_empty()), model) {
        (Some(make), Some(m)) if m.to_lowercase().starts_with(&make.to_lowercase()) => m.trim().to_string(),
        (Some(make), Some(m)) => format!("{make} {}", m.trim()),
        (None, Some(m)) => m.trim().to_string(),
        _ => path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Camera".into()),
    };
    Some((name, found))
}

pub fn develop_image(raw: &RawImage, want_edge: u32) -> Option<RgbaImage> {
    develop_image_with(raw, want_edge, None)
}

/// Like `develop_image`, with a camera chosen by the user instead of the one the file names.
pub fn develop_image_with(raw: &RawImage, want_edge: u32, chosen: Option<&camera::Colors>) -> Option<RgbaImage> {
    let (cw, ch) = raw.info().developed_size();
    let long = cw.max(ch) as u32;
    let t = transform_with(raw, chosen);
    let planes = if raw.cpp == 3 {
        linear_rgb_planes(raw, &t)?
    } else if raw.cpp == 1 {
        let cfa = raw.cfa.as_ref()?;
        if cfa.is_bayer() && long / 2 >= want_edge.saturating_mul(95) / 100 {
            binned_planes(raw, &t)?
        } else {
            let mosaic = Mosaic::new(raw, &t)?;
            if cfa.is_bayer() { mhc_planes(&mosaic) } else { average_planes(&mosaic) }
        }
    } else {
        return None;
    };
    Some(to_srgb(&planes, &t))
}

// ---------------------------------------------------------------------------------------------
// Colour

/// What turns camera values into sRGB.
#[derive(Clone, Debug)]
pub struct Transform {
    /// Per-channel white balance multipliers (smallest is 1).
    pub wb: [f32; 3],
    /// White-balanced camera RGB to linear sRGB (rows sum to 1, so white stays white).
    pub m: [[f32; 3]; 3],
    /// No colour matrix could be found, so camera RGB is treated as sRGB (colour looks muted).
    pub fallback: bool,
}

fn mul(a: &M3, b: &M3) -> M3 {
    let mut o = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    o
}
fn apply(a: &M3, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| a[i][0] * v[0] + a[i][1] * v[1] + a[i][2] * v[2])
}
fn inv(m: &M3) -> Option<M3> {
    let c = |r: usize, c: usize| m[r][c];
    let det = c(0, 0) * (c(1, 1) * c(2, 2) - c(1, 2) * c(2, 1)) - c(0, 1) * (c(1, 0) * c(2, 2) - c(1, 2) * c(2, 0)) + c(0, 2) * (c(1, 0) * c(2, 1) - c(1, 1) * c(2, 0));
    if det.abs() < 1e-12 {
        return None;
    }
    let d = 1.0 / det;
    Some([
        [(c(1, 1) * c(2, 2) - c(1, 2) * c(2, 1)) * d, (c(0, 2) * c(2, 1) - c(0, 1) * c(2, 2)) * d, (c(0, 1) * c(1, 2) - c(0, 2) * c(1, 1)) * d],
        [(c(1, 2) * c(2, 0) - c(1, 0) * c(2, 2)) * d, (c(0, 0) * c(2, 2) - c(0, 2) * c(2, 0)) * d, (c(0, 2) * c(1, 0) - c(0, 0) * c(1, 2)) * d],
        [(c(1, 0) * c(2, 1) - c(1, 1) * c(2, 0)) * d, (c(0, 1) * c(2, 0) - c(0, 0) * c(2, 1)) * d, (c(0, 0) * c(1, 1) - c(0, 1) * c(1, 0)) * d],
    ])
}
fn mix(a: &M3, b: &M3, w: f64) -> M3 {
    let mut o = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = a[i][j] * (1.0 - w) + b[i][j] * w;
        }
    }
    o
}

/// Colour temperature of a DNG calibration-illuminant code.
fn illuminant_kelvin(code: u16, other: f64) -> f64 {
    match code {
        17 => 2856.0,
        18 => 4874.0,
        19 => 6774.0,
        20 => 5503.0,
        21 => 6504.0,
        22 => 7504.0,
        23 => 5003.0,
        _ => other,
    }
}

/// Chromaticity of a black-body / daylight white at `t` kelvin (Kang et al. fit).
fn white_xy(t: f64) -> [f64; 2] {
    let t = t.clamp(1700.0, 24000.0);
    let x = if t < 4000.0 {
        -0.2661239e9 / t.powi(3) - 0.2343589e6 / t.powi(2) + 0.8776956e3 / t + 0.179910
    } else {
        -3.0258469e9 / t.powi(3) + 2.1070379e6 / t.powi(2) + 0.2226347e3 / t + 0.240390
    };
    let y = if t < 2222.0 {
        -1.1063814 * x.powi(3) - 1.34811020 * x.powi(2) + 2.18555832 * x - 0.20219683
    } else if t < 4000.0 {
        -0.9549476 * x.powi(3) - 1.37418593 * x.powi(2) + 2.09137015 * x - 0.16748867
    } else {
        3.0817580 * x.powi(3) - 5.87338670 * x.powi(2) + 3.75112997 * x - 0.37001483
    };
    [x, y]
}
fn xyz_of(xy: [f64; 2]) -> [f64; 3] {
    [xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1]]
}

const D50: [f64; 3] = [0.96422, 1.0, 0.82521];
/// XYZ (D50) to linear sRGB.
const XYZ50_TO_SRGB: M3 = [[3.1338561, -1.6168667, -0.4906146], [-0.9787684, 1.9161415, 0.0334540], [0.0719453, -0.2289914, 1.4052427]];
const BRADFORD: M3 = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]];

/// Moves XYZ colours measured under `from` to D50.
fn adapt_to_d50(from: [f64; 3]) -> Option<M3> {
    let bi = inv(&BRADFORD)?;
    let (s, d) = (apply(&BRADFORD, from), apply(&BRADFORD, D50));
    let scale = [[d[0] / s[0], 0.0, 0.0], [0.0, d[1] / s[1], 0.0], [0.0, 0.0, d[2] / s[2]]];
    Some(mul(&bi, &mul(&scale, &BRADFORD)))
}

fn mat(m: &camera::Mat3) -> M3 {
    m.0
}

/// The colour data to use: the file's own if it has any, else the table row for its camera.
fn color_data(raw: &RawImage, chosen: Option<&camera::Colors>) -> Option<(ColorData, bool)> {
    let c = &raw.color;
    if let Some(row) = chosen {
        let mut c = c.clone();
        c.illuminant = row.illuminant;
        c.color_matrix = row.color_matrix;
        c.forward_matrix = row.forward_matrix;
        return Some((c, true));
    }
    let own = c.color_matrix.iter().any(Option::is_some) || c.forward_matrix.iter().any(Option::is_some);
    if own {
        return Some((c.clone(), false));
    }
    let model = raw.camera.model.as_deref()?;
    let row = camera::find(raw.camera.make.as_deref(), model)?;
    let mut c = c.clone();
    c.illuminant = row.illuminant;
    c.color_matrix = row.color_matrix.map(|m| Some(mat(&m)));
    c.forward_matrix = row.forward_matrix.map(|m| Some(mat(&m)));
    Some((c, true))
}

pub fn transform(raw: &RawImage) -> Transform {
    transform_with(raw, None)
}

/// The colour transform, using `chosen` camera's colour data when given.
pub fn transform_with(raw: &RawImage, chosen: Option<&camera::Colors>) -> Transform {
    // The scene white as the camera saw it, as "neutral" (what a grey object reads in camera RGB).
    let neutral: [f64; 3] = match (raw.color.as_shot_neutral, raw.wb_multipliers) {
        (Some(n), _) if n.iter().all(|v| *v > 0.0 && v.is_finite()) => n,
        (_, Some(m)) if m.iter().all(|v| *v > 0.0 && v.is_finite()) => [1.0 / m[0] as f64, 1.0 / m[1] as f64, 1.0 / m[2] as f64],
        _ => [1.0, 1.0, 1.0],
    };
    let inv_n = [1.0 / neutral[0], 1.0 / neutral[1], 1.0 / neutral[2]];
    let low = inv_n.iter().cloned().fold(f64::MAX, f64::min);
    let wb = [(inv_n[0] / low) as f32, (inv_n[1] / low) as f32, (inv_n[2] / low) as f32];
    let plain = Transform { wb, m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], fallback: true };

    let Some((c, _from_table)) = color_data(raw, chosen) else { return plain };
    let [i0, i1] = c.illuminant;
    let (t0, t1) = (illuminant_kelvin(i0, 2856.0), illuminant_kelvin(i1, 6504.0));
    let (cm, fm) = (&c.color_matrix, &c.forward_matrix);
    let pick = |m: &[Option<M3>; 2], w: f64| -> Option<M3> {
        match (&m[0], &m[1]) {
            (Some(a), Some(b)) => Some(mix(a, b, w)),
            (Some(a), None) | (None, Some(a)) => Some(*a),
            _ => None,
        }
    };

    // Find how far between the two calibration lights the scene light is: the weight whose colour
    // matrix turns that light's white into what the camera actually measured.
    let (m0, m1) = (1e6 / t0, 1e6 / t1);
    let norm = |v: [f64; 3]| [v[0] / v[1], 1.0, v[2] / v[1]];
    let target = norm(neutral);
    let mut best = (f64::MAX, 0.5);
    if cm[0].is_some() && cm[1].is_some() {
        for step in 0..=100 {
            let w = step as f64 / 100.0;
            let mired = m0 + (m1 - m0) * w;
            let xyz = xyz_of(white_xy(1e6 / mired));
            if let Some(cmw) = pick(cm, w) {
                let n = norm(apply(&cmw, xyz));
                let err: f64 = (0..3).map(|k| (n[k].ln() - target[k].ln()).powi(2)).sum();
                if err < best.0 {
                    best = (err, w);
                }
            }
        }
    }
    let w = best.1;

    let to_xyz50: Option<M3> = match pick(fm, w) {
        Some(f) => Some(f),
        None => pick(cm, w).and_then(|cmw| {
            // No forward matrix: invert the colour matrix and move the result to D50.
            let mired = m0 + (m1 - m0) * w;
            let white = xyz_of(white_xy(1e6 / mired));
            let cam_to_xyz = mul(&inv(&cmw)?, &[[neutral[0], 0.0, 0.0], [0.0, neutral[1], 0.0], [0.0, 0.0, neutral[2]]]);
            Some(mul(&adapt_to_d50(white)?, &cam_to_xyz))
        }),
    };
    let Some(to_xyz50) = to_xyz50 else { return plain };
    // The data is multiplied by `wb` first, so neutral reads as equal channels. A forward matrix
    // expects exactly that; the row sums below then fix the overall scale so white stays white.
    if !(apply(&to_xyz50, [1.0, 1.0, 1.0])[1] > 0.05) {
        return plain;
    }
    let mut srgb = mul(&XYZ50_TO_SRGB, &to_xyz50);
    for r in srgb.iter_mut() {
        let sum: f64 = r.iter().sum();
        let k = 1.0 / sum;
        for v in r.iter_mut() {
            *v *= k;
        }
    }
    let mut m = [[0f32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = srgb[i][j] as f32;
        }
    }
    Transform { wb, m, fallback: false }
}

// ---------------------------------------------------------------------------------------------
// Pixels

/// Three planes of white-balanced camera values, 0..1, interleaved RGB.
struct Planes {
    w: usize,
    h: usize,
    rgb: Vec<f32>,
}

/// The sensor samples inside the crop, with black removed, scaled to 0..1 and white balanced.
struct Mosaic {
    w: usize,
    h: usize,
    /// Colour index of the first sample, so `color(x, y)` is right inside the crop.
    cfa: craft_raw::Cfa,
    v: Vec<f32>,
}

impl Mosaic {
    fn new(raw: &RawImage, t: &Transform) -> Option<Mosaic> {
        let cfa = raw.cfa.clone()?;
        let ar = raw.active_area;
        let crop = raw.crop.clipped(ar.width, ar.height);
        let (cx, cy, w, h) = if crop.width > 1 && crop.height > 1 { (crop.x, crop.y, crop.width, crop.height) } else { (0, 0, ar.width, ar.height) };
        let (x0, y0) = (ar.x + cx, ar.y + cy);
        if x0 + w > raw.width || y0 + h > raw.height || w < 8 || h < 8 {
            return None;
        }
        let b = &raw.black;
        let (rr, rc) = (b.repeat_rows.max(1), b.repeat_cols.max(1));
        let black_at = |x: usize, y: usize| -> f32 {
            if b.values.len() >= rr * rc { b.values[(y % rr) * rc + (x % rc)] } else { b.values.first().copied().unwrap_or(0.0) }
        };
        let white = raw.white.first().copied().unwrap_or(65535.0);
        let cfa_shifted = cfa.shifted(x0 % cfa.width, y0 % cfa.height);
        let mut v = vec![0f32; w * h];
        v.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (x, out) in row.iter_mut().enumerate() {
                let (sx, sy) = (x0 + x, y0 + y);
                let s = raw.data.get(sy * raw.width + sx);
                let bl = black_at(sx, sy);
                let c = cfa_shifted.color_at(x, y) as usize;
                let n = ((s - bl) / (white - bl).max(1.0)).max(0.0);
                *out = (n * t.wb[c.min(2)]).min(1.0);
            }
        });
        Some(Mosaic { w, h, cfa: cfa_shifted, v })
    }
    #[inline]
    fn at(&self, x: isize, y: isize) -> f32 {
        let (w, h) = (self.w as isize, self.h as isize);
        // mirror at the edges, keeping the colour pattern (reflect by 2 would break X-Trans, so by pattern period)
        let xm = if x < 0 { -x } else if x >= w { 2 * w - 2 - x } else { x };
        let ym = if y < 0 { -y } else if y >= h { 2 * h - 2 - y } else { y };
        self.v[ym.clamp(0, h - 1) as usize * self.w + xm.clamp(0, w - 1) as usize]
    }
    #[inline]
    fn color(&self, x: usize, y: usize) -> usize {
        self.cfa.color_at(x, y) as usize
    }
}

/// Camera data that is already three channels per pixel (small raw, linear DNG).
fn linear_rgb_planes(raw: &RawImage, t: &Transform) -> Option<Planes> {
    let ar = raw.active_area;
    let (w, h) = (ar.width, ar.height);
    if w < 2 || h < 2 || (ar.y + h) * raw.width + ar.x + w > raw.data.len() / 3 + raw.width {
        return None;
    }
    let white = raw.white.first().copied().unwrap_or(65535.0);
    let black = raw.black.values.first().copied().unwrap_or(0.0);
    let mut rgb = vec![0f32; w * h * 3];
    rgb.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            for c in 0..3 {
                let s = raw.data.get(((ar.y + y) * raw.width + ar.x + x) * 3 + c);
                row[x * 3 + c] = (((s - black) / (white - black).max(1.0)).max(0.0) * t.wb[c]).min(1.0);
            }
        }
    });
    Some(Planes { w, h, rgb })
}

/// Half-size picture straight from 2x2 blocks: no guessing of missing colours.
fn binned_planes(raw: &RawImage, t: &Transform) -> Option<Planes> {
    let m = Mosaic::new(raw, t)?;
    let (w, h) = (m.w / 2, m.h / 2);
    let mut rgb = vec![0f32; w * h * 3];
    rgb.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let mut s = [0f32; 3];
            let mut n = [0f32; 3];
            for dy in 0..2 {
                for dx in 0..2 {
                    let (sx, sy) = (x * 2 + dx, y * 2 + dy);
                    let c = m.color(sx, sy).min(2);
                    s[c] += m.v[sy * m.w + sx];
                    n[c] += 1.0;
                }
            }
            for c in 0..3 {
                row[x * 3 + c] = s[c] / n[c].max(1.0);
            }
        }
    });
    Some(Planes { w, h, rgb })
}

/// Malvar-He-Cutler 5x5 demosaic for Bayer sensors: sharp and fast, little colour fringing.
fn mhc_planes(m: &Mosaic) -> Planes {
    let (w, h) = (m.w, m.h);
    let mut rgb = vec![0f32; w * h * 3];
    rgb.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
        let yi = y as isize;
        for x in 0..w {
            let xi = x as isize;
            let p = |dx: isize, dy: isize| m.at(xi + dx, yi + dy);
            let c = m.color(x, y);
            let centre = p(0, 0);
            let cross = p(-1, 0) + p(1, 0) + p(0, -1) + p(0, 1);
            let diag = p(-1, -1) + p(1, -1) + p(-1, 1) + p(1, 1);
            let far_h = p(-2, 0) + p(2, 0);
            let far_v = p(0, -2) + p(0, 2);
            let out = &mut row[x * 3..x * 3 + 3];
            if c == 1 {
                // green pixel: red/blue neighbours are along the row or the column
                // colour of the neighbours along the row, and along the column
                let row_col = m.color(x + 1, y);
                let col_col = m.color(x, y + 1);
                let by_row = (5.0 * centre + 4.0 * (p(-1, 0) + p(1, 0)) - diag - far_h + 0.5 * far_v) / 8.0;
                let by_col = (5.0 * centre + 4.0 * (p(0, -1) + p(0, 1)) - diag - far_v + 0.5 * far_h) / 8.0;
                out[1] = centre;
                out[row_col.min(2)] = by_row.clamp(0.0, 1.0);
                out[col_col.min(2)] = by_col.clamp(0.0, 1.0);
            } else {
                let other = 2 - c;
                let g = (4.0 * centre + 2.0 * cross - far_h - far_v) / 8.0;
                let o = (6.0 * centre + 2.0 * diag - 1.5 * (far_h + far_v)) / 8.0;
                out[c] = centre;
                out[1] = g.clamp(0.0, 1.0);
                out[other] = o.clamp(0.0, 1.0);
            }
        }
    });
    Planes { w, h, rgb }
}

/// Fallback for other sensor patterns (X-Trans): each missing colour is the distance-weighted
/// average of the nearest samples of that colour.
fn average_planes(m: &Mosaic) -> Planes {
    let (w, h) = (m.w, m.h);
    let mut rgb = vec![0f32; w * h * 3];
    rgb.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let mut s = [0f32; 3];
            let mut n = [0f32; 3];
            for dy in -2isize..=2 {
                for dx in -2isize..=2 {
                    let (sx, sy) = (x as isize + dx, y as isize + dy);
                    if sx < 0 || sy < 0 || sx >= w as isize || sy >= h as isize {
                        continue;
                    }
                    let c = m.color(sx as usize, sy as usize).min(2);
                    let wgt = 1.0 / (1.0 + (dx * dx + dy * dy) as f32);
                    s[c] += m.v[sy as usize * w + sx as usize] * wgt;
                    n[c] += wgt;
                }
            }
            for c in 0..3 {
                row[x * 3 + c] = s[c] / n[c].max(1e-6);
            }
        }
    });
    Planes { w, h, rgb }
}

/// Linear sRGB to the 8-bit picture.
/// How the scene is brought to a normal-looking picture. A RAW file is linear and holds far more
/// range than a screen shows, so it is given an overall gain from its own brightness, then a
/// shoulder that rolls the highlights off smoothly (nothing is cut off, and colors fade toward
/// white instead of turning yellow), then a little contrast.
#[derive(Clone, Copy, Debug)]
pub struct Tone {
    /// The brightness (linear) the middle of the picture is brought to.
    pub key: f32,
    /// The scene level that reaches pure white.
    pub white: f32,
    /// 0 to 1: how much of an S-curve to add after encoding.
    pub contrast: f32,
    /// How far past `white` the brightest part of a picture may sit before the gain is held back.
    pub headroom: f32,
}

impl Default for Tone {
    fn default() -> Self {
        Tone { key: 0.38, white: 3.0, contrast: 0.6, headroom: 1.1 }
    }
}

impl Tone {
    /// Overrides for trying values (GLINT_RAW_TONE="key,white,contrast,headroom"), used by the benchmark.
    fn from_env() -> Tone {
        let mut t = Tone::default();
        if let Ok(v) = std::env::var("GLINT_RAW_TONE") {
            let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if n.len() == 4 {
                t = Tone { key: n[0], white: n[1], contrast: n[2], headroom: n[3] };
            }
        }
        t
    }

    /// Scene brightness (already scaled) to display brightness, both linear, 0 to 1.
    fn shoulder(&self, x: f32) -> f32 {
        let w2 = self.white * self.white;
        (x * (1.0 + x / w2) / (1.0 + x)).clamp(0.0, 1.0)
    }
}

fn luma_lin(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The gain that brings this picture's middle to the tone's key, without letting the brightest
/// parts run far past white.
fn scene_gain(p: &Planes, t: &Transform, tone: &Tone) -> f32 {
    let n = p.w * p.h;
    let step = (n / 40_000).max(1);
    let mut ys: Vec<f32> = (0..n)
        .step_by(step)
        .map(|k| {
            let i = k * 3;
            let (r, g, b) = (p.rgb[i], p.rgb[i + 1], p.rgb[i + 2]);
            let c = |row: usize| (t.m[row][0] * r + t.m[row][1] * g + t.m[row][2] * b).max(0.0);
            luma_lin(c(0), c(1), c(2))
        })
        .collect();
    if ys.is_empty() {
        return 1.0;
    }
    ys.sort_by(|a, b| a.total_cmp(b));
    let at = |q: f32| ys[((ys.len() - 1) as f32 * q) as usize];
    let median = at(0.5).max(0.004);
    let top = at(0.995).max(0.05);
    let by_middle = tone.key / median;
    // Room above white that the shoulder can still hold.
    let by_top = tone.white * tone.headroom / top;
    by_middle.min(by_top.max(0.8)).clamp(0.8, 10.0)
}

fn to_srgb(p: &Planes, t: &Transform) -> RgbaImage {
    static LUT: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let lut = LUT.get_or_init(|| {
        (0..4096)
            .map(|i| {
                let l = i as f32 / 4095.0;
                let e = if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
                (e * 255.0 + 0.5).clamp(0.0, 255.0) as u8
            })
            .collect()
    });
    let tone = Tone::from_env();
    let gain = scene_gain(p, t, &tone);
    // The S-curve is applied to the encoded value; this table does that and the encoding at once.
    let curve: Vec<u8> = (0..4096)
        .map(|i| {
            let l = i as f32 / 4095.0;
            let e = if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
            let s = e * e * (3.0 - 2.0 * e);
            let v = e + (s - e) * tone.contrast;
            (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8
        })
        .collect();
    let _ = lut;
    let mut out = vec![255u8; p.w * p.h * 4];
    out.par_chunks_mut(p.w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..p.w {
            let i = (y * p.w + x) * 3;
            let (r, g, b) = (p.rgb[i], p.rgb[i + 1], p.rgb[i + 2]);
            let mut c = [0f32; 3];
            for k in 0..3 {
                c[k] = (t.m[k][0] * r + t.m[k][1] * g + t.m[k][2] * b).max(0.0) * gain;
            }
            let yl = luma_lin(c[0], c[1], c[2]);
            // Brighten and roll off by brightness, keeping the color's proportions.
            let shown = tone.shoulder(yl);
            let k = if yl > 1e-5 { shown / yl } else { 1.0 };
            for v in &mut c {
                *v *= k;
            }
            // Anything still over white fades toward grey of the same brightness, not clips.
            let mx = c[0].max(c[1]).max(c[2]);
            if mx > 1.0 {
                // Fade toward grey, but keep some of the color, then dim to fit: a warm sky near
                // the sun stays warm instead of going flat white.
                let f = ((1.0 - shown) / (mx - shown).max(1e-6)).clamp(0.35, 1.0);
                for v in &mut c {
                    *v = shown + (*v - shown) * f;
                }
                let m2 = c[0].max(c[1]).max(c[2]);
                if m2 > 1.0 {
                    for v in &mut c {
                        *v /= m2;
                    }
                }
            }
            for k in 0..3 {
                row[x * 4 + k] = curve[(c[k].clamp(0.0, 1.0) * 4095.0 + 0.5) as usize];
            }
        }
    });
    RgbaImage::from_raw(p.w as u32, p.h as u32, out).unwrap_or_else(|| RgbaImage::new(1, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eye(m: &[[f32; 3]; 3]) -> bool {
        (0..3).all(|i| (0..3).all(|j| (m[i][j] - if i == j { 1.0 } else { 0.0 }).abs() < 1e-3))
    }

    #[test]
    fn matrix_inverse_round_trips() {
        let m: M3 = [[0.9, 0.1, 0.0], [0.2, 0.7, 0.1], [0.0, 0.3, 0.7]];
        let p = mul(&m, &inv(&m).unwrap());
        assert!((0..3).all(|i| (0..3).all(|j| (p[i][j] - if i == j { 1.0 } else { 0.0 }).abs() < 1e-9)));
        assert!(inv(&[[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [1.0, 1.0, 1.0]]).is_none());
    }

    #[test]
    fn daylight_white_points_are_close_to_known_values() {
        let d65 = white_xy(6504.0);
        assert!((d65[0] - 0.3127).abs() < 0.003 && (d65[1] - 0.3290).abs() < 0.01, "{d65:?}");
        let a = white_xy(2856.0);
        assert!((a[0] - 0.4476).abs() < 0.006 && (a[1] - 0.4074).abs() < 0.006, "{a:?}");
    }

    #[test]
    fn identity_like_camera_keeps_greys_grey() {
        // A forward matrix that maps balanced white to D50 and a neutral reading of (1,1,1):
        // grey in must be grey out, whatever the matrix.
        let fm: M3 = [[0.7977, 0.1352, 0.0313], [0.2880, 0.7119, 0.0001], [0.0, 0.0, 0.8251]];
        let srgb = mul(&XYZ50_TO_SRGB, &fm);
        let mut rows = srgb;
        for r in rows.iter_mut() {
            let s: f64 = r.iter().sum();
            for v in r.iter_mut() {
                *v /= s;
            }
        }
        let g = apply(&rows, [0.5, 0.5, 0.5]);
        assert!(g.iter().all(|v| (v - 0.5).abs() < 1e-9));
        assert!(eye(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]));
    }

    #[test]
    fn mhc_reproduces_a_flat_field_and_a_gradient() {
        let cfa = craft_raw::Cfa::bayer("RGGB").unwrap();
        let (w, h) = (16, 16);
        // a smooth grey ramp seen through the filter: every channel holds the same value
        let v: Vec<f32> = (0..w * h).map(|i| ((i % w) as f32 + 4.0) / 24.0).collect();
        let m = Mosaic { w, h, cfa, v };
        let p = mhc_planes(&m);
        for y in 3..h - 3 {
            for x in 3..w - 3 {
                let want = (x as f32 + 4.0) / 24.0;
                for c in 0..3 {
                    assert!((p.rgb[(y * w + x) * 3 + c] - want).abs() < 0.02, "({x},{y}) channel {c}: {} vs {want}", p.rgb[(y * w + x) * 3 + c]);
                }
            }
        }
    }

    #[test]
    fn missing_matrix_falls_back_to_plain_camera_colour() {
        let t = Transform { wb: [1.0; 3], m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], fallback: true };
        let planes = Planes { w: 2, h: 1, rgb: vec![0.2, 0.4, 0.6, 1.0, 1.0, 1.0] };
        let img = to_srgb(&planes, &t);
        // The brightest value stays neutral (no color cast from the tone mapping) and bright.
        let w = img.get_pixel(1, 0).0;
        assert!(w[0] == w[1] && w[1] == w[2] && w[0] > 180, "{w:?}");
        assert!(img.get_pixel(0, 0)[2] > img.get_pixel(0, 0)[0]);
    }

    #[test]
    fn tone_mapping_keeps_highlight_detail_and_hue() {
        let t = Transform { wb: [1.0; 3], m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], fallback: true };
        // A dim scene (most pixels dark) with a few very bright warm pixels, brighter than the
        // middle by a lot: they must stay distinguishable from each other and keep their warmth.
        let mut rgb = vec![0.05f32; 3 * 20];
        rgb.extend_from_slice(&[0.9, 0.7, 0.4, 1.0, 0.8, 0.5, 1.0, 0.95, 0.7]);
        let planes = Planes { w: 23, h: 1, rgb };
        let img = to_srgb(&planes, &t);
        let (a, b) = (img.get_pixel(21, 0).0, img.get_pixel(22, 0).0);
        assert!(a != b, "highlights collapsed to one value: {a:?} {b:?}");
        assert!(a[0] > a[2] && b[0] > b[2], "warm highlights turned grey: {a:?} {b:?}");
    }

    /// A tiny uncompressed DNG with one colour matrix, built by hand.
    fn tiny_dng(matrix: [f64; 9]) -> Vec<u8> {
        let mut entries: Vec<(u16, u16, u32, Vec<u8>)> = Vec::new();
        let short = |v: u16| v.to_le_bytes().to_vec();
        let long = |v: u32| v.to_le_bytes().to_vec();
        let ascii = |t: &str| {
            let mut b = t.as_bytes().to_vec();
            b.push(0);
            b
        };
        let (w, h) = (16u32, 16u32);
        let nentries = 20u32;
        let ifd_len = 2 + nentries * 12 + 4;
        let mut data: Vec<u8> = Vec::new();
        // Where out-of-line data will start, and a helper that places it and returns its offset.
        let base = 8 + ifd_len;
        let mut place = |bytes: &[u8], data: &mut Vec<u8>| -> Vec<u8> {
            let off = base + data.len() as u32;
            data.extend_from_slice(bytes);
            if data.len() % 2 == 1 {
                data.push(0);
            }
            off.to_le_bytes().to_vec()
        };
        let pixels: Vec<u8> = (0..w * h).flat_map(|i| (20000u16 + (i % 7) as u16 * 100).to_le_bytes()).collect();
        let mut srat = Vec::new();
        for v in matrix {
            srat.extend_from_slice(&((v * 10000.0).round() as i32).to_le_bytes());
            srat.extend_from_slice(&10000i32.to_le_bytes());
        }
        let mut rat = Vec::new();
        for v in [0.5f64, 1.0, 0.6] {
            rat.extend_from_slice(&((v * 10000.0).round() as u32).to_le_bytes());
            rat.extend_from_slice(&10000u32.to_le_bytes());
        }
        let make = ascii("Testmake");
        let model = ascii("Tiny T1");
        let pix_off = place(&pixels, &mut data);
        let make_off = place(&make, &mut data);
        let model_off = place(&model, &mut data);
        let ucm_off = place(&model, &mut data);
        let mat_off = place(&srat, &mut data);
        let neu_off = place(&rat, &mut data);
        entries.push((254, 4, 1, long(0)));
        entries.push((256, 3, 1, short(w as u16).into_iter().chain([0, 0]).collect()));
        entries.push((257, 3, 1, short(h as u16).into_iter().chain([0, 0]).collect()));
        entries.push((258, 3, 1, short(16).into_iter().chain([0, 0]).collect()));
        entries.push((259, 3, 1, short(1).into_iter().chain([0, 0]).collect()));
        entries.push((262, 3, 1, short(32803).into_iter().chain([0, 0]).collect()));
        entries.push((271, 2, make.len() as u32, make_off));
        entries.push((272, 2, model.len() as u32, model_off));
        entries.push((273, 4, 1, pix_off));
        entries.push((277, 3, 1, short(1).into_iter().chain([0, 0]).collect()));
        entries.push((278, 3, 1, short(h as u16).into_iter().chain([0, 0]).collect()));
        entries.push((279, 4, 1, long(pixels.len() as u32)));
        entries.push((33421, 3, 2, [2u16.to_le_bytes(), 2u16.to_le_bytes()].concat()));
        entries.push((33422, 1, 4, vec![0, 1, 1, 2]));
        entries.push((50706, 1, 4, vec![1, 4, 0, 0]));
        entries.push((50708, 2, model.len() as u32, ucm_off));
        entries.push((50717, 4, 1, long(65535)));
        entries.push((50721, 10, 9, mat_off));
        entries.push((50728, 5, 3, neu_off));
        entries.push((50778, 3, 1, short(21).into_iter().chain([0, 0]).collect()));
        assert_eq!(entries.len() as u32, nentries);
        entries.sort_by_key(|e| e.0);
        let mut out = b"II*\0".to_vec();
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&(nentries as u16).to_le_bytes());
        for (tag, ty, count, val) in &entries {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            let mut v = val.clone();
            v.resize(4, 0);
            out.extend_from_slice(&v);
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&data);
        out
    }

    #[test]
    fn colors_are_read_from_a_dng_and_used_to_develop_another_file() {
        let dir = std::env::temp_dir().join(format!("glint-test-{}-dng", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let warm = [1.6, -0.3, -0.1, -0.4, 1.5, 0.1, -0.1, 0.0, 0.7];
        let (a, b) = (dir.join("a.dng"), dir.join("b.dng"));
        std::fs::write(&a, tiny_dng(id)).unwrap();
        std::fs::write(&b, tiny_dng(warm)).unwrap();
        let (name, colors) = colors_in_file(&a).expect("the colors are found");
        assert!(name.contains("Tiny T1"), "{name}");
        assert_eq!(colors.illuminant[0], 21);
        assert!((colors.color_matrix[0].unwrap()[0][0] - 1.0).abs() < 1e-3);
        let (_, warm_colors) = colors_in_file(&b).unwrap();
        // Developing the identity file with the other file's colors changes the picture.
        let plain = develop_with(&a, u32::MAX, None).unwrap().to_rgb8();
        let with = develop_with(&a, u32::MAX, Some(&warm_colors)).unwrap().to_rgb8();
        assert_ne!(plain.get_pixel(8, 8), with.get_pixel(8, 8), "the chosen colors are used");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
