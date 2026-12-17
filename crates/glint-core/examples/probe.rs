// Try the decoders on real files: cargo run --release -p glint-core --example probe -- <file> <out.png>
use std::path::Path;
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = Path::new(&a[1]);
    let ext = p.extension().unwrap().to_string_lossy().to_lowercase();
    let t = Instant::now();
    if glint_core::heic::is_heic_ext(&ext) {
        println!("probe: {:?}", glint_core::heic::probe(p).map(|(d, e)| (d, e.map(|b| b.len()))));
        let img = glint_core::heic::decode(p);
        println!("decode: {:?} in {:?}", img.as_ref().map(|i| (i.width(), i.height())), t.elapsed());
        if let Some(i) = img { i.thumbnail(1600, 1600).save(&a[2]).unwrap(); }
    } else {
        println!("dims: {:?}", glint_core::rawdev::dims(p));
        let t = Instant::now();
        let e = glint_core::rawdev::embedded(p);
        println!("embedded: {:?} in {:?}", e.as_ref().map(|i| (i.width(), i.height())), t.elapsed());
        let t = Instant::now();
        let d = glint_core::rawdev::develop(p);
        println!("develop: {:?} in {:?}", d.as_ref().map(|i| (i.width(), i.height())), t.elapsed());
        if let Some(i) = d { let small = i.thumbnail(1600, 1600).to_rgba8(); let e = glint_core::develop::raw_baseline(&small); println!("baseline {:?}", e.exposure); image::DynamicImage::ImageRgba8(glint_core::develop::render(&small, &e)).to_rgb8().save(&a[2]).unwrap(); }
        if let Some(i) = e { i.thumbnail(1600, 1600).to_rgb8().save(a[2].replace(".png", "-embedded.png")).unwrap(); }
    }
}
