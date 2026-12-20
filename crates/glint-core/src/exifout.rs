//! Camera details for exported pictures: a small, fresh EXIF block built from what the catalog
//! knows about the photo (camera, lens, settings, date, optionally location). The original file
//! is only read, never changed, and nothing else from it is copied (no thumbnails, no maker notes).

use crate::catalog::Photo;

struct Ent {
    tag: u16,
    typ: u16,
    count: u32,
    data: Vec<u8>,
}

fn ascii(tag: u16, s: &str) -> Ent {
    let mut d: Vec<u8> = s.bytes().filter(|b| *b != 0 && b.is_ascii()).collect();
    d.push(0);
    Ent { tag, typ: 2, count: d.len() as u32, data: d }
}
fn short(tag: u16, v: u16) -> Ent {
    Ent { tag, typ: 3, count: 1, data: v.to_le_bytes().to_vec() }
}
fn rationals(tag: u16, v: &[(u32, u32)]) -> Ent {
    let mut d = Vec::new();
    for (n, m) in v {
        d.extend_from_slice(&n.to_le_bytes());
        d.extend_from_slice(&m.to_le_bytes());
    }
    Ent { tag, typ: 5, count: v.len() as u32, data: d }
}
fn long(tag: u16, v: u32) -> Ent {
    Ent { tag, typ: 4, count: 1, data: v.to_le_bytes().to_vec() }
}

/// Size of an IFD with its out-of-line data.
fn ifd_size(e: &[Ent]) -> usize {
    2 + 12 * e.len() + 4 + e.iter().map(|x| if x.data.len() > 4 { (x.data.len() + 1) & !1 } else { 0 }).sum::<usize>()
}

/// Writes the IFD that starts at `at` (the tiff offset where it will sit).
fn write_ifd(out: &mut Vec<u8>, mut e: Vec<Ent>, at: usize) {
    e.sort_by_key(|x| x.tag);
    let mut data_at = at + 2 + 12 * e.len() + 4;
    out.extend_from_slice(&(e.len() as u16).to_le_bytes());
    let mut tail: Vec<u8> = Vec::new();
    for x in &e {
        out.extend_from_slice(&x.tag.to_le_bytes());
        out.extend_from_slice(&x.typ.to_le_bytes());
        out.extend_from_slice(&x.count.to_le_bytes());
        if x.data.len() <= 4 {
            let mut v = x.data.clone();
            v.resize(4, 0);
            out.extend_from_slice(&v);
        } else {
            out.extend_from_slice(&(data_at as u32).to_le_bytes());
            tail.extend_from_slice(&x.data);
            if x.data.len() % 2 == 1 {
                tail.push(0);
            }
            data_at += (x.data.len() + 1) & !1;
        }
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&tail);
}

fn exposure(shutter: &str) -> Option<(u32, u32)> {
    let s = shutter.trim().trim_end_matches('s').trim();
    if let Some((a, b)) = s.split_once('/') {
        let (a, b): (u32, u32) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        return (b > 0).then_some((a, b));
    }
    let v: f64 = s.parse().ok()?;
    (v > 0.0).then(|| ((v * 10.0).round() as u32, 10))
}

fn dms(v: f64) -> [(u32, u32); 3] {
    let v = v.abs();
    let d = v.floor();
    let m = ((v - d) * 60.0).floor();
    let s = ((v - d) * 60.0 - m) * 60.0;
    [(d as u32, 1), (m as u32, 1), ((s * 1000.0).round() as u32, 1000)]
}

