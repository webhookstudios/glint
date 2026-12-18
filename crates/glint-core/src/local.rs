//! Local edits: masks (brush, linear gradient, radial gradient) that apply their own adjustments
//! to part of the picture, and spot removal (heal or clone a small round patch).
//!
//! All positions are fractions of the finished (turned, straightened and cropped) picture, so they
//! do not depend on the size the picture is shown or exported at. Sizes are fractions of its long edge.

use image::{Rgba, RgbaImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::develop::{self, Edit};

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What a mask changes inside itself. Same meaning and range as the matching global sliders.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Adjust {
    pub exposure: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
    pub temp: f32,
    pub tint: f32,
    pub vibrance: f32,
    pub saturation: f32,
}

impl Adjust {
    pub fn is_zero(&self) -> bool {
        *self == Adjust::default()
    }

    fn to_edit(&self) -> Edit {
        Edit {
            exposure: self.exposure,
            contrast: self.contrast,
            highlights: self.highlights,
            shadows: self.shadows,
            whites: self.whites,
            blacks: self.blacks,
            temp: self.temp,
            tint: self.tint,
            vibrance: self.vibrance,
            saturation: self.saturation,
            ..Edit::default()
        }
    }
}

/// One brush stroke: a path of points painted with a soft round tip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub pts: Vec<[f32; 2]>,
    /// Tip radius, fraction of the long edge.
    pub size: f32,
    /// 0 hard edge, 1 fully soft.
    pub feather: f32,
    /// 0 to 1, how strongly one pass paints.
    pub flow: f32,
    /// Rubs out earlier paint instead of adding.
    pub erase: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Brush { strokes: Vec<Stroke> },
    /// Full effect at `a`, none at `b`, along the line between them (and beyond).
    Linear { a: [f32; 2], b: [f32; 2] },
    /// An ellipse around `c` with radii `r` (fractions of the long edge) turned by `angle` degrees.
    /// `feather` 0 is a hard edge, 1 fades from the very centre.
    Radial { c: [f32; 2], r: [f32; 2], angle: f32, feather: f32 },
    /// The sky, found from the picture. `sensitivity` 0 to 1 (higher takes in more); `feather` 0 to 1.
    Sky { sensitivity: f32, feather: f32 },
    /// The thing that stands out, found from the picture.
    Subject { sensitivity: f32, feather: f32 },
    /// Pixels whose brightness is between `lo` and `hi` (0 to 1).
    Luminance { lo: f32, hi: f32, feather: f32 },
    /// Pixels near a color: `hue` and `range` in degrees, `sat_min` 0 to 1.
    Color { hue: f32, range: f32, sat_min: f32, feather: f32 },
}

