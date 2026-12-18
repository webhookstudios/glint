//! Perspective correction: pull converging lines (a building shot from below, a page photographed
//! at an angle) back to straight. Two sliders, vertical and horizontal, each -100 to 100. The
//! picture keeps its size and is zoomed just enough that no empty corners show.

use crate::develop::bilinear;
use image::{Rgba, RgbaImage};
use rayon::prelude::*;

/// How strong a slider value of 100 is.
const MAX: f32 = 0.4;

fn strengths(v: f32, h: f32) -> (f32, f32) {
    // Positive vertical spreads the top apart (the usual fix for a building shot from below).
    (-(v / 100.0).clamp(-1.0, 1.0) * MAX, -(h / 100.0).clamp(-1.0, 1.0) * MAX)
}

/// The corrected picture, same size as `img`.
pub fn apply(img: &RgbaImage, v: f32, h: f32) -> RgbaImage {
    if v == 0.0 && h == 0.0 {
        return img.clone();
    }
    let (av, ah) = strengths(v, h);
    let z = 1.0 - av.abs() - ah.abs();
    let (w, ht) = img.dimensions();
    let (hw, hh) = (w as f32 / 2.0, ht as f32 / 2.0);
    let mut out = RgbaImage::new(w, ht);
    out.par_chunks_mut(w as usize * 4).enumerate().for_each(|(oy, row)| {
        let vv = (oy as f32 + 0.5 - hh) / hh;
        for ox in 0..w as usize {
            let uu = (ox as f32 + 0.5 - hw) / hw;
            let d = 1.0 + av * vv + ah * uu;
            let (sx, sy) = (hw + z * uu / d * hw, hh + z * vv / d * hh);
            let o = if sx < 0.0 || sy < 0.0 || sx >= w as f32 || sy >= ht as f32 { Rgba([0, 0, 0, 0]) } else { bilinear(img, sx, sy) };
            row[ox * 4..ox * 4 + 4].copy_from_slice(&o.0);
        }
    });
    out
}

/// How much the near-vertical and near-horizontal lines of a picture lean in proportion to how
/// far they are from the middle: (vertical, horizontal). Zero means straight.
fn lean(img: &RgbaImage) -> (f32, f32) {
    let small = crate::develop::small_copy(img);
    let (w, h) = small.dimensions();
    if w < 16 || h < 16 {
        return (0.0, 0.0);
    }
    let g: Vec<f32> = small.pixels().map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).collect();
    let at = |x: u32, y: u32| g[(y * w + x) as usize];
    let (mut nv, mut dv, mut nh, mut dh) = (0f64, 0f64, 0f64, 0f64);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let gx = (at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1)) - (at(x - 1, y - 1) + 2.0 * at(x - 1, y) + at(x - 1, y + 1));
            let gy = (at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1)) - (at(x - 1, y - 1) + 2.0 * at(x, y - 1) + at(x + 1, y - 1));
            let mag = (gx * gx + gy * gy).sqrt();
            if mag < 60.0 {
                continue;
            }
            let (u, v) = ((x as f32 + 0.5 - w as f32 / 2.0) / (w as f32 / 2.0), (y as f32 + 0.5 - h as f32 / 2.0) / (h as f32 / 2.0));
            // Vertical-ish line: the gradient points sideways. dx/dy of the line, in picture-normalized units.
            if gx.abs() > 2.0 * gy.abs() {
                let t = (-gy / gx) * (h as f32 / w as f32);
                if u.abs() > 0.1 {
                    nv += (mag * t * u) as f64;
                    dv += (mag * u * u) as f64;
                }
            } else if gy.abs() > 2.0 * gx.abs() {
                let r = (-gx / gy) * (w as f32 / h as f32);
                if v.abs() > 0.1 {
                    nh += (mag * r * v) as f64;
                    dh += (mag * v * v) as f64;
                }
            }
        }
    }
    let f = |n: f64, d: f64| if d > 1.0 { (n / d) as f32 } else { 0.0 };
    (f(nv, dv), f(nh, dh))
}

/// Settings (vertical, horizontal) that make the lines in the picture as straight as they can
/// be, found by trying and measuring again. Small leans are left alone.
pub fn estimate(img: &RgbaImage) -> (f32, f32) {
    let (mut v, mut h) = (0.0f32, 0.0f32);
    for _ in 0..4 {
        let warped = apply(img, v, h);
        let (lv, lh) = lean(&warped);
        // lean s (per unit) is fixed by a = -s, and a = -slider/100*MAX.
        v = (v + lv / MAX * 100.0 * 0.85).clamp(-100.0, 100.0);
        h = (h + lh / MAX * 100.0 * 0.85).clamp(-100.0, 100.0);
    }
    let keep = |x: f32| if x.abs() < 3.0 { 0.0 } else { x.round() };
    (keep(v), keep(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A building front: dark vertical bars and horizontal floors on white, drawn so the bars
    /// lean together toward the top the way a tall building shot from below does.
    fn converging(w: u32, h: u32, squeeze: f32) -> RgbaImage {
        let sharp = RgbaImage::from_fn(w, h, |x, y| {
            let v = (y as f32 / h as f32) * 2.0 - 1.0;
            let u = (x as f32 / w as f32) * 2.0 - 1.0;
            // At the top (v = -1) everything is pulled toward the middle by `squeeze`.
            let k = 1.0 + squeeze * v;
            let uu = u / k;
            let bar = ((uu * 5.0 + 5.0).floor() as i32 % 2) == 0 && (uu * 5.0 + 5.0).fract() < 0.35;
            let floor = ((v / k * 4.0 + 4.0).fract()) < 0.08;
            if bar || floor { Rgba([30, 30, 30, 255]) } else { Rgba([235, 235, 235, 255]) }
        });
        // Real photos have soft edges; hard stair-steps would hide the lean.
        image::imageops::blur(&sharp, 1.6)
    }

    #[test]
    fn zero_is_a_no_op_and_corners_never_show_empty() {
        let img = converging(120, 90, 0.0);
        assert_eq!(apply(&img, 0.0, 0.0), img);
        for (v, h) in [(80.0, 0.0), (-80.0, 30.0), (60.0, -60.0)] {
            let o = apply(&img, v, h);
            assert!(o.pixels().all(|p| p[3] == 255), "empty area for {v},{h}");
        }
    }

    #[test]
    fn auto_straightens_converging_verticals() {
        let img = converging(480, 360, 0.25);
        let (before, _) = lean(&img);
        assert!(before.abs() > 0.05, "test picture should lean: {before}");
        let (v, _) = estimate(&img);
        assert!(v.abs() > 10.0, "should find a correction: {v}");
        let (after, _) = lean(&apply(&img, v, 0.0));
        assert!(after.abs() < before.abs() * 0.35, "lean {before} -> {after} with v={v}");
    }

    #[test]
    fn a_straight_picture_is_left_alone() {
        let img = converging(480, 360, 0.0);
        assert_eq!(estimate(&img), (0.0, 0.0));
    }
}