/// The TIFF part of an EXIF block (starts with "II*\0"). `location` adds the GPS position.
pub fn build(p: &Photo, location: bool) -> Vec<u8> {
    let mut ifd0 = vec![short(0x0112, 1), ascii(0x0131, "Glint")];
    if !p.camera.is_empty() {
        ifd0.push(ascii(0x0110, &p.camera));
    }
    let mut ex: Vec<Ent> = Vec::new();
    if let Some(r) = exposure(&p.shutter) {
        ex.push(rationals(0x829A, &[r]));
    }
    if p.aperture > 0.0 {
        ex.push(rationals(0x829D, &[((p.aperture * 10.0).round() as u32, 10)]));
    }
    if p.iso > 0 {
        ex.push(short(0x8827, p.iso.min(65535) as u16));
    }
    if p.taken > 0 {
        let (y, m, d) = crate::meta::civil_from_secs(p.taken);
        let t = p.taken.rem_euclid(86400);
        ex.push(ascii(0x9003, &format!("{y:04}:{m:02}:{d:02} {:02}:{:02}:{:02}", t / 3600, t % 3600 / 60, t % 60)));
    }
    if p.focal > 0.0 {
        ex.push(rationals(0x920A, &[((p.focal * 10.0).round() as u32, 10)]));
    }
    if !p.lens.is_empty() {
        ex.push(ascii(0xA434, &p.lens));
    }
    let gps: Option<Vec<Ent>> = p.gps.filter(|_| location).map(|(la, lo)| {
        vec![
            ascii(0x0001, if la < 0.0 { "S" } else { "N" }),
            rationals(0x0002, &dms(la)),
            ascii(0x0003, if lo < 0.0 { "W" } else { "E" }),
            rationals(0x0004, &dms(lo)),
        ]
    });
    // Offsets: header (8), IFD0, Exif IFD, GPS IFD. The pointer entries are part of IFD0's size.
    let has_ex = !ex.is_empty();
    if has_ex {
        ifd0.push(long(0x8769, 0));
    }
    if gps.is_some() {
        ifd0.push(long(0x8825, 0));
    }
    let ex_at = 8 + ifd_size(&ifd0);
    let gps_at = ex_at + if has_ex { ifd_size(&ex) } else { 0 };
    for e in &mut ifd0 {
        match e.tag {
            0x8769 => e.data = (ex_at as u32).to_le_bytes().to_vec(),
            0x8825 => e.data = (gps_at as u32).to_le_bytes().to_vec(),
            _ => {}
        }
    }
    let mut out = b"II*\0".to_vec();
    out.extend_from_slice(&8u32.to_le_bytes());
    write_ifd(&mut out, ifd0, 8);
    if has_ex {
        write_ifd(&mut out, ex, ex_at);
    }
    if let Some(g) = gps {
        write_ifd(&mut out, g, gps_at);
    }
    out
}

/// Puts an EXIF block right after the start of a JPEG file's bytes.
pub fn insert_into_jpeg(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
    if jpeg.len() < 2 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return jpeg.to_vec();
    }
    let len = tiff.len() + 6 + 2;
    if len > 0xFFFF {
        return jpeg.to_vec();
    }
    let mut out = Vec::with_capacity(jpeg.len() + len + 2);
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(tiff);
    out.extend_from_slice(&jpeg[2..]);
    out
}

// ---- other file types ---------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for b in data {
        crc ^= *b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Puts the details in a PNG file (an `eXIf` chunk right after the header). Anything that is
/// not a PNG comes back unchanged.
pub fn insert_into_png(png: &[u8], tiff: &[u8]) -> Vec<u8> {
    const SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    // Signature, then the header chunk: 4 length + 4 type + 13 data + 4 crc.
    if png.len() < 33 || &png[..8] != SIG || &png[12..16] != b"IHDR" {
        return png.to_vec();
    }
    let mut out = Vec::with_capacity(png.len() + tiff.len() + 12);
    out.extend_from_slice(&png[..33]);
    out.extend_from_slice(&(tiff.len() as u32).to_be_bytes());
    let mut body = b"eXIf".to_vec();
    body.extend_from_slice(tiff);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
    out.extend_from_slice(&png[33..]);
    out
}

