//! Masks that find their own area from the picture: sky, subject, a brightness range and a color
//! range. They are worked out with plain image analysis (no downloaded model), on a reduced copy of
//! the picture, and handed back as a soft coverage raster.

use image::{imageops, RgbaImage};
use rayon::prelude::*;

/// A coverage raster, 0 to 1 per pixel.
pub struct Raster {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The picture shrunk to at most `edge` on the long side, as float channels.
struct Small {
    w: usize,
    h: usize,
    r: Vec<f32>,
    g: Vec<f32>,
    b: Vec<f32>,
    y: Vec<f32>,
    /// False where the picture has no pixels (outside a turned picture).
    live: Vec<bool>,
}

impl Small {
    fn new(img: &RgbaImage, edge: u32) -> Small {
        let (w, h) = img.dimensions();
        let long = w.max(h);
        let small = if long > edge {
            let k = edge as f32 / long as f32;
            imageops::resize(img, ((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1), imageops::FilterType::Triangle)
        } else {
            img.clone()
        };
        let (w, h) = (small.width() as usize, small.height() as usize);
        let n = w * h;
        let (mut r, mut g, mut b, mut y, mut live) = (vec![0f32; n], vec![0f32; n], vec![0f32; n], vec![0f32; n], vec![true; n]);
        for (i, p) in small.as_raw().chunks_exact(4).enumerate() {
            r[i] = p[0] as f32 / 255.0;
            g[i] = p[1] as f32 / 255.0;
            b[i] = p[2] as f32 / 255.0;
            y[i] = 0.299 * r[i] + 0.587 * g[i] + 0.114 * b[i];
            live[i] = p[3] > 0;
        }
        Small { w, h, r, g, b, y, live }
    }
}

/// Averages over a (2r+1) square, edges clamped. Two running-sum passes.
fn box_blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    if r == 0 {
        return v.to_vec();
    }
    let mut tmp = vec![0f32; v.len()];
    let norm = 1.0 / (2 * r + 1) as f32;
    tmp.par_chunks_mut(w).zip(v.par_chunks(w)).for_each(|(out, row)| {
        let at = |i: isize| row[i.clamp(0, w as isize - 1) as usize];
        let mut s: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for x in 0..w {
            out[x] = s * norm;
            s += at(x as isize + r as isize + 1) - at(x as isize - r as isize);
        }
    });
    let mut out = vec![0f32; v.len()];
    let cols: Vec<Vec<f32>> = (0..w)
        .into_par_iter()
        .map(|x| {
            let at = |i: isize| tmp[i.clamp(0, h as isize - 1) as usize * w + x];
            let mut s: f32 = (-(r as isize)..=r as isize).map(at).sum();
            let mut col = vec![0f32; h];
            for (y, c) in col.iter_mut().enumerate() {
                *c = s * norm;
                s += at(y as isize + r as isize + 1) - at(y as isize - r as isize);
            }
            col
        })
        .collect();
    for (x, col) in cols.iter().enumerate() {
        for y in 0..h {
            out[y * w + x] = col[y];
        }
    }
    out
}

/// Softens the mask's edge by about `radius` pixels.
fn feather(v: &[f32], w: usize, h: usize, radius: f32) -> Vec<f32> {
    let r = radius.round().max(0.0) as usize;
    if r == 0 {
        return v.to_vec();
    }
    // Two passes of a box blur look close to a smooth blur.
    let a = box_blur(v, w, h, r.div_ceil(2).max(1));
    box_blur(&a, w, h, r.div_ceil(2).max(1))
}

/// Edge-following smoothing: pulls `p` toward the edges of `guide` (a guided filter).
fn guided(guide: &[f32], p: &[f32], w: usize, h: usize, r: usize, eps: f32) -> Vec<f32> {
    let mean_i = box_blur(guide, w, h, r);
    let mean_p = box_blur(p, w, h, r);
    let ip: Vec<f32> = guide.iter().zip(p).map(|(a, b)| a * b).collect();
    let ii: Vec<f32> = guide.iter().map(|a| a * a).collect();
    let corr_ip = box_blur(&ip, w, h, r);
    let corr_ii = box_blur(&ii, w, h, r);
    let n = guide.len();
    let (mut a, mut b) = (vec![0f32; n], vec![0f32; n]);
    for i in 0..n {
        let var = corr_ii[i] - mean_i[i] * mean_i[i];
        let cov = corr_ip[i] - mean_i[i] * mean_p[i];
        a[i] = cov / (var + eps);
        b[i] = mean_p[i] - a[i] * mean_i[i];
    }
    let (ma, mb) = (box_blur(&a, w, h, r), box_blur(&b, w, h, r));
    (0..n).map(|i| (ma[i] * guide[i] + mb[i]).clamp(0.0, 1.0)).collect()
}

fn resize_v(v: &[f32], w: usize, h: usize, nw: usize, nh: usize) -> Vec<f32> {
    let mut out = vec![0f32; nw * nh];
    for y in 0..nh {
        let fy = ((y as f32 + 0.5) / nh as f32 * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0);
        let (y0, ty) = (fy.floor() as usize, fy.fract());
        let y1 = (y0 + 1).min(h - 1);
        for x in 0..nw {
            let fx = ((x as f32 + 0.5) / nw as f32 * w as f32 - 0.5).clamp(0.0, w as f32 - 1.0);
            let (x0, tx) = (fx.floor() as usize, fx.fract());
            let x1 = (x0 + 1).min(w - 1);
            let top = v[y0 * w + x0] * (1.0 - tx) + v[y0 * w + x1] * tx;
            let bot = v[y1 * w + x0] * (1.0 - tx) + v[y1 * w + x1] * tx;
            out[y * nw + x] = top * (1.0 - ty) + bot * ty;
        }
    }
    out
}

fn hue_sat(r: f32, g: f32, b: f32) -> (f32, f32) {
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    if d < 1e-5 {
        return (0.0, 0.0);
    }
    let h = if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, d / mx.max(1e-4))
}

