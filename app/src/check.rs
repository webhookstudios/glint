//! `glint --self-check`: a quick end-to-end test on a throwaway library.

use std::sync::atomic::AtomicBool;

use glint_core::settings::Paths;
use glint_core::{Catalog, Filter, Scope, import, thumbs};

pub fn run() -> i32 {
    let root = std::env::temp_dir().join(format!("glint-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let photos = root.join("photos/Trip");
    let paths = Paths::under(&root.join("profile"));
    let result = (|| -> Result<(), String> {
        std::fs::create_dir_all(&photos).map_err(|e| e.to_string())?;
        for i in 0..6u32 {
            image::RgbImage::from_fn(300 + i * 20, 200, |x, y| image::Rgb([(x % 255) as u8, (y % 255) as u8, (i * 40) as u8])).save(photos.join(format!("img{i}.jpg"))).map_err(|e| e.to_string())?;
        }
        let sum = import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {})?;
        ok(sum.added == 6, "imports six photos")?;
        let cat = Catalog::open(&paths.catalog_file()).map_err(|e| e.to_string())?;
        let all = cat.query(&Filter::default());
        ok(all.len() == 6, "catalog lists them")?;
        cat.set_rating(&[all[0].id, all[1].id], 4);
        ok(cat.query(&Filter { min_rating: 4, ..Default::default() }).len() == 2, "rating filter")?;
        let a = cat.create_album("Best").ok_or("album")?;
        cat.add_to_album(a, &[all[0].id]);
        ok(cat.query(&Filter { scope: Scope::Album(a), ..Default::default() }).len() == 1, "album")?;
        ok(cat.query(&Filter { text: "img3".into(), ..Default::default() }).len() == 1, "search")?;
        let t = thumbs::load_thumb(&paths.cache, &all[0]).ok_or("thumbnail")?;
        ok(t.width().max(t.height()) <= thumbs::THUMB_EDGE, "thumbnail size")?;
        ok(thumbs::load_preview(&all[0], 200).is_some(), "preview")?;
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&root);
    match result {
        Ok(()) => {
            println!("Glint self-check: all good");
            0
        }
        Err(e) => {
            eprintln!("Glint self-check failed: {e}");
            1
        }
    }
}

fn ok(cond: bool, what: &str) -> Result<(), String> {
    println!("{} {what}", if cond { "ok  " } else { "FAIL" });
    if cond { Ok(()) } else { Err(what.to_string()) }
}