impl Shape {
    /// Masks that look at the picture to decide where they are.
    pub fn from_picture(&self) -> bool {
        matches!(self, Shape::Sky { .. } | Shape::Subject { .. } | Shape::Luminance { .. } | Shape::Color { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Local {
    pub name: String,
    pub shape: Shape,
    pub adj: Adjust,
    /// Apply outside the mask instead of inside.
    pub invert: bool,
    pub on: bool,
}

impl Default for Local {
    fn default() -> Self {
        Local { name: String::new(), shape: Shape::Brush { strokes: Vec::new() }, adj: Adjust::default(), invert: false, on: true }
    }
}

impl Local {
    pub fn new(shape: Shape, name: &str) -> Local {
        Local { name: name.into(), shape, ..Local::default() }
    }

    /// Positions belong to this one picture (a pasted brush would land on the wrong things).
    pub fn is_photo_specific(&self) -> bool {
        matches!(self.shape, Shape::Brush { .. })
    }

    pub fn kind(&self) -> &'static str {
        match self.shape {
            Shape::Brush { .. } => "Brush",
            Shape::Linear { .. } => "Linear gradient",
            Shape::Radial { .. } => "Radial gradient",
            Shape::Sky { .. } => "Sky",
            Shape::Subject { .. } => "Subject",
            Shape::Luminance { .. } => "Brightness range",
            Shape::Color { .. } => "Color range",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    /// The patch to fix.
    pub at: [f32; 2],
    /// Where the clean picture is copied from.
    pub from: [f32; 2],
    /// Radius, fraction of the long edge.
    pub radius: f32,
    pub feather: f32,
    /// Heal also matches brightness and color to the surroundings; clone copies as it is.
    pub heal: bool,
    pub opacity: f32,
}

impl Spot {
    /// A new spot with its source picked beside it, on the side with more room.
    pub fn new(at: [f32; 2], radius: f32, aspect: f32) -> Spot {
        let dx = radius * 2.6 / aspect.max(0.1);
        let from = if at[0] + dx < 0.97 { [at[0] + dx, at[1]] } else { [at[0] - dx, at[1]] };
        Spot { at, from, radius, feather: 0.5, heal: true, opacity: 1.0 }
    }
}

// ---- masks ---------------------------------------------------------------------------------------

/// How strongly a mask covers each pixel, 0 to 1.
pub enum Weights {
    Raster { w: usize, h: usize, v: Vec<f32> },
    Linear { a: [f32; 2], d: [f32; 2], inv_len2: f32 },
    Radial { c: [f32; 2], rx: f32, ry: f32, sin: f32, cos: f32, inner: f32 },
}

const RASTER_EDGE: f32 = 1024.0;

impl Weights {
    /// Prepares a mask that finds its area from the picture (sky, subject, ranges). Other masks
    /// only need the size, as in `new`.
    pub fn for_picture(shape: &Shape, img: &RgbaImage) -> Weights {
        use crate::select;
        let r = match shape {
            Shape::Sky { sensitivity, feather } => select::sky(img, *sensitivity, *feather),
            Shape::Subject { sensitivity, feather } => select::subject(img, *sensitivity, *feather),
            Shape::Luminance { lo, hi, feather } => select::luminance(img, *lo, *hi, *feather),
            Shape::Color { hue, range, sat_min, feather } => select::color_range(img, *hue, *range, *sat_min, *feather),
            _ => return Weights::new(shape, img.width(), img.height()),
        };
        Weights::Raster { w: r.w, h: r.h, v: r.v }
    }

    /// Prepares the mask for a picture of this size. Masks that need the picture itself come out
    /// empty here; use `for_picture` for those.
    pub fn new(shape: &Shape, w: u32, h: u32) -> Weights {
        let (wf, hf) = (w as f32, h as f32);
        let long = wf.max(hf);
        match shape {
            Shape::Linear { a, b } => {
                let a = [a[0] * wf, a[1] * hf];
                let d = [b[0] * wf - a[0], b[1] * hf - a[1]];
                let len2 = (d[0] * d[0] + d[1] * d[1]).max(1.0);
                Weights::Linear { a, d, inv_len2: 1.0 / len2 }
            }
            Shape::Radial { c, r, angle, feather } => {
                let (sin, cos) = angle.to_radians().sin_cos();
                Weights::Radial { c: [c[0] * wf, c[1] * hf], rx: (r[0] * long).max(1.0), ry: (r[1] * long).max(1.0), sin, cos, inner: 1.0 - feather.clamp(0.0, 1.0) }
            }
            Shape::Sky { .. } | Shape::Subject { .. } | Shape::Luminance { .. } | Shape::Color { .. } => Weights::Raster { w: 1, h: 1, v: vec![0.0] },
            Shape::Brush { strokes } => {
                // Soft masks are smooth, so paint them small and read them back with smoothing.
                let k = (RASTER_EDGE / long).min(1.0);
                let (rw, rh) = (((wf * k).round() as usize).max(1), ((hf * k).round() as usize).max(1));
                let mut v = vec![0f32; rw * rh];
                for s in strokes {
                    paint(&mut v, rw, rh, s);
                }
                Weights::Raster { w: rw, h: rh, v }
            }
        }
    }

    /// Coverage at pixel (x, y) of a picture `w` by `h`.
    #[inline]
    pub fn at(&self, x: f32, y: f32, w: u32, h: u32) -> f32 {
        match self {
            Weights::Linear { a, d, inv_len2 } => {
                let t = ((x - a[0]) * d[0] + (y - a[1]) * d[1]) * inv_len2;
                1.0 - smooth(0.0, 1.0, t)
            }
            Weights::Radial { c, rx, ry, sin, cos, inner } => {
                let (dx, dy) = (x - c[0], y - c[1]);
                let (u, v) = (dx * cos + dy * sin, -dx * sin + dy * cos);
                let d = ((u / rx).powi(2) + (v / ry).powi(2)).sqrt();
                1.0 - smooth(inner.min(0.999), 1.0, d)
            }
            Weights::Raster { w: rw, h: rh, v } => {
                // bilinear read
                let fx = (x / w as f32 * *rw as f32 - 0.5).clamp(0.0, *rw as f32 - 1.0);
                let fy = (y / h as f32 * *rh as f32 - 0.5).clamp(0.0, *rh as f32 - 1.0);
                let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
                let (x1, y1) = ((x0 + 1).min(rw - 1), (y0 + 1).min(rh - 1));
                let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                let top = v[y0 * rw + x0] * (1.0 - tx) + v[y0 * rw + x1] * tx;
                let bot = v[y1 * rw + x0] * (1.0 - tx) + v[y1 * rw + x1] * tx;
                top * (1.0 - ty) + bot * ty
            }
        }
    }
}

/// Stamps a stroke into a coverage raster.
fn paint(v: &mut [f32], rw: usize, rh: usize, s: &Stroke) {
    if s.pts.is_empty() {
        return;
    }
    let long = rw.max(rh) as f32;
    let radius = (s.size * long).max(1.0);
    let flow = s.flow.clamp(0.02, 1.0);
    let hard = 1.0 - s.feather.clamp(0.0, 1.0);
    let step = (radius * 0.2).max(0.7);
    let mut stamp = |cx: f32, cy: f32| {
        let (x0, x1) = (((cx - radius).floor().max(0.0)) as usize, ((cx + radius).ceil() as usize).min(rw - 1));
        let (y0, y1) = (((cy - radius).floor().max(0.0)) as usize, ((cy + radius).ceil() as usize).min(rh - 1));
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = (((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt()) / radius;
                if d >= 1.0 {
                    continue;
                }
                let a = (1.0 - smooth(hard.min(0.99), 1.0, d)) * flow;
                let p = &mut v[y * rw + x];
                *p = if s.erase { *p * (1.0 - a) } else { 1.0 - (1.0 - *p) * (1.0 - a) };
            }
        }
    };
    let px = |p: &[f32; 2]| (p[0] * rw as f32, p[1] * rh as f32);
    let (mut lx, mut ly) = px(&s.pts[0]);
    stamp(lx, ly);
    for p in &s.pts[1..] {
        let (x, y) = px(p);
        let dist = ((x - lx).powi(2) + (y - ly).powi(2)).sqrt();
        let n = (dist / step).ceil().max(1.0) as usize;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            stamp(lx + (x - lx) * t, ly + (y - ly) * t);
        }
        (lx, ly) = (x, y);
    }
}

// ---- applying ------------------------------------------------------------------------------------

/// Applies every switched-on mask's adjustments to a finished picture.
pub fn apply_locals(img: &mut RgbaImage, locals: &[Local]) {
    // Masks that find their own area look at the picture as it was before any local change, so an
    // earlier mask (darkening the sky, say) does not move a later one.
    let original = locals.iter().any(|l| l.on && !l.adj.is_zero() && l.shape.from_picture()).then(|| img.clone());
    for l in locals {
        if !l.on || l.adj.is_zero() {
            continue;
        }
        let (w, h) = img.dimensions();
        let weights = match &original {
            Some(o) if l.shape.from_picture() => Weights::for_picture(&l.shape, o),
            _ => Weights::new(&l.shape, w, h),
        };
        let adjusted = develop::color(img, &l.adj.to_edit());
        let (wu, invert) = (w as usize, l.invert);
        img.par_chunks_mut(wu * 4).zip(adjusted.as_raw().par_chunks(wu * 4)).enumerate().for_each(|(y, (row, new))| {
            for x in 0..wu {
                let mut m = weights.at(x as f32 + 0.5, y as f32 + 0.5, w, h);
                if invert {
                    m = 1.0 - m;
                }
                if m <= 0.002 || row[x * 4 + 3] == 0 {
                    continue;
                }
                for c in 0..3 {
                    let (o, n) = (row[x * 4 + c] as f32, new[x * 4 + c] as f32);
                    row[x * 4 + c] = (o + (n - o) * m + 0.5) as u8;
                }
            }
        });
    }
}

/// Heals or clones every spot, in order, on a picture that is already turned and cropped.
pub fn apply_spots(img: &mut RgbaImage, spots: &[Spot]) {
    let (w, h) = img.dimensions();
    let long = w.max(h) as f32;
    for s in spots {
        let (cx, cy) = (s.at[0] * w as f32, s.at[1] * h as f32);
        let (sx, sy) = (s.from[0] * w as f32, s.from[1] * h as f32);
        let r = (s.radius * long).max(1.5);
        let (ox, oy) = (sx - cx, sy - cy);
        let ring = |img: &RgbaImage, x: f32, y: f32| -> [f32; 3] {
            // average of an outer ring around (x, y), skipping transparent pixels
            let mut sum = [0f32; 3];
            let mut n = 0f32;
            for i in 0..16 {
                let a = i as f32 / 16.0 * std::f32::consts::TAU;
                for rr in [1.15f32, 1.4] {
                    let (px, py) = (x + a.cos() * r * rr, y + a.sin() * r * rr);
                    if px < 0.0 || py < 0.0 || px >= w as f32 || py >= h as f32 {
                        continue;
                    }
                    let p = img.get_pixel(px as u32, py as u32).0;
                    if p[3] == 0 {
                        continue;
                    }
                    for c in 0..3 {
                        sum[c] += p[c] as f32;
                    }
                    n += 1.0;
                }
            }
            if n == 0.0 { [0.0; 3] } else { [sum[0] / n, sum[1] / n, sum[2] / n] }
        };
        let shift = if s.heal {
            let (a, b) = (ring(img, cx, cy), ring(img, sx, sy));
            [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
        } else {
            [0.0; 3]
        };
        let hard = 1.0 - s.feather.clamp(0.0, 1.0);
        let (x0, x1) = (((cx - r).floor().max(0.0)) as u32, ((cx + r).ceil() as u32).min(w - 1));
        let (y0, y1) = (((cy - r).floor().max(0.0)) as u32, ((cy + r).ceil() as u32).min(h - 1));
        // Read everything first: the source may overlap the patch.
        let mut writes: Vec<(u32, u32, [u8; 3])> = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / r;
                if d >= 1.0 {
                    continue;
                }
                let m = (1.0 - smooth(hard.min(0.99), 1.0, d)) * s.opacity.clamp(0.0, 1.0);
                if m <= 0.002 {
                    continue;
                }
                let cur = img.get_pixel(x, y).0;
                if cur[3] == 0 {
                    continue;
                }
                let (fx, fy) = (x as f32 + 0.5 + ox, y as f32 + 0.5 + oy);
                if fx < 0.0 || fy < 0.0 || fx >= w as f32 || fy >= h as f32 {
                    continue;
                }
                let src = develop::sample(img, fx, fy);
                if src[3] == 0 {
                    continue;
                }
                let mut o = [0u8; 3];
                for c in 0..3 {
                    let target = (src[c] as f32 + shift[c]).clamp(0.0, 255.0);
                    o[c] = (cur[c] as f32 + (target - cur[c] as f32) * m + 0.5) as u8;
                }
                writes.push((x, y, o));
            }
        }
        for (x, y, o) in writes {
            let a = img.get_pixel(x, y).0[3];
            img.put_pixel(x, y, Rgba([o[0], o[1], o[2], a]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: u32, h: u32, v: u8) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([v, v, v, 255]))
    }

    fn lum(img: &RgbaImage, x: u32, y: u32) -> i32 {
        img.get_pixel(x, y).0[0] as i32
    }

    #[test]
    fn linear_mask_is_full_at_a_none_at_b_and_beyond() {
        let wt = Weights::new(&Shape::Linear { a: [0.5, 0.2], b: [0.5, 0.8] }, 100, 100);
        assert!(wt.at(50.0, 10.0, 100, 100) > 0.99);
        assert!(wt.at(50.0, 90.0, 100, 100) < 0.01);
        let mid = wt.at(50.0, 50.0, 100, 100);
        assert!((mid - 0.5).abs() < 0.05, "{mid}");
    }

    #[test]
    fn radial_mask_is_inside_the_ellipse_only() {
        let sh = Shape::Radial { c: [0.5, 0.5], r: [0.2, 0.1], angle: 0.0, feather: 0.3 };
        let wt = Weights::new(&sh, 200, 100);
        assert!(wt.at(100.0, 50.0, 200, 100) > 0.99);
        assert!(wt.at(100.0 + 0.5 * 200.0 * 0.4, 50.0, 200, 100) < 0.01, "far right");
        // taller than wide would be outside if the angle were ignored: turn it 90 degrees
        let turned = Shape::Radial { c: [0.5, 0.5], r: [0.2, 0.1], angle: 90.0, feather: 0.0 };
        let wt = Weights::new(&turned, 200, 100);
        assert!(wt.at(100.0, 50.0 + 30.0, 200, 100) > 0.99, "40 px tall now");
        assert!(wt.at(100.0 + 30.0, 50.0, 200, 100) < 0.01, "only 20 px wide now");
    }

    #[test]
    fn brush_paints_where_it_went_and_erase_removes_it() {
        let stroke = Stroke { pts: vec![[0.3, 0.5], [0.7, 0.5]], size: 0.08, feather: 0.4, flow: 1.0, erase: false };
        let wt = Weights::new(&Shape::Brush { strokes: vec![stroke.clone()] }, 400, 200);
        assert!(wt.at(200.0, 100.0, 400, 200) > 0.95);
        assert!(wt.at(200.0, 10.0, 400, 200) < 0.01);
        let rub = Stroke { pts: vec![[0.5, 0.5]], erase: true, size: 0.05, ..stroke.clone() };
        let wt = Weights::new(&Shape::Brush { strokes: vec![stroke, rub] }, 400, 200);
        assert!(wt.at(200.0, 100.0, 400, 200) < 0.1);
        assert!(wt.at(130.0, 100.0, 400, 200) > 0.9);
    }

    #[test]
    fn a_local_edit_changes_only_its_area() {
        let mut img = flat(100, 100, 100);
        let mut l = Local::new(Shape::Linear { a: [0.5, 0.0], b: [0.5, 0.5] }, "sky");
        l.adj.exposure = 1.0;
        apply_locals(&mut img, &[l]);
        assert!(lum(&img, 50, 5) > 128, "top is brightened: {}", lum(&img, 50, 5));
        assert_eq!(lum(&img, 50, 90), 100, "bottom untouched");
    }

    #[test]
    fn invert_and_off_work() {
        let mut l = Local::new(Shape::Linear { a: [0.5, 0.0], b: [0.5, 0.5] }, "x");
        l.adj.exposure = 1.0;
        l.invert = true;
        let mut img = flat(100, 100, 100);
        apply_locals(&mut img, &[l.clone()]);
        assert!(lum(&img, 50, 5) <= 101);
        assert!(lum(&img, 50, 90) > 128);
        l.on = false;
        let mut img = flat(100, 100, 100);
        apply_locals(&mut img, &[l]);
        assert_eq!(lum(&img, 50, 90), 100);
    }

    #[test]
    fn clone_copies_and_heal_matches_the_surroundings() {
        // dark left half with a bright speck, bright right half
        let mut img = RgbaImage::from_fn(200, 100, |x, _| if x < 100 { Rgba([60, 60, 60, 255]) } else { Rgba([180, 180, 180, 255]) });
        for y in 48..52 {
            for x in 48..52 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let mut healed = img.clone();
        let spot = Spot { at: [0.25, 0.5], from: [0.2, 0.2], radius: 0.03, feather: 0.3, heal: true, opacity: 1.0 };
        apply_spots(&mut healed, &[spot.clone()]);
        assert!((lum(&healed, 50, 50) - 60).abs() < 8, "speck gone: {}", lum(&healed, 50, 50));
        // clone from the bright half into the dark half shows the bright value; heal pulls it to the dark surroundings
        let far = Spot { from: [0.75, 0.5], ..spot.clone() };
        let mut cloned = img.clone();
        apply_spots(&mut cloned, &[Spot { heal: false, ..far.clone() }]);
        assert!(lum(&cloned, 50, 50) > 150);
        let mut healed2 = img.clone();
        apply_spots(&mut healed2, &[far]);
        assert!((lum(&healed2, 50, 50) - 60).abs() < 25, "{}", lum(&healed2, 50, 50));
        assert_eq!(lum(&healed2, 150, 90), 180, "outside the patch is untouched");
    }

    #[test]
    fn edits_without_locals_still_load() {
        let old = r#"{"exposure":0.5}"#;
        let e: Edit = serde_json::from_str(old).unwrap();
        assert!(e.locals.is_empty() && e.spots.is_empty());
    }
}
