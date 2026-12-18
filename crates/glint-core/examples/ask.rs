//! Asks a local model about real photos: `cargo run --release -p glint-core --example ask -- <model> <question> <photo>...`
use glint_core::{Photo, assistant::*};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let photos: Vec<Photo> = a[3..].iter().enumerate().map(|(i, f)| Photo { id: i as i64 + 1, path: f.clone(), name: std::path::Path::new(f).file_name().unwrap().to_string_lossy().into(), raw: glint_core::is_raw_ext(f.rsplit('.').next().unwrap_or("")), ext: f.rsplit('.').next().unwrap_or("").to_lowercase(), orientation: 1, ..Default::default() }).collect();
    let sel = photos.iter().map(|p| p.id).collect();
    let job = start(Service::new("local", "", &a[1]), None, vec![serde_json::json!({"role":"user","content":a[2]})], photos, sel);
    while let Ok(e) = job.events.recv_timeout(std::time::Duration::from_secs(240)) {
        match e {
            Event::Reply(t) => println!("REPLY: {t}"),
            Event::Proposal(p) => { println!("PROPOSAL: {}", p.summary); for s in &p.steps { println!("  {}", s.describe()); } let _ = job.decide.send(false); }
            Event::Note(n) => println!("NOTE: {n}"),
            Event::Failed(e) => { println!("FAILED: {e}"); break }
            Event::Done(_) => break,
            Event::Usage(u) => println!("usage {u:?}"),
        }
    }
}