// ---- brightness and color ranges ------------------------------------------------------------------

/// Pixels whose brightness is between `lo` and `hi` (0 to 1), fading over `feather` (0 to 1).
pub fn luminance(img: &RgbaImage, lo: f32, hi: f32, feather_amount: f32) -> Raster {
    let s = Small::new(img, 1600);
    let f = 0.02 + 0.3 * feather_amount.clamp(0.0, 1.0);
    let v = s
        .y
        .iter()
        .zip(&s.live)
        .map(|(y, live)| if !live { 0.0 } else { smooth(lo - f, lo.max(lo - f + 0.001), *y) * (1.0 - smooth(hi, hi + f, *y)) })
        .collect();
    Raster { w: s.w, h: s.h, v }
}

/// Pixels near a hue (degrees), up to `range` degrees either side, and at least about `sat_min`
/// colorful (0 to 1).
pub fn color_range(img: &RgbaImage, hue: f32, range: f32, sat_min: f32, feather_amount: f32) -> Raster {
    let s = Small::new(img, 1600);
    let fe = 0.15 + 0.7 * feather_amount.clamp(0.0, 1.0);
    let range = range.max(1.0);
    let v = (0..s.w * s.h)
        .map(|i| {
            if !s.live[i] || s.y[i] < 0.02 {
                return 0.0;
            }
            let (h, sat) = hue_sat(s.r[i], s.g[i], s.b[i]);
            let d = (h - hue).abs();
            let d = d.min(360.0 - d);
            let wh = 1.0 - smooth(range * (1.0 - fe), range * (1.0 + fe), d);
            let ws = smooth(sat_min * 0.5, sat_min.max(0.02) + 0.02, sat);
            wh * ws
        })
        .collect();
    Raster { w: s.w, h: s.h, v }
}

/// The hue (degrees) and color amount of the picture at a position, for picking a color range.
pub fn pick_hue(img: &RgbaImage, x: f32, y: f32) -> (f32, f32) {
    let (w, h) = img.dimensions();
    let (px, py) = (((x * w as f32) as u32).min(w - 1), ((y * h as f32) as u32).min(h - 1));
    // Average a small neighbourhood so a speck of noise does not decide.
    let (mut r, mut g, mut b, mut n) = (0f32, 0f32, 0f32, 0f32);
    for dy in -2i32..=2 {
        for dx in -2i32..=2 {
            let (qx, qy) = ((px as i32 + dx).clamp(0, w as i32 - 1) as u32, (py as i32 + dy).clamp(0, h as i32 - 1) as u32);
            let p = img.get_pixel(qx, qy).0;
            r += p[0] as f32;
            g += p[1] as f32;
            b += p[2] as f32;
            n += 1.0;
        }
    }
    hue_sat(r / n / 255.0, g / n / 255.0, b / n / 255.0)
}

