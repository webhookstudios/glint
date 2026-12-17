//! Reading a photo's details (EXIF) without decoding the picture.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use exif::{In, Tag, Value};

#[derive(Clone, Debug, Default)]
pub struct Meta {
    pub taken: i64,
    pub width: u32,
    pub height: u32,
    pub camera: String,
    pub lens: String,
    pub iso: u32,
    pub aperture: f32,
    pub shutter: String,
    pub focal: f32,
    pub orientation: u8,
    pub gps: Option<(f64, f64)>,
}

fn ascii(f: &exif::Field) -> String {
    match &f.value {
        Value::Ascii(v) => v.iter().map(|b| String::from_utf8_lossy(b).trim_matches(char::from(0)).trim().to_string()).collect::<Vec<_>>().join(" ").trim().to_string(),
        _ => f.display_value().to_string(),
    }
}

fn rational(f: &exif::Field) -> Option<f64> {
    match &f.value {
        Value::Rational(v) => v.first().filter(|r| r.denom != 0).map(|r| r.to_f64()),
        Value::SRational(v) => v.first().filter(|r| r.denom != 0).map(|r| r.to_f64()),
        _ => None,
    }
}

fn dms(f: &exif::Field) -> Option<f64> {
    match &f.value {
        Value::Rational(v) if v.len() >= 3 && v.iter().all(|r| r.denom != 0) => Some(v[0].to_f64() + v[1].to_f64() / 60.0 + v[2].to_f64() / 3600.0),
        _ => None,
    }
}

/// Days since 1970-01-01 for a calendar date (proleptic Gregorian).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Calendar date of a unix time, as (year, month, day).
pub fn civil_from_secs(secs: i64) -> (i64, u32, u32) {
    let z = secs.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// "2024:03:09 14:05:33" → unix seconds (the camera's clock, read as if it were UTC).
pub fn parse_exif_date(s: &str) -> Option<i64> {
    let s = s.trim();
    let (d, t) = s.split_once(' ')?;
    let mut dp = d.split(':').filter_map(|p| p.parse::<i64>().ok());
    let (y, mo, da) = (dp.next()?, dp.next()?, dp.next()?);
    let mut tp = t.split(':').filter_map(|p| p.parse::<i64>().ok());
    let (h, mi, se) = (tp.next().unwrap_or(0), tp.next().unwrap_or(0), tp.next().unwrap_or(0));
    if !(1..=12).contains(&mo) || !(1..=31).contains(&da) || y < 1900 {
        return None;
    }
    Some(days_from_civil(y, mo, da) * 86400 + h * 3600 + mi * 60 + se)
}

pub fn month_name(m: u32) -> &'static str {
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
        .get(m.wrapping_sub(1) as usize)
        .copied()
        .unwrap_or("")
}

fn shutter_text(secs: f64) -> String {
    if secs <= 0.0 {
        String::new()
    } else if secs >= 1.0 {
        format!("{}s", (secs * 10.0).round() / 10.0)
    } else {
        format!("1/{}", (1.0 / secs).round())
    }
}

/// Reads EXIF from any file it understands (JPEG, TIFF, and the TIFF-based RAW files). A file
/// without EXIF gives the default (empty) details.
pub fn read(path: &Path) -> Meta {
    let m = Meta { orientation: 1, ..Default::default() };
    let Ok(file) = File::open(path) else { return m };
    let Ok(ex) = exif::Reader::new().read_from_container(&mut BufReader::new(file)) else { return m };
    from_exif(&ex)
}

/// Reads details from raw EXIF bytes (as found inside HEIC files).
pub fn read_bytes(bytes: &[u8]) -> Meta {
    let bytes = bytes.strip_prefix(b"Exif\0\0").unwrap_or(bytes);
    // Some containers put a 4-byte offset before the TIFF header.
    let start = bytes.windows(2).position(|w| w == b"II" || w == b"MM").unwrap_or(0);
    match exif::Reader::new().read_raw(bytes[start..].to_vec()) {
        Ok(ex) => from_exif(&ex),
        Err(_) => Meta { orientation: 1, ..Default::default() },
    }
}

fn from_exif(ex: &exif::Exif) -> Meta {
    let mut m = Meta { orientation: 1, ..Default::default() };
    let get = |t: Tag| ex.get_field(t, In::PRIMARY);
    if let Some(f) = get(Tag::DateTimeOriginal).or_else(|| get(Tag::DateTime)) {
        m.taken = parse_exif_date(&ascii(f)).unwrap_or(0);
    }
    let make = get(Tag::Make).map(ascii).unwrap_or_default();
    let model = get(Tag::Model).map(ascii).unwrap_or_default();
    m.camera = if !make.is_empty() && model.to_lowercase().starts_with(&make.to_lowercase()) { model } else { format!("{make} {model}").trim().to_string() };
    m.lens = get(Tag::LensModel).map(ascii).unwrap_or_default();
    m.iso = get(Tag::PhotographicSensitivity).and_then(|f| f.value.get_uint(0)).unwrap_or(0);
    m.aperture = get(Tag::FNumber).and_then(rational).unwrap_or(0.0) as f32;
    m.shutter = get(Tag::ExposureTime).and_then(rational).map(shutter_text).unwrap_or_default();
    m.focal = get(Tag::FocalLength).and_then(rational).unwrap_or(0.0) as f32;
    m.orientation = get(Tag::Orientation).and_then(|f| f.value.get_uint(0)).filter(|o| (1..=8).contains(o)).unwrap_or(1) as u8;
    m.width = get(Tag::PixelXDimension).and_then(|f| f.value.get_uint(0)).unwrap_or(0);
    m.height = get(Tag::PixelYDimension).and_then(|f| f.value.get_uint(0)).unwrap_or(0);
    if let (Some(la), Some(lo)) = (get(Tag::GPSLatitude).and_then(dms), get(Tag::GPSLongitude).and_then(dms)) {
        let south = get(Tag::GPSLatitudeRef).map(ascii).is_some_and(|s| s.starts_with('S'));
        let west = get(Tag::GPSLongitudeRef).map(ascii).is_some_and(|s| s.starts_with('W'));
        m.gps = Some((if south { -la } else { la }, if west { -lo } else { lo }));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        let t = parse_exif_date("2024:03:09 14:05:33").unwrap();
        assert_eq!(civil_from_secs(t), (2024, 3, 9));
        assert_eq!(t % 86400, 14 * 3600 + 5 * 60 + 33);
        assert_eq!(parse_exif_date("1970:01:01 00:00:00"), Some(0));
        assert!(parse_exif_date("0000:00:00 00:00:00").is_none());
        assert!(parse_exif_date("garbage").is_none());
    }

    #[test]
    fn exif_bytes_that_are_junk_or_missing_give_empty_details() {
        assert_eq!(read_bytes(b"").orientation, 1);
        assert_eq!(read_bytes(b"Exif\0\0not exif at all").taken, 0);
    }

    #[test]
    fn shutter_reads_like_a_camera() {
        assert_eq!(shutter_text(0.004), "1/250");
        assert_eq!(shutter_text(2.0), "2s");
    }
}
