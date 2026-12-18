// Auto perspective on a picture, written next to a before copy (read-only on the original).
//   cargo run --release -p glint-core --example persp -- <in.jpg> <out.png>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let img = image::open(&a[1]).unwrap().thumbnail(900, 900).to_rgba8();
    let (v, h) = glint_core::persp::estimate(&img);
    println!("vertical {v}, horizontal {h}");
    let after = glint_core::persp::apply(&img, v, h);
    let mut o = image::RgbaImage::new(img.width() * 2, img.height());
    image::imageops::replace(&mut o, &img, 0, 0);
    image::imageops::replace(&mut o, &after, img.width() as i64, 0);
    image::DynamicImage::ImageRgba8(o).to_rgb8().save(&a[2]).unwrap();
}
