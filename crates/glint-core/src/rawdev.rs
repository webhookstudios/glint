//! Camera RAW files, read with the `rawler` library (LGPL-2.1, used unmodified as a library).

use std::path::Path;

use image::DynamicImage;
use rawler::decoders::RawDecodeParams;
use rawler::imgop::develop::RawDevelop;
use rawler::rawsource::RawSource;

/// Picture size in pixels after the camera's default crop, without decoding the pixels.
pub fn dims(path: &Path) -> Option<(u32, u32)> {
    let src = RawSource::new(path).ok()?;
    let raw = rawler::decode_dummy(&src).ok()?;
    let r = raw.crop_area.or(raw.active_area);
    Some(match r {
        Some(r) => (r.d.w as u32, r.d.h as u32),
        None => (raw.width as u32, raw.height as u32),
    })
}

/// The JPEG the camera stored inside the file (largest one available). Quick, and it carries the
/// camera's own look, but it is not the RAW data.
pub fn embedded(path: &Path) -> Option<DynamicImage> {
    let src = RawSource::new(path).ok()?;
    let decoder = rawler::get_decoder(&src).ok()?;
    let params = RawDecodeParams::default();
    decoder
        .full_image(&src, &params)
        .ok()
        .flatten()
        .or_else(|| decoder.preview_image(&src, &params).ok().flatten())
        .or_else(|| decoder.thumbnail_image(&src, &params).ok().flatten())
}

/// Develops the real RAW data: demosaic, white balance as shot, camera color, sRGB. Slow
/// (seconds for a big file), so callers keep the result.
pub fn develop(path: &Path) -> Option<DynamicImage> {
    let raw = rawler::decode_file(path).ok()?;
    let img = RawDevelop::default().develop_intermediate(&raw).ok()?.to_dynamic_image()?;
    Some(DynamicImage::ImageRgba8(img.to_rgba8()))
}
