// What do the white balance helpers say about a RAW picture? (read-only)
//   cargo run --release -p glint-core --example rawwb -- <file.CR2> <x> <y>
use glint_core::develop;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let img = glint_core::rawdev::develop_for(std::path::Path::new(&a[1]), 1200).unwrap().thumbnail(800, 800).to_rgba8();
    let (x, y): (f32, f32) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    println!("auto white balance: {:?}", develop::auto_white_balance(&img));
    println!("eyedropper at ({x},{y}): {:?}", develop::white_balance_at(&img, x, y));
    let mut o = image::RgbaImage::new(img.width() * 3, img.height());
    for (k, t) in [-40.0f32, 0.0, 40.0].iter().enumerate() {
        let r = develop::render(&img, &develop::Edit { temp: *t, ..Default::default() });
        image::imageops::replace(&mut o, &r, (k as u32 * img.width()) as i64, 0);
    }
    image::DynamicImage::ImageRgba8(o).thumbnail(1800, 600).to_rgb8().save("/tmp/claude-1000/s/241906102186/scratchpad/r/wb.png").unwrap();
}