// ---- sky -------------------------------------------------------------------------------------------

/// Finds the sky: smooth, sky-colored areas (blue, white or grey cloud, warm sunset) that are
/// joined to the top of the picture. `sensitivity` 0 to 1: higher takes in more.
pub fn sky(img: &RgbaImage, sensitivity: f32, feather_amount: f32) -> Raster {
    if let Some(r) = sky_from_model(img, sensitivity, feather_amount) {
        return r;
    }
    let s = Small::new(img, 1024);
    let (w, h) = (s.w, s.h);
    let t = sensitivity.clamp(0.0, 1.0);
    let n = w * h;
    // Edge strength of a lightly blurred brightness, so cloud texture does not stop the search
    // but a roof line or a branch does.
    let yb = box_blur(&s.y, w, h, 2);
    let mut grad = vec![0f32; n];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            let gx = yb[i + 1] - yb[i - 1];
            let gy = yb[i + w] - yb[i - w];
            grad[i] = (gx * gx + gy * gy).sqrt();
        }
    }
    let gthr = 0.020 + 0.060 * t;
    let strict = |i: usize| -> bool {
        let (r, g, b, y) = (s.r[i], s.g[i], s.b[i], s.y[i]);
        let mx = r.max(g).max(b);
        let sat = (mx - r.min(g).min(b)) / (mx + 1e-3);
        let top = (i / w) as f32 / h as f32;
        let blue = b >= r + 0.04 - 0.04 * t && b >= g - 0.03 && y > 0.18;
        let white = sat < 0.10 + 0.12 * t && y > 0.72 - 0.15 * t;
        let warm = y > 0.5 && g - b > 0.05 && r >= g && sat > 0.25 && top < 0.45;
        s.live[i] && (blue || white || warm)
    };
    // Once the search is under way, anything bright enough that changes gently from its neighbour
    // counts: the pale haze near the horizon is still sky.
    let loose = |i: usize| -> bool { strict(i) || (s.live[i] && s.y[i] > 0.32 - 0.1 * t) };
    let mut m = vec![0f32; n];
    let mut stack: Vec<usize> = Vec::new();
    let seed_rows = ((h as f32 * 0.06).ceil() as usize).max(1);
    for y in 0..seed_rows {
        for x in 0..w {
            let i = y * w + x;
            if strict(i) && grad[i] < gthr {
                m[i] = 1.0;
                stack.push(i);
            }
        }
    }
    // A step from one pixel to the next must be a gentle change of color: sky fades smoothly, while
    // the edge of a roof or a wall is a jump.
    let step_max = 0.06 + 0.08 * t;
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        let mut go = |j: usize| {
            if m[j] == 0.0 && grad[j] < gthr && loose(j) {
                let d = (s.r[i] - s.r[j]).abs().max((s.g[i] - s.g[j]).abs()).max((s.b[i] - s.b[j]).abs());
                if d <= step_max {
                    m[j] = 1.0;
                    stack.push(j);
                }
            }
        };
        if x > 0 {
            go(i - 1);
        }
        if x + 1 < w {
            go(i + 1);
        }
        if y > 0 {
            go(i - w);
        }
        if y + 1 < h {
            go(i + w);
        }
    }
    // Cut thin stalks (a pole or a wire that happens to be sky-colored), then keep what is left.
    let eroded: Vec<f32> = box_blur(&m, w, h, 6).iter().map(|v| if *v > 0.97 { 1.0 } else { 0.0 }).collect();
    let opened: Vec<f32> = box_blur(&eroded, w, h, 6).iter().zip(&m).map(|(v, orig)| if *v > 0.03 { *orig } else { 0.0 }).collect();
    // Only what is still joined to the top counts.
    let mut m = vec![0f32; n];
    let mut stack: Vec<usize> = (0..seed_rows * w).filter(|i| opened[*i] > 0.0).collect();
    stack.iter().for_each(|i| m[*i] = 1.0);
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        let mut go = |j: usize| {
            if m[j] == 0.0 && opened[j] > 0.0 {
                m[j] = 1.0;
                stack.push(j);
            }
        };
        if x > 0 {
            go(i - 1);
        }
        if x + 1 < w {
            go(i + 1);
        }
        if y > 0 {
            go(i - w);
        }
        if y + 1 < h {
            go(i + w);
        }
    }
    // Close pinholes (a sky speck behind a thin branch is still sky), then soften the edge.
    let closed: Vec<f32> = box_blur(&m, w, h, 2).iter().map(|v| if *v > 0.35 { 1.0 } else { 0.0 }).collect();
    let both: Vec<f32> = m.iter().zip(&closed).map(|(a, b)| a.max(*b)).collect();
    // Grow a little so no bright fringe is left along the edge of the sky.
    let both: Vec<f32> = box_blur(&both, w, h, 2).iter().map(|v| if *v > 0.04 { 1.0 } else { 0.0 }).collect();
    let long = w.max(h) as f32;
    let mut v = feather(&both, w, h, 1.0 + feather_amount.clamp(0.0, 1.0) * long * 0.02);
    // A sliver is not a sky.
    if both.iter().sum::<f32>() < n as f32 * 0.015 {
        v.iter_mut().for_each(|x| *x = 0.0);
    }
    Raster { w, h, v }
}

