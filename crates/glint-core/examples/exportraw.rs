//! Exports one real photo: `cargo run --release -p glint-core --example exportraw -- <photo> <out dir>`
use glint_core::{Photo, export};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let path = std::path::Path::new(&a[1]);
    let ext = path.extension().unwrap().to_string_lossy().to_lowercase();
    let p = Photo { path: a[1].clone(), name: path.file_name().unwrap().to_string_lossy().into(), raw: glint_core::is_raw_ext(&ext), ext, orientation: 1, edit: std::env::var("EDIT").ok().and_then(|j| serde_json::from_str(&j).ok()), ..Default::default() };
    let s = export::ExportSettings { dir: a[2].clone(), resize: export::Resize::LongEdge(3000), sharpen: export::Sharpen::Standard, watermark: Some(export::Watermark { text: "© Glint test".into(), ..Default::default() }), ..Default::default() };
    let t = std::time::Instant::now();
    let out = export::export_one(&p, &s).unwrap();
    println!("{} in {:?}", out.display(), t.elapsed());
}
