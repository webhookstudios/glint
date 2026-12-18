// Shows what the self-finding masks pick on a real photo, read-only:
//   cargo run --release -p glint-core --example masks -- <photo> <out.png>
// Left to right: the picture, sky in red, subject in red, brightest third in red.
use glint_core::local::{Shape, Weights};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let img = match glint_core::rawdev::develop_for(std::path::Path::new(&a[1]), 1800) {
        Some(d) => {
            let t = d.thumbnail(900, 900).to_rgba8();
            let base = glint_core::develop::raw_baseline(&t);
            glint_core::develop::render(&t, &base)
        }
        None => image::open(&a[1]).unwrap().thumbnail(900, 900).to_rgba8(),
    };
    let (w, h) = img.dimensions();
    let shapes = [
        Shape::Sky { sensitivity: 0.5, feather: 0.2 },
        Shape::Subject { sensitivity: 0.5, feather: 0.2 },
        Shape::Luminance { lo: 0.65, hi: 1.0, feather: 0.2 },
    ];
    let mut sheet = image::RgbaImage::new(w * 4, h);
    image::imageops::replace(&mut sheet, &img, 0, 0);
    for (k, s) in shapes.iter().enumerate() {
        let t = std::time::Instant::now();
        let wt = Weights::for_picture(s, &img);
        let dt = t.elapsed();
        let mut o = img.clone();
        for y in 0..h {
            for x in 0..w {
                let m = wt.at(x as f32 + 0.5, y as f32 + 0.5, w, h);
                let p = o.get_pixel_mut(x, y);
                for (c, r) in [(0usize, 255.0f32), (1, 40.0), (2, 40.0)] {
                    p[c] = (p[c] as f32 * (1.0 - 0.65 * m) + r * 0.65 * m) as u8;
                }
            }
        }
        println!("{:?} took {:?}", s, dt);
        image::imageops::replace(&mut sheet, &o, (w * (k as u32 + 1)) as i64, 0);
    }
    image::DynamicImage::ImageRgba8(sheet).thumbnail(2000, 600).to_rgb8().save(&a[2]).unwrap();
}