// ---- subject ---------------------------------------------------------------------------------------

/// Finds the main thing in the picture. With the subject model downloaded it asks the model;
/// otherwise it looks for what stands out: different in color from the picture's edges, in sharper focus,
/// and nearer the middle. `sensitivity` 0 to 1: higher takes in more.
pub fn subject(img: &RgbaImage, sensitivity: f32, feather_amount: f32) -> Raster {
    if let Some(r) = subject_from_model(img, sensitivity, feather_amount) {
        return r;
    }
    let full = Small::new(img, 768);
    let (fw, fh) = (full.w, full.h);
    let small = Small::new(img, 192);
    let (sw, sh) = (small.w.max(8), small.h.max(8));
    let (sw, sh) = (sw.min(small.w), sh.min(small.h));
    let n = sw * sh;
    let t = sensitivity.clamp(0.0, 1.0);
    // Opponent-style color so brightness and hue count separately.
    let col = |i: usize| -> [f32; 3] { [small.y[i] * 1.0, (small.r[i] - small.g[i]) * 1.5, ((small.r[i] + small.g[i]) * 0.5 - small.b[i]) * 1.5] };
    // Background colors: two clusters among the pixels along the picture's edge.
    let ring = (sw.min(sh) as f32 * 0.08).ceil().max(2.0) as usize;
    let mut border: Vec<[f32; 3]> = Vec::new();
    for y in 0..sh {
        for x in 0..sw {
            if x < ring || y < ring || x + ring >= sw || y + ring >= sh {
                border.push(col(y * sw + x));
            }
        }
    }
    let (lo_c, hi_c) = border.iter().fold((border[0], border[0]), |(lo, hi), c| (if c[0] < lo[0] { *c } else { lo }, if c[0] > hi[0] { *c } else { hi }));
    let mut mu = [lo_c, hi_c];
    let d2 = |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
    for _ in 0..6 {
        let mut sum = [[0f32; 3]; 2];
        let mut cnt = [0f32; 2];
        for c in &border {
            let j = if d2(c, &mu[0]) <= d2(c, &mu[1]) { 0 } else { 1 };
            for i in 0..3 {
                sum[j][i] += c[i];
            }
            cnt[j] += 1.0;
        }
        for j in 0..2 {
            if cnt[j] > 0.0 {
                mu[j] = [sum[j][0] / cnt[j], sum[j][1] / cnt[j], sum[j][2] / cnt[j]];
            }
        }
    }
    let yb = box_blur(&small.y, sw, sh, 1);
    let mut dist = vec![0f32; n];
    let mut focus = vec![0f32; n];
    for y in 0..sh {
        for x in 0..sw {
            let i = y * sw + x;
            let c = col(i);
            dist[i] = d2(&c, &mu[0]).min(d2(&c, &mu[1])).sqrt();
        }
    }
    // Sharpness: how much the brightness changes in a small neighbourhood.
    let sq: Vec<f32> = small.y.iter().map(|v| v * v).collect();
    let (m1, m2) = (box_blur(&small.y, sw, sh, 2), box_blur(&sq, sw, sh, 2));
    for i in 0..n {
        focus[i] = (m2[i] - m1[i] * m1[i]).max(0.0).sqrt();
    }
    let _ = yb;
    let norm = |v: &mut Vec<f32>| {
        let mut sorted = v.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let top = sorted[(sorted.len() as f32 * 0.98) as usize].max(1e-4);
        v.iter_mut().for_each(|x| *x = (*x / top).min(1.0));
    };
    norm(&mut dist);
    norm(&mut focus);
    let mut sal = vec![0f32; n];
    for y in 0..sh {
        for x in 0..sw {
            let (dx, dy) = (x as f32 / sw as f32 - 0.5, y as f32 / sh as f32 - 0.5);
            let center = (-(dx * dx + dy * dy) / (2.0 * 0.40 * 0.40)).exp();
            let i = y * sw + x;
            sal[i] = (0.65 * dist[i] + 0.35 * focus[i]) * (0.35 + 0.65 * center);
        }
    }
    let sal = box_blur(&sal, sw, sh, 2);
    // Otsu threshold on the saliency histogram.
    let mut hist = [0f32; 64];
    let mx = sal.iter().cloned().fold(1e-4, f32::max);
    for v in &sal {
        hist[((v / mx * 63.0) as usize).min(63)] += 1.0;
    }
    let total: f32 = hist.iter().sum();
    let sum_all: f32 = hist.iter().enumerate().map(|(i, c)| i as f32 * c).sum();
    let (mut wb, mut sb, mut best, mut bt) = (0f32, 0f32, -1f32, 0usize);
    for (i, c) in hist.iter().enumerate() {
        wb += c;
        if wb == 0.0 || wb == total {
            continue;
        }
        sb += i as f32 * c;
        let (mb, mf) = (sb / wb, (sum_all - sb) / (total - wb));
        let between = wb * (total - wb) * (mb - mf).powi(2);
        if between > best {
            best = between;
            bt = i;
        }
    }
    let thr = (bt as f32 + 1.0) / 63.0 * mx * (1.35 - 0.7 * t);
    let bin: Vec<bool> = sal.iter().map(|v| *v > thr).collect();
    // Keep the connected pieces that carry most of the saliency.
    let mut label = vec![0usize; n];
    let mut weights: Vec<f32> = vec![0.0];
    for start in 0..n {
        if !bin[start] || label[start] != 0 {
            continue;
        }
        let id = weights.len();
        weights.push(0.0);
        let mut stack = vec![start];
        label[start] = id;
        while let Some(i) = stack.pop() {
            weights[id] += sal[i];
            let (x, y) = (i % sw, i / sw);
            let mut go = |j: usize| {
                if bin[j] && label[j] == 0 {
                    label[j] = id;
                    stack.push(j);
                }
            };
            if x > 0 {
                go(i - 1);
            }
            if x + 1 < sw {
                go(i + 1);
            }
            if y > 0 {
                go(i - sw);
            }
            if y + 1 < sh {
                go(i + sw);
            }
        }
    }
    let best_w = weights.iter().cloned().fold(0.0, f32::max);
    let mut keep: Vec<f32> = label.iter().map(|l| if *l > 0 && weights[*l] >= best_w * 0.35 { 1.0 } else { 0.0 }).collect();
    // Fill holes: background that does not reach the picture's edge is inside the subject.
    let mut outside = vec![false; n];
    let mut stack = Vec::new();
    for x in 0..sw {
        for y in [0, sh - 1] {
            stack.push(y * sw + x);
        }
    }
    for y in 0..sh {
        for x in [0, sw - 1] {
            stack.push(y * sw + x);
        }
    }
    while let Some(i) = stack.pop() {
        if outside[i] || keep[i] > 0.0 {
            continue;
        }
        outside[i] = true;
        let (x, y) = (i % sw, i / sw);
        if x > 0 {
            stack.push(i - 1);
        }
        if x + 1 < sw {
            stack.push(i + 1);
        }
        if y > 0 {
            stack.push(i - sw);
        }
        if y + 1 < sh {
            stack.push(i + sw);
        }
    }
    for i in 0..n {
        if !outside[i] {
            keep[i] = 1.0;
        }
    }
    // Up to a larger size and let the edges of the real picture shape the mask.
    let rough = resize_v(&box_blur(&keep, sw, sh, 1), sw, sh, fw, fh);
    finish_subject(&full, rough, feather_amount)
}

