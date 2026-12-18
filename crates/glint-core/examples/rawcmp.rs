// Compares our RAW development with the JPEG the camera saved beside it (read-only):
//   cargo run --release -p glint-core --example rawcmp -- <file.CR2> <file.JPG> <out.png>
// Left: our development with the automatic starting look. Right: the camera's JPEG.
use glint_core::develop;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let raw = glint_core::rawdev::develop_for(std::path::Path::new(&a[1]), 1200).unwrap().thumbnail(800, 800).to_rgba8();
    let jpg = image::open(&a[2]).unwrap().thumbnail(800, 800).to_rgba8();
    let base = develop::raw_baseline(&raw);
    let ours = develop::render(&raw, &base);
    let stats = |img: &image::RgbaImage| {
        let (mut s, mut n) = ([0f64; 3], 0f64);
        for p in img.pixels() {
            for c in 0..3 { s[c] += p[c] as f64; }
            n += 1.0;
        }
        let m = [s[0] / n, s[1] / n, s[2] / n];
        let mut sat = 0f64;
        for p in img.pixels() {
            let (mx, mn) = (p[0].max(p[1]).max(p[2]) as f64, p[0].min(p[1]).min(p[2]) as f64);
            sat += (mx - mn) / mx.max(1.0);
        }
        (m, sat / n)
    };
    let (mo, so) = stats(&ours);
    let (mj, sj) = stats(&jpg);
    println!("ours  mean RGB {:.0} {:.0} {:.0}  sat {:.3}   baseline exp {:.2} contrast {:.0}", mo[0], mo[1], mo[2], so, base.exposure, base.contrast);
    println!("jpeg  mean RGB {:.0} {:.0} {:.0}  sat {:.3}", mj[0], mj[1], mj[2], sj);
    let (w, h) = (ours.width().min(jpg.width()), ours.height().min(jpg.height()));
    let mut sheet = image::RgbaImage::new(w * 2, h);
    image::imageops::replace(&mut sheet, &image::imageops::resize(&ours, w, h, image::imageops::FilterType::Triangle), 0, 0);
    image::imageops::replace(&mut sheet, &image::imageops::resize(&jpg, w, h, image::imageops::FilterType::Triangle), w as i64, 0);
    image::DynamicImage::ImageRgba8(sheet).to_rgb8().save(&a[3]).unwrap();
}
