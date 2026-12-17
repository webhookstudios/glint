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
    let mut m = meta::read(path);
    if !raw {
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
        assert_eq!((s.added, s.failed), (3, 1));
        assert_eq!((last.done, last.total), (4, 4));
        let again = import_path(&db, &root, &cancel, |_| {}).unwrap();
        assert_eq!(again.added, 0);

        let cat = Catalog::open(&db).unwrap();
        let photos = cat.query(&Default::default());
        assert_eq!(photos.len(), 3);
        let a = photos.iter().find(|p| p.name == "a.jpg").unwrap();
        assert_eq!((a.width, a.height), (40, 30));
        assert!(photos.iter().any(|p| p.raw && p.ext == "nef"));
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
}