/// Lets the edges of the real picture shape a rough mask, softens it and gives it a crisp edge.
fn finish_subject(full: &Small, rough: Vec<f32>, feather_amount: f32) -> Raster {
    let (fw, fh) = (full.w, full.h);
    let r = ((fw.max(fh) as f32) * 0.012).round().max(3.0) as usize;
    let snapped = guided(&full.y, &rough, fw, fh, r, 0.004);
    let v = feather(&snapped, fw, fh, feather_amount.clamp(0.0, 1.0) * fw.max(fh) as f32 * 0.02);
    // A touch of contrast so the edge is crisp but not hard.
    let v = v.iter().map(|x| smooth(0.25, 0.75, *x)).collect();
    Raster { w: fw, h: fh, v }
}

/// The sky as the downloaded scene model sees it, when it is installed.
fn sky_from_model(img: &RgbaImage, sensitivity: f32, feather_amount: f32) -> Option<Raster> {
    let scene = crate::ai::scene(img)?;
    let full = Small::new(img, 768);
    let mid = 0.62 - 0.4 * sensitivity.clamp(0.0, 1.0);
    let soft: Vec<f32> = scene.sky().iter().map(|p| smooth(mid - 0.2, mid + 0.2, *p)).collect();
    let rough = resize_v(&soft, scene.w, scene.h, full.w, full.h);
    Some(finish_subject(&full, rough, feather_amount))
}

