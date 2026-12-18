//! Lens fixes: straighten bowed lines (distortion), remove colored edges caused by the lens
//! (color fringing, both the kind that grows toward the corners and the purple or green halo
//! around bright edges). No lens database: everything is measured from, or set on, the picture.

use crate::develop::{bilinear, rgb_to_hsv};
use image::RgbaImage;
use rayon::prelude::*;

/// Distortion at slider 100 (how far the corners move, as a fraction of the half diagonal).
const DIST_MAX: f32 = 0.3;
/// Color fringing at slider 100: how much red and blue are scaled against green.
const CA_MAX: f32 = 0.004;

fn channel(img: &RgbaImage, x: f32, y: f32, c: usize) -> u8 {
    let (w, h) = img.dimensions();
    if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 {
        return 0;
    }
    bilinear(img, x, y).0[c]
}

/// Distortion (positive pulls bowed-out "barrel" lines straight, negative the other way) and
/// color fringing (red and blue scaled against green). Same size as the input.
pub fn apply(img: &RgbaImage, distortion: f32, ca: f32) -> RgbaImage {
    if distortion == 0.0 && ca == 0.0 {
        return img.clone();
    }
    let k = -(distortion / 100.0).clamp(-1.0, 1.0) * DIST_MAX;
    // Pulling pincushion lines straight reaches outside the picture; zoom in just enough.
    let z = if k > 0.0 { 1.0 / (1.0 + k) } else { 1.0 };
    let c = (ca / 100.0).clamp(-1.0, 1.0) * CA_MAX;
    let (w, h) = img.dimensions();
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let norm = (cx * cx + cy * cy).sqrt();
    let mut out = RgbaImage::new(w, h);
    out.par_chunks_mut(w as usize * 4).enumerate().for_each(|(oy, row)| {
        for ox in 0..w as usize {
            let (dx, dy) = (ox as f32 + 0.5 - cx, oy as f32 + 0.5 - cy);
            let r = (dx * dx + dy * dy).sqrt() / norm;
            let s = z * (1.0 + k * r * r * z * z);
            let at = |scale: f32| (cx + dx * s * scale, cy + dy * s * scale);
            let (gx, gy) = at(1.0);
            let (rx, ry) = at(1.0 + c);
            let (bx, by) = at(1.0 - c);
            if gx < 0.0 || gy < 0.0 || gx >= w as f32 || gy >= h as f32 {
                row[ox * 4..ox * 4 + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let g = bilinear(img, gx, gy).0;
            row[ox * 4..ox * 4 + 4].copy_from_slice(&[channel(img, rx, ry, 0), g[1], channel(img, bx, by, 2), g[3]]);
        }
    });
    out
}

/// The color fringing setting that lines the red and blue edges up with green. Measured on neutral
/// (grey) edges toward the corners, where the lens error is largest. 0 when it finds nothing worth fixing.
pub fn estimate_ca(img: &RgbaImage) -> f32 {
    let long = img.width().max(img.height());
    let big = if long > 1800 { image::imageops::resize(img, (img.width() as f32 * 1800.0 / long as f32) as u32, (img.height() as f32 * 1800.0 / long as f32) as u32, image::imageops::FilterType::Triangle) } else { img.clone() };
    let (w, h) = big.dimensions();
    if w < 64 || h < 64 {
        return 0.0;
    }
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let norm = (cx * cx + cy * cy).sqrt();
    // Edge pixels (strong green gradient) in the outer part of the picture, with near-grey surroundings.
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let g = |x: u32, y: u32| big.get_pixel(x, y)[1] as f32;
    for y in (2..h - 2).step_by(2) {
        for x in (2..w - 2).step_by(2) {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            if (dx * dx + dy * dy).sqrt() / norm < 0.45 {
                continue;
            }
            let gm = (g(x + 1, y) - g(x - 1, y)).abs() + (g(x, y + 1) - g(x, y - 1)).abs();
            if gm < 70.0 {
                continue;
            }
            let p = big.get_pixel(x, y).0;
            let sat = p[0].max(p[1]).max(p[2]) as i32 - p[0].min(p[1]).min(p[2]) as i32;
            if sat > 70 {
                continue;
            }
            pts.push((x as f32, y as f32));
        }
    }
    if pts.len() < 300 {
        return 0.0;
    }
    let cost = |ca: f32| -> f64 {
        let c = ca / 100.0 * CA_MAX;
        let mut sum = 0f64;
        for &(x, y) in &pts {
            let (dx, dy) = (x - cx, y - cy);
            let r = bilinear(&big, cx + dx * (1.0 + c), cy + dy * (1.0 + c)).0[0] as f64;
            let b = bilinear(&big, cx + dx * (1.0 - c), cy + dy * (1.0 - c)).0[2] as f64;
            let gg = bilinear(&big, x, y).0[1] as f64;
            sum += (r - gg).abs() + (b - gg).abs();
        }
        sum / pts.len() as f64
    };
    let mut best = (0.0f32, cost(0.0));
    let mut v = -100.0;
    while v <= 100.0 {
        let c = cost(v);
        if c < best.1 {
            best = (v, c);
        }
        v += 5.0;
    }
    let mut v = best.0 - 4.0;
    while v <= best.0 + 4.0 {
        let c = cost(v);
        if c < best.1 {
            best = (v, c);
        }
        v += 1.0;
    }
    // Only worth it when it clearly helps.
    let none = cost(0.0);
    if best.0.abs() < 3.0 || best.1 > none * 0.92 { 0.0 } else { best.0.round() }
}

/// Fades purple and green halos that sit right next to bright edges (the leftover fringing of
/// fast lenses). Only pixels near strong edges are touched, so real purple flowers and green
/// leaves in the middle of a scene keep their color.
pub fn defringe(img: &mut RgbaImage, amount: f32) {
    let k = (amount / 100.0).clamp(0.0, 1.0);
    if k == 0.0 {
        return;
    }
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w < 8 || h < 8 {
        return;
    }
    let src = img.as_raw().clone();
    let luma = |i: usize| 0.299 * src[i * 4] as f32 + 0.587 * src[i * 4 + 1] as f32 + 0.114 * src[i * 4 + 2] as f32;
    // Edge strength, then widened a few pixels so the halo (next to the edge) is covered.
    let mut edge = vec![0f32; w * h];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            edge[i] = (((luma(i + 1) - luma(i - 1)).abs() + (luma(i + w) - luma(i - w)).abs()) / 70.0).min(1.0);
        }
    }
    let r = 3usize;
    let mut wide = vec![0f32; w * h];
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let (a, b) = (x.saturating_sub(r), (x + r).min(w - 1));
            tmp[y * w + x] = (a..=b).map(|xx| edge[y * w + xx]).fold(0.0, f32::max);
        }
    }
    for y in 0..h {
        let (a, b) = (y.saturating_sub(r), (y + r).min(h - 1));
        for x in 0..w {
            wide[y * w + x] = (a..=b).map(|yy| tmp[yy * w + x]).fold(0.0, f32::max);
        }
    }
    img.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let m = wide[y * w + x];
            if m <= 0.0 || row[x * 4 + 3] == 0 {
                continue;
            }
            let (rr, gg, bb) = (row[x * 4] as f32 / 255.0, row[x * 4 + 1] as f32 / 255.0, row[x * 4 + 2] as f32 / 255.0);
            let (hue, sat, _) = rgb_to_hsv(rr, gg, bb);
            if sat < 0.12 {
                continue;
            }
            // Purple to magenta (halos on the dark side) and yellow-green to green (the light side).
            let purple = ((hue - 250.0) / 20.0).clamp(0.0, 1.0).min(((335.0 - hue) / 20.0).clamp(0.0, 1.0));
            let green = ((hue - 70.0) / 20.0).clamp(0.0, 1.0).min(((165.0 - hue) / 20.0).clamp(0.0, 1.0));
            let wgt = purple.max(green) * m * k;
            if wgt <= 0.0 {
                continue;
            }
            let l = 0.299 * rr + 0.587 * gg + 0.114 * bb;
            for (c, v) in [rr, gg, bb].into_iter().enumerate() {
                row[x * 4 + c] = ((v + (l - v) * wgt) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// A grey scene full of edges (a grid of squares), soft like a photo.
    fn grid(w: u32, h: u32) -> RgbaImage {
        let sharp = RgbaImage::from_fn(w, h, |x, y| if ((x / 24) + (y / 24)) % 2 == 0 { Rgba([225, 225, 225, 255]) } else { Rgba([40, 40, 40, 255]) });
        image::imageops::blur(&sharp, 1.2)
    }

    #[test]
    fn zero_is_a_no_op_and_pincushion_fix_leaves_no_empty_corners() {
        let img = grid(160, 120);
        assert_eq!(apply(&img, 0.0, 0.0), img);
        for d in [-100.0, -40.0, 40.0, 100.0] {
            assert!(apply(&img, d, 0.0).pixels().all(|p| p[3] == 255), "empty area at {d}");
        }
    }

    #[test]
    fn distortion_moves_the_corners_and_keeps_the_middle() {
        let img = grid(200, 200);
        let o = apply(&img, 60.0, 0.0);
        assert_eq!(o.get_pixel(100, 100), img.get_pixel(100, 100));
        let diff = |a: &RgbaImage, b: &RgbaImage, x: u32, y: u32| (a.get_pixel(x, y)[0] as i32 - b.get_pixel(x, y)[0] as i32).abs();
        assert!(diff(&o, &img, 180, 180) > 20 || diff(&o, &img, 185, 175) > 20, "corner should shift");
    }

    #[test]
    fn color_fringing_found_and_removed_on_a_grey_scene() {
        let img = grid(900, 700);
        let broken = apply(&img, 0.0, 70.0);
        let found = estimate_ca(&broken);
        assert!(found < -35.0 && found > -100.0, "should find the opposite of +70: {found}");
        let fixed = apply(&broken, 0.0, found);
        let err = |a: &RgbaImage| a.pixels().map(|p| (p[0] as i32 - p[1] as i32).abs() + (p[2] as i32 - p[1] as i32).abs()).sum::<i32>();
        assert!(err(&fixed) < err(&broken) / 2, "{} vs {}", err(&fixed), err(&broken));
        // A picture with no fringing is left alone.
        assert_eq!(estimate_ca(&img), 0.0);
    }

    #[test]
    fn defringe_greys_halos_at_edges_but_not_far_from_them() {
        // A dark/light edge with a purple halo next to it, and a big purple patch far away.
        let mut img = RgbaImage::from_fn(60, 30, |x, _| if x < 30 { Rgba([20, 20, 20, 255]) } else { Rgba([230, 230, 230, 255]) });
        for y in 0..30 {
            img.put_pixel(31, y, Rgba([170, 90, 200, 255]));
        }
        let mut far = RgbaImage::from_pixel(60, 30, Rgba([170, 90, 200, 255]));
        defringe(&mut img, 100.0);
        defringe(&mut far, 100.0);
        let p = img.get_pixel(31, 10).0;
        assert!((p[0] as i32 - p[1] as i32).abs() < 40 && (p[2] as i32 - p[1] as i32).abs() < 50, "halo should fade: {p:?}");
        assert_eq!(far.get_pixel(30, 15).0, [170, 90, 200, 255], "no edge nearby, so no change");
    }
}