/// Puts the details in a WebP file made of one plain picture chunk (what Glint writes): the file
/// becomes the extended kind with an `EXIF` chunk. Anything else comes back unchanged.
pub fn insert_into_webp(webp: &[u8], tiff: &[u8], width: u32, height: u32) -> Vec<u8> {
    if webp.len() < 20 || &webp[..4] != b"RIFF" || &webp[8..12] != b"WEBP" || !matches!(&webp[12..16], b"VP8L" | b"VP8 ") || width == 0 || height == 0 || width > 1 << 24 || height > 1 << 24 {
        return webp.to_vec();
    }
    let pad = tiff.len() % 2;
    let mut body = Vec::with_capacity(webp.len() + tiff.len() + 40);
    body.extend_from_slice(b"WEBP");
    body.extend_from_slice(b"VP8X");
    body.extend_from_slice(&10u32.to_le_bytes());
    body.extend_from_slice(&[0x08, 0, 0, 0]);
    body.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    body.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    body.extend_from_slice(&webp[12..]);
    body.extend_from_slice(b"EXIF");
    body.extend_from_slice(&(tiff.len() as u32).to_le_bytes());
    body.extend_from_slice(tiff);
    body.extend(std::iter::repeat_n(0u8, pad));
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn size_of_type(t: u16) -> usize {
    match t {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => 1,
    }
}

fn rd16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn rd32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Moves every offset in our little block's directories by `shift`, so the block can sit later
/// in a bigger file. Returns the directory's entries (12 bytes each) as they must now read.
fn rebase(block: &mut [u8], ifd: usize, shift: u32, depth: u32) -> Option<Vec<[u8; 12]>> {
    let n = rd16(block, ifd)? as usize;
    let mut entries = Vec::new();
    for i in 0..n {
        let at = ifd + 2 + i * 12;
        let tag = rd16(block, at)?;
        let typ = rd16(block, at + 2)?;
        let count = rd32(block, at + 4)? as usize;
        let size = size_of_type(typ) * count;
        if tag == 0x8769 || tag == 0x8825 {
            // Pointer to another directory in the block: move it, and the things it points to.
            let sub = rd32(block, at + 8)? as usize;
            if depth < 2 {
                rebase(block, sub, shift, depth + 1)?;
            }
            let moved = (sub as u32 + shift).to_le_bytes();
            block[at + 8..at + 12].copy_from_slice(&moved);
        } else if size > 4 {
            let off = rd32(block, at + 8)?;
            block[at + 8..at + 12].copy_from_slice(&(off + shift).to_le_bytes());
        }
        entries.push(block[at..at + 12].try_into().ok()?);
    }
    Some(entries)
}

/// Puts the details in a little-endian TIFF file with one directory (what Glint writes): our
/// block goes on the end and the file's directory gets the extra entries. Anything else comes
/// back unchanged.
pub fn insert_into_tiff(tiff_file: &[u8], block: &[u8]) -> Vec<u8> {
    let unchanged = || tiff_file.to_vec();
    if tiff_file.len() < 16 || &tiff_file[..4] != b"II*\0" || block.len() < 10 || &block[..4] != b"II*\0" {
        return unchanged();
    }
    let Some(img_ifd) = rd32(tiff_file, 4).map(|v| v as usize) else { return unchanged() };
    let Some(n) = rd16(tiff_file, img_ifd).map(|v| v as usize) else { return unchanged() };
    let Some(entries_end) = img_ifd.checked_add(2 + n * 12) else { return unchanged() };
    if entries_end + 4 > tiff_file.len() {
        return unchanged();
    }
    let mut out = tiff_file.to_vec();
    if out.len() % 2 == 1 {
        out.push(0);
    }
    // Our block (without its 8-byte header) goes on the end; offsets inside it move to match.
    let base = out.len();
    let shift = base as u32 - 8;
    let mut moved = block.to_vec();
    let Some(ours) = rd32(&moved, 4).and_then(|v| rebase(&mut moved, v as usize, shift, 0)) else { return unchanged() };
    out.extend_from_slice(&moved[8..]);
    if out.len() % 2 == 1 {
        out.push(0);
    }
    // The file's directory plus ours, in tag order, written fresh at the end.
    let mut all: Vec<[u8; 12]> = (0..n).map(|i| tiff_file[img_ifd + 2 + i * 12..img_ifd + 14 + i * 12].try_into().unwrap()).collect();
    for e in ours {
        let tag = u16::from_le_bytes([e[0], e[1]]);
        if !all.iter().any(|a| a[..2] == e[..2]) && tag != 274 {
            all.push(e);
        }
    }
    all.sort_by_key(|e| u16::from_le_bytes([e[0], e[1]]));
    let new_ifd = out.len() as u32;
    out.extend_from_slice(&(all.len() as u16).to_le_bytes());
    for e in &all {
        out.extend_from_slice(e);
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out[4..8].copy_from_slice(&new_ifd.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo() -> Photo {
        Photo {
            id: 1, path: String::new(), folder: String::new(), name: "a.jpg".into(), ext: "jpg".into(), size: 0, mtime: 0,
            taken: 1_700_000_000, width: 0, height: 0, camera: "Test Camera X1".into(), lens: "50mm Prime".into(), iso: 400,
            aperture: 2.8, shutter: "1/250".into(), focal: 50.0, orientation: 6, gps: Some((48.8584, -2.2945)), rating: 0, flag: 0,
            label: 0, raw: false, batch: 0, edit: None, copy_of: None, stack: None, profile: None, profile_colors: None,
        }
    }

    #[test]
    fn exported_details_read_back_through_the_same_reader_the_catalog_uses() {
        let dir = std::env::temp_dir().join(format!("glint-test-{}-exifout", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("o.jpg");
        let img = image::RgbaImage::from_pixel(32, 24, image::Rgba([90, 120, 200, 255]));
        crate::export::encode(&img, crate::export::Format::Jpeg, 90, &path).unwrap();
        let plain = std::fs::read(&path).unwrap();
        let with = insert_into_jpeg(&plain, &build(&photo(), true));
        std::fs::write(&path, &with).unwrap();
        // Still a picture.
        assert_eq!(image::open(&path).unwrap().width(), 32);
        let m = crate::meta::read(&path);
        assert_eq!(m.camera, "Test Camera X1");
        assert_eq!(m.lens, "50mm Prime");
        assert_eq!(m.iso, 400);
        assert!((m.aperture - 2.8).abs() < 0.01);
        assert_eq!(m.shutter, "1/250");
        assert!((m.focal - 50.0).abs() < 0.01);
        assert_eq!(m.taken, 1_700_000_000);
        assert_eq!(m.orientation, 1, "the picture is already turned upright");
        let (la, lo) = m.gps.expect("location");
        assert!((la - 48.8584).abs() < 0.001 && (lo + 2.2945).abs() < 0.001, "{la} {lo}");
        // Without location, none is written.
        std::fs::write(&path, insert_into_jpeg(&plain, &build(&photo(), false))).unwrap();
        assert!(crate::meta::read(&path).gps.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_photo_with_no_details_still_makes_a_valid_block() {
        let mut p = photo();
        (p.camera, p.lens, p.iso, p.aperture, p.shutter, p.focal, p.taken, p.gps) = (String::new(), String::new(), 0, 0.0, String::new(), 0.0, 0, None);
        let t = build(&p, true);
        assert_eq!(&t[..4], b"II*\0");
        assert_eq!(insert_into_jpeg(b"not a jpeg", &t), b"not a jpeg");
    }
    #[test]
    fn details_survive_in_png_webp_and_tiff_files_and_other_data_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("glint-test-{}-exifout2", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbaImage::from_fn(32, 24, |x, y| image::Rgba([x as u8 * 7, y as u8 * 9, 120, 255]));
        let block = build(&photo(), true);
        for (format, ext) in [(crate::export::Format::Png, "png"), (crate::export::Format::WebP, "webp"), (crate::export::Format::Tiff, "tif")] {
            let path = dir.join(format!("o.{ext}"));
            crate::export::encode(&img, format, 90, &path).unwrap();
            let plain = std::fs::read(&path).unwrap();
            let with = match format {
                crate::export::Format::Png => insert_into_png(&plain, &block),
                crate::export::Format::WebP => insert_into_webp(&plain, &block, 32, 24),
                _ => insert_into_tiff(&plain, &block),
            };
            assert!(with.len() > plain.len(), "{ext}");
            std::fs::write(&path, &with).unwrap();
            let back = image::open(&path).unwrap_or_else(|e| panic!("{ext} no longer opens: {e}")).to_rgba8();
            assert_eq!(back.dimensions(), (32, 24), "{ext}");
            assert_eq!(back.get_pixel(5, 5), img.get_pixel(5, 5), "{ext}: the picture is unchanged");
            let m = crate::meta::read(&path);
            assert_eq!(m.camera, "Test Camera X1", "{ext}");
            assert_eq!(m.iso, 400, "{ext}");
            assert_eq!(m.shutter, "1/250", "{ext}");
            assert_eq!(m.taken, 1_700_000_000, "{ext}");
            let (la, _) = m.gps.unwrap_or_else(|| panic!("{ext}: location"));
            assert!((la - 48.8584).abs() < 0.001, "{ext}");
        }
        assert_eq!(insert_into_png(b"nope", &block), b"nope");
        assert_eq!(insert_into_webp(b"nope", &block, 1, 1), b"nope");
        assert_eq!(insert_into_tiff(b"nope", &block), b"nope");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