/// The subject as the downloaded model sees it, when it is installed.
fn subject_from_model(img: &RgbaImage, sensitivity: f32, feather_amount: f32) -> Option<Raster> {
    let full = Small::new(img, 768);
    // More sensitive takes in more: the cut-off moves down as sensitivity goes up.
    let mid = 0.62 - 0.4 * sensitivity.clamp(0.0, 1.0);
    let soften = |v: &[f32]| -> Vec<f32> { v.iter().map(|p| smooth(mid - 0.2, mid + 0.2, *p)).collect() };
    // With the scene model installed, people in the picture are the subject: it outlines them
    // far better than a general finder (which also takes in nearby buildings and furniture).
    if let Some(sc) = crate::ai::installed(&crate::ai::SCENE).then(|| crate::ai::scene(img)).flatten() {
        let share = people_share(sc.person());
        if share > BIG_PEOPLE {
            return Some(finish_subject(&full, resize_v(&soften(sc.person()), sc.w, sc.h, full.w, full.h), feather_amount));
        }
        if share > SOME_PEOPLE
            && let Some(general) = crate::ai::subject_map(img)
        {
            // People are small in the picture: they and whatever else stands out (a dog, a bike).
            let side = crate::ai::side();
            let person = resize_v(&soften(sc.person()), sc.w, sc.h, side, side);
            let both: Vec<f32> = soften(&general).iter().zip(&person).map(|(a, b)| a.max(*b)).collect();
            return Some(finish_subject(&full, resize_v(&both, side, side, full.w, full.h), feather_amount));
        }
        if share > SOME_PEOPLE {
            return Some(finish_subject(&full, resize_v(&soften(sc.person()), sc.w, sc.h, full.w, full.h), feather_amount));
        }
    }
    let probs = crate::ai::subject_map(img)?;
    let side = crate::ai::side();
    Some(finish_subject(&full, resize_v(&soften(&probs), side, side, full.w, full.h), feather_amount))
}

/// How much of the picture is clearly a person, 0 to 1.
fn people_share(person: &[f32]) -> f32 {
    if person.is_empty() {
        return 0.0;
    }
    person.iter().filter(|p| **p > 0.5).count() as f32 / person.len() as f32
}

