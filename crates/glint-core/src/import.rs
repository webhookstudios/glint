//! Bringing photos into the catalog: walk a folder, read each photo's details, add the new ones.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;
use walkdir::WalkDir;

use crate::catalog::{Catalog, Photo};
use crate::{is_raw_ext, is_supported_ext, meta};

#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub added: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub added: usize,
    /// Already in the catalog.
    pub known: usize,
    /// Could not be read.
    pub failed: usize,
    pub cancelled: bool,
}

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Every supported photo under `root` (or `root` itself when it is a photo), skipping hidden
/// folders. Sorted by path so imports are repeatable.
pub fn scan(root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && is_supported_ext(&ext_of(e.path())))
        .map(|e| e.into_path())
        .collect();
    out.sort();
    out
}

/// Reads one photo's file details and EXIF. None when the file cannot be read at all.
pub fn read_photo(path: &Path, batch: i64) -> Option<Photo> {
    let fs = std::fs::metadata(path).ok()?;
    let ext = ext_of(path);
    let raw = is_raw_ext(&ext);
    let mtime = fs.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
    let heic = crate::heic::is_heic_ext(&ext);
    let mut m;
    if heic {
        let ((w, h), exif) = crate::heic::probe(path)?;
        m = exif.map(|b| meta::read_bytes(&b)).unwrap_or_default();
        (m.width, m.height) = (w, h);
        // The decoder already turns these pictures upright.
        m.orientation = 1;
    } else if raw {
        m = meta::read(path);
        if let Some((w, h)) = crate::rawdev::dims(path) {
            (m.width, m.height) = (w, h);
        } else if m.width == 0 {
            return None;
        }
    } else {
        m = meta::read(path);
        match image::image_dimensions(path) {
            Ok((w, h)) => (m.width, m.height) = (w, h),
            Err(_) => return None,
        }
    }
    Some(Photo {
        path: path.to_string_lossy().into_owned(),
        folder: path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        name: path.file_name()?.to_string_lossy().into_owned(),
        ext,
        size: fs.len() as i64,
        mtime,
        taken: if m.taken > 0 { m.taken } else { mtime },
        width: m.width,
        height: m.height,
        camera: m.camera,
        lens: m.lens,
        iso: m.iso,
        aperture: m.aperture,
        shutter: m.shutter,
        focal: m.focal,
        orientation: m.orientation.max(1),
        gps: m.gps,
        raw,
        batch,
        ..Default::default()
    })
}

/// Imports a folder (or one file) into the catalog file at `catalog_file`. Safe to run on a
/// background thread while the app reads the same catalog. `progress` is called after every
/// small batch.
pub fn import_path(catalog_file: &Path, root: &Path, cancel: &AtomicBool, mut progress: impl FnMut(Progress)) -> Result<Summary, String> {
    let cat = Catalog::open(catalog_file).map_err(|e| e.to_string())?;
    let all = scan(root);
    let mut sum = Summary::default();
    let fresh: Vec<PathBuf> = all.into_iter().filter(|p| !cat.has_path(&p.to_string_lossy())).collect();
    let total = fresh.len();
    let batch = cat.next_batch();
    let mut prog = Progress { total, ..Default::default() };
    progress(prog.clone());
    for chunk in fresh.chunks(48) {
        if cancel.load(Ordering::Relaxed) {
            sum.cancelled = true;
            break;
        }
        let photos: Vec<Option<Photo>> = chunk.par_iter().map(|p| read_photo(p, batch)).collect();
        cat.begin().map_err(|e| e.to_string())?;
        for p in photos {
            match p {
                Some(p) => match cat.insert(&p) {
                    Ok(Some(_)) => sum.added += 1,
                    Ok(None) => sum.known += 1,
                    Err(_) => sum.failed += 1,
                },
                None => sum.failed += 1,
            }
        }
        cat.commit().map_err(|e| e.to_string())?;
        prog.done += chunk.len();
        prog.added = sum.added;
        progress(prog.clone());
    }
    Ok(sum)
}

/// Brings in photos that appeared in the watched folders since the last look. Files changed in
/// the last few seconds are left for next time, so a photo still being copied is not read half
/// done. Returns how many were added.
pub fn import_new(catalog_file: &Path, roots: &[PathBuf]) -> Result<usize, String> {
    let cat = Catalog::open(catalog_file).map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now();
    let settled = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|age| age.as_secs() >= SETTLE_SECS);
    let mut fresh: Vec<PathBuf> = Vec::new();
    for r in roots.iter().filter(|r| r.is_dir()) {
        fresh.extend(scan(r).into_iter().filter(|p| !cat.has_path(&p.to_string_lossy()) && settled(p)));
    }
    fresh.sort();
    fresh.dedup();
    if fresh.is_empty() {
        return Ok(0);
    }
    let batch = cat.next_batch();
    let mut added = 0;
    for chunk in fresh.chunks(48) {
        let photos: Vec<Option<Photo>> = chunk.par_iter().map(|p| read_photo(p, batch)).collect();
        cat.begin().map_err(|e| e.to_string())?;
        for p in photos.into_iter().flatten() {
            if matches!(cat.insert(&p), Ok(Some(_))) {
                added += 1;
            }
        }
        cat.commit().map_err(|e| e.to_string())?;
    }
    Ok(added)
}

