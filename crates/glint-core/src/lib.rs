//! Glint's engine: the photo catalog, folder import, EXIF reading and thumbnails.
//! Nothing here touches the original files; they are only ever read.

pub mod catalog;
pub mod develop;
pub mod import;
pub mod meta;
pub mod settings;
pub mod thumbs;

pub use catalog::{Catalog, Filter, Photo, Scope, Sort};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Pictures Glint can decode and edit today.
pub const PICTURE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "tif", "tiff", "bmp", "gif"];

/// Camera RAW files. They are catalogued now; full RAW editing comes in a later update.
pub const RAW_EXTS: &[&str] = &[
    "dng", "cr2", "cr3", "crw", "nef", "nrw", "arw", "srf", "sr2", "raf", "orf", "rw2", "pef", "srw", "x3f", "3fr", "erf", "mef", "mrw", "kdc", "dcr", "iiq",
];

pub fn is_raw_ext(ext: &str) -> bool {
    RAW_EXTS.contains(&ext.to_ascii_lowercase().as_str())
}

pub fn is_supported_ext(ext: &str) -> bool {
    let e = ext.to_ascii_lowercase();
    PICTURE_EXTS.contains(&e.as_str()) || RAW_EXTS.contains(&e.as_str())
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