/// Above this share of the picture, people alone are the subject (portraits, groups).
const BIG_PEOPLE: f32 = 0.15;
/// Above this, people count but other things that stand out may be the subject too. Below it
/// the model's "people" are mostly specks and mistakes (a hand on a tablet, a far crowd).
const SOME_PEOPLE: f32 = 0.03;

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    /// Blue sky over dark ground, with a red box standing in the middle of the ground.
    fn scene() -> RgbaImage {
        RgbaImage::from_fn(300, 200, |x, y| {
            if y < 90 {
                let t = y as f32 / 90.0;
                Rgba([(90.0 + 60.0 * t) as u8, (150.0 + 50.0 * t) as u8, (225.0 - 10.0 * t) as u8, 255])
            } else if (110..190).contains(&x) && (110..180).contains(&y) {
                Rgba([200, 40, 40, 255])
            } else {
                Rgba([60 + (x % 7) as u8, 90 + (y % 5) as u8, 50, 255])
            }
        })
    }

    fn mean_in(r: &Raster, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
        let (mut s, mut n) = (0.0, 0.0);
        for y in (y0 * r.h as f32) as usize..(y1 * r.h as f32) as usize {
            for x in (x0 * r.w as f32) as usize..(x1 * r.w as f32) as usize {
                s += r.v[y * r.w + x];
                n += 1.0;
            }
        }
        s / n
    }

    #[test]
    fn sky_is_found_and_the_ground_is_not() {
        let r = sky(&scene(), 0.5, 0.2);
        assert!(mean_in(&r, 0.05, 0.05, 0.95, 0.35) > 0.9, "sky {}", mean_in(&r, 0.05, 0.05, 0.95, 0.35));
        assert!(mean_in(&r, 0.05, 0.6, 0.95, 0.95) < 0.05);
    }

    #[test]
    fn a_picture_with_no_sky_gets_an_empty_mask() {
        let ground = RgbaImage::from_pixel(200, 120, Rgba([70, 100, 50, 255]));
        let r = sky(&ground, 0.5, 0.2);
        assert!(r.v.iter().all(|v| *v < 0.05));
    }

    #[test]
    fn people_count_only_when_they_fill_a_real_part_of_the_picture() {
        let mut v = vec![0.0f32; 1000];
        assert!(people_share(&v) < SOME_PEOPLE);
        v[..25].iter_mut().for_each(|x| *x = 0.9);
        assert!(people_share(&v) < SOME_PEOPLE, "a speck is not a person");
        v[..60].iter_mut().for_each(|x| *x = 0.9);
        assert!(people_share(&v) > SOME_PEOPLE && people_share(&v) < BIG_PEOPLE);
        v[..300].iter_mut().for_each(|x| *x = 0.9);
        assert!(people_share(&v) > BIG_PEOPLE);
        assert_eq!(people_share(&[]), 0.0);
    }

    #[test]
    fn subject_is_the_box() {
        let r = subject(&scene(), 0.5, 0.2);
        assert!(mean_in(&r, 0.4, 0.62, 0.6, 0.85) > 0.7, "inside {}", mean_in(&r, 0.4, 0.62, 0.6, 0.85));
        assert!(mean_in(&r, 0.05, 0.05, 0.3, 0.3) < 0.3, "outside {}", mean_in(&r, 0.05, 0.05, 0.3, 0.3));
    }

    #[test]
    fn brightness_range_picks_the_bright_part() {
        let img = RgbaImage::from_fn(100, 100, |x, _| if x < 50 { Rgba([20, 20, 20, 255]) } else { Rgba([230, 230, 230, 255]) });
        let r = luminance(&img, 0.6, 1.0, 0.1);
        assert!(mean_in(&r, 0.6, 0.0, 0.95, 1.0) > 0.95);
        assert!(mean_in(&r, 0.05, 0.0, 0.4, 1.0) < 0.02);
    }

    #[test]
    fn color_range_picks_the_red_box() {
        let (hue, sat) = pick_hue(&scene(), 0.5, 0.75);
        assert!(hue < 10.0 || hue > 350.0, "hue {hue}");
        assert!(sat > 0.5);
        let r = color_range(&scene(), hue, 25.0, 0.4, 0.3);
        assert!(mean_in(&r, 0.4, 0.62, 0.6, 0.85) > 0.9);
        assert!(mean_in(&r, 0.05, 0.05, 0.3, 0.3) < 0.05);
    }

    #[test]
    fn a_sky_mask_edit_changes_only_the_sky() {
        use crate::local::{apply_locals, Local, Shape};
        let img = scene();
        let mut out = img.clone();
        let mut l = Local::new(Shape::Sky { sensitivity: 0.5, feather: 0.2 }, "Sky 1");
        l.adj.exposure = -1.0;
        apply_locals(&mut out, &[l]);
        let (a, b) = (img.get_pixel(150, 20).0, out.get_pixel(150, 20).0);
        assert!(b[2] < a[2] - 40, "sky should darken: {a:?} -> {b:?}");
        assert_eq!(img.get_pixel(20, 190).0, out.get_pixel(20, 190).0);
        assert_eq!(img.get_pixel(150, 140).0, out.get_pixel(150, 140).0);
    }
}