/// A new file must have been left alone this long before it is imported.
const SETTLE_SECS: u64 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    pub fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("glint-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_img(path: &Path, w: u32, h: u32) {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 90]));
        img.save(path).unwrap();
    }

    #[test]
    fn watching_brings_in_only_new_settled_photos() {
        let d = temp("watch");
        let photos = d.join("photos");
        std::fs::create_dir_all(&photos).unwrap();
        let db = d.join("catalog.db");
        let make = |n: &str| image::RgbImage::from_fn(30, 20, |x, y| image::Rgb([x as u8, y as u8, 7])).save(photos.join(n)).unwrap();
        let age = |n: &str, secs: u64| {
            let f = std::fs::OpenOptions::new().write(true).open(photos.join(n)).unwrap();
            f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(secs)).unwrap();
        };
        let roots = vec![photos.clone(), d.join("not-there")];
        make("a.png");
        age("a.png", 60);
        assert_eq!(import_new(&db, &roots).unwrap(), 1);
        assert_eq!(import_new(&db, &roots).unwrap(), 0, "nothing new the second time");
        // A file that has only just appeared may still be being copied: wait for it.
        make("b.png");
        assert_eq!(import_new(&db, &roots).unwrap(), 0);
        age("b.png", 30);
        assert_eq!(import_new(&db, &roots).unwrap(), 1);
        std::fs::write(photos.join("notes.txt"), "x").unwrap();
        assert_eq!(import_new(&db, &roots).unwrap(), 0, "only photos");
        assert_eq!(Catalog::open(&db).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn imports_pictures_once_and_skips_junk() {
        let root = temp("import");
        std::fs::create_dir_all(root.join("trip/day1")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        write_img(&root.join("trip/a.jpg"), 40, 30);
        write_img(&root.join("trip/day1/b.PNG"), 20, 20);
        write_img(&root.join(".hidden/c.jpg"), 8, 8);
        std::fs::write(root.join("notes.txt"), "x").unwrap();
        std::fs::write(root.join("trip/broken.jpg"), "not a picture").unwrap();
        std::fs::write(root.join("trip/shot.nef"), "raw-ish").unwrap();
        assert_eq!(scan(&root).len(), 4);

        let db = root.join("lib/catalog.db");
        let cancel = AtomicBool::new(false);
        let mut last = Progress::default();
        let s = import_path(&db, &root, &cancel, |p| last = p).unwrap();
        assert_eq!((s.added, s.failed), (2, 2), "two good pictures; the broken jpg and the fake RAW file fail");
        assert_eq!((last.done, last.total), (4, 4));
        let again = import_path(&db, &root, &cancel, |_| {}).unwrap();
        assert_eq!(again.added, 0);

        let cat = Catalog::open(&db).unwrap();
        let photos = cat.query(&Default::default());
        assert_eq!(photos.len(), 2);
        let a = photos.iter().find(|p| p.name == "a.jpg").unwrap();
        assert_eq!((a.width, a.height), (40, 30));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_stops_early() {
        let root = temp("cancel");
        write_img(&root.join("a.jpg"), 4, 4);
        let cancel = AtomicBool::new(true);
        let s = import_path(&root.join("c.db"), &root, &cancel, |_| {}).unwrap();
        assert!(s.cancelled);
        assert_eq!(s.added, 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Real camera files: GLINT_SAMPLE_DIR=<folder with RAW, HEIC and JPEG files> cargo test --release -- --ignored real
    #[test]
    #[ignore]
    fn real_folder_imports_and_thumbnails() {
        let Some(dir) = std::env::var_os("GLINT_SAMPLE_DIR") else { return };
        let root = temp("real");
        let db = root.join("c.db");
        let t = std::time::Instant::now();
        let s = import_path(&db, Path::new(&dir), &AtomicBool::new(false), |_| {}).unwrap();
        println!("imported {} (failed {}) in {:?}", s.added, s.failed, t.elapsed());
        let cat = Catalog::open(&db).unwrap();
        let photos = cat.query(&Default::default());
        let raws: Vec<_> = photos.iter().filter(|p| p.raw).take(4).collect();
        let heics: Vec<_> = photos.iter().filter(|p| crate::heic::is_heic_ext(&p.ext)).take(4).collect();
        println!("raw in catalog: {}, heic: {}", photos.iter().filter(|p| p.raw).count(), photos.iter().filter(|p| crate::heic::is_heic_ext(&p.ext)).count());
        crate::thumbs::set_raw_cache(root.join("raw"));
        for p in raws.iter().chain(heics.iter()) {
            assert!(p.width > 0 && p.height > 0, "{} has no size", p.name);
            let t = std::time::Instant::now();
            let th = crate::thumbs::load_thumb(&root.join("thumbs"), p).expect("thumbnail");
            let t1 = t.elapsed();
            let t = std::time::Instant::now();
            let px = crate::thumbs::load_oriented(p, 1800).expect("edit proxy");
            let t2 = t.elapsed();
            let t = std::time::Instant::now();
            crate::thumbs::load_oriented(p, 1800).unwrap();
            println!("{:<14} {}x{} o{} thumb {}x{} {:?} | edit picture {}x{} first {:?} again {:?}", p.name, p.width, p.height, p.orientation, th.width(), th.height(), t1, px.width(), px.height(), t2, t.elapsed());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
