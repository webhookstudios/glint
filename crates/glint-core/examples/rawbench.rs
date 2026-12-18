// How close is our RAW development to the camera's own JPEG? (read-only)
//   cargo run --release -p glint-core --example rawbench -- <folder>
// For every NAME.CR2 with a NAME.JPG beside it, compares brightness spread, color and a coarse
// block-by-block difference, then prints the averages.
use glint_core::develop;
fn luma_pcts(img: &image::RgbaImage) -> (f32, f32, f32) {
    let mut l: Vec<f32> = img.pixels().map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).collect();
    l.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let at = |q: f32| l[((l.len() - 1) as f32 * q) as usize];
    (at(0.05), at(0.5), at(0.95))
}
fn sat(img: &image::RgbaImage) -> f32 {
    let mut s = 0.0;
    for p in img.pixels() {
        let (mx, mn) = (p[0].max(p[1]).max(p[2]) as f32, p[0].min(p[1]).min(p[2]) as f32);
        s += (mx - mn) / mx.max(1.0);
    }
    s / (img.width() * img.height()) as f32
}
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cr2"))).collect();
    names.sort();
    let (mut d5, mut d50, mut d95, mut dsat, mut dblk, mut dwb, mut n) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
    for p in names.iter().take(24) {
        let jp = p.with_extension("JPG");
        if !jp.exists() { continue; }
        let Some(raw) = glint_core::rawdev::develop_for(p, 900) else { continue };
        let raw = raw.thumbnail(640, 640).to_rgba8();
        let ours = develop::render(&raw, &develop::raw_baseline(&raw));
        let jpg = image::open(&jp).unwrap().thumbnail(640, 640).to_rgba8();
        let jpg = image::imageops::resize(&jpg, ours.width(), ours.height(), image::imageops::FilterType::Triangle);
        let (a5, a50, a95) = luma_pcts(&ours);
        let (b5, b50, b95) = luma_pcts(&jpg);
        let blk = |im: &image::RgbaImage| image::imageops::resize(im, 48, 32, image::imageops::FilterType::Triangle);
        let (ba, bb) = (blk(&ours), blk(&jpg));
        let mut e = 0f32;
        for (x, y) in ba.pixels().zip(bb.pixels()) {
            for c in 0..3 { e += (x[c] as f32 - y[c] as f32).abs(); }
        }
        e /= (48 * 32 * 3) as f32;
        // overall red/blue balance against green
        let mean = |im: &image::RgbaImage| { let mut s = [0f32; 3]; for q in im.pixels() { for c in 0..3 { s[c] += q[c] as f32; } } let k = (im.width() * im.height()) as f32; [s[0] / k, s[1] / k, s[2] / k] };
        let (ma, mb) = (mean(&ours), mean(&jpg));
        let wb = ((ma[0] / ma[1] - mb[0] / mb[1]).abs() + (ma[2] / ma[1] - mb[2] / mb[1]).abs()) * 100.0;
        println!("{:<14} p5 {:>4.0}/{:<4.0} p50 {:>4.0}/{:<4.0} p95 {:>4.0}/{:<4.0} sat {:.2}/{:.2} blocks {:>5.1} wb {:>4.1}", p.file_stem().unwrap().to_string_lossy(), a5, b5, a50, b50, a95, b95, sat(&ours), sat(&jpg), e, wb);
        d5 += (a5 - b5).abs(); d50 += (a50 - b50).abs(); d95 += (a95 - b95).abs(); dsat += (sat(&ours) - sat(&jpg)).abs(); dblk += e; dwb += wb; n += 1.0;
    }
    println!("AVERAGE over {n}: |p5| {:.1}  |p50| {:.1}  |p95| {:.1}  |sat| {:.3}  blocks {:.1}  wb {:.2}", d5 / n, d50 / n, d95 / n, dsat / n, dblk / n, dwb / n);
}
