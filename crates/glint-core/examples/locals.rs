// Look at local edits on a real photo: cargo run --release -p glint-core --example locals -- <file> <out.png>
use glint_core::develop::{self, Edit};
use glint_core::local::{Local, Shape, Spot, Stroke};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let img = glint_core::rawdev::develop_for(std::path::Path::new(&a[1]), 1800).unwrap().thumbnail(1600, 1600).to_rgba8();
    let base = develop::raw_baseline(&img);
    let mut sky = Local::new(Shape::Linear { a: [0.5, 0.0], b: [0.5, 0.45] }, "sky");
    sky.adj.exposure = -0.8;
    sky.adj.temp = -25.0;
    let mut face = Local::new(Shape::Radial { c: [0.25, 0.42], r: [0.14, 0.18], angle: 0.0, feather: 0.7 }, "face");
    face.adj.exposure = 0.5;
    face.adj.shadows = 30.0;
    let mut paint = Local::new(Shape::Brush { strokes: vec![Stroke { pts: vec![[0.66, 0.62], [0.7, 0.7], [0.72, 0.78]], size: 0.05, feather: 0.7, flow: 1.0, erase: false }] }, "arm");
    paint.adj.saturation = -80.0;
    paint.adj.exposure = -0.4;
    let e = Edit { locals: vec![sky, face, paint], spots: vec![Spot { at: [0.495, 0.455], from: [0.56, 0.5], radius: 0.012, feather: 0.4, heal: true, opacity: 1.0 }], ..base.clone() };
    let t = std::time::Instant::now();
    let out = develop::render(&img, &e);
    println!("render with locals {:?}", t.elapsed());
    let plain = develop::render(&img, &base);
    let mut both = image::RgbaImage::new(out.width() * 2, out.height());
    image::imageops::replace(&mut both, &plain, 0, 0);
    image::imageops::replace(&mut both, &out, out.width() as i64, 0);
    image::DynamicImage::ImageRgba8(both).thumbnail(1800, 1200).to_rgb8().save(&a[2]).unwrap();
}
