// What color fringing does the estimator find in these pictures? (read-only)
fn main() {
    for f in std::env::args().skip(1) {
        let p = std::path::Path::new(&f);
        let img = if f.to_lowercase().ends_with(".cr2") { glint_core::rawdev::develop_for(p, 2600).map(|i| i.to_rgba8()) } else { image::open(p).map(|i| i.to_rgba8()).ok() };
        match img {
            Some(i) => println!("{f}: ca {}", glint_core::lens::estimate_ca(&i)),
            None => println!("{f}: unreadable"),
        }
    }
}
