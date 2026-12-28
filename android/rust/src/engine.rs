//! Sessions and the JSON calls, kept free of JNI so they can be tested on the PC.

use glint_core::develop::{self, Edit};
use glint_core::rawdev;
use image::RgbaImage;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const THEMES: &str = include_str!("../../../crates/sedge-kit/assets/themes.json");

/// Long side of the copy the editor works on. Big enough for a sharp phone screen, small enough
/// that a slider drag redraws quickly.
pub const PROXY_EDGE: u32 = 2048;

struct Session {
    /// The picture at full size, when it is known (always for pictures Android decoded; for RAW
    /// only once an export needed it).
    full: Option<Arc<RgbaImage>>,
    /// For RAW files: where to read the file again for a full-size export.
    raw: Option<String>,
    /// The picture at `PROXY_EDGE`, and smaller copies made from it, by long side.
    copies: HashMap<u32, Arc<RgbaImage>>,
    /// For RAW files: the starting look that brightens a freshly developed picture.
    baseline: Option<Edit>,
}

fn sessions() -> &'static Mutex<HashMap<i64, Session>> {
    static S: OnceLock<Mutex<HashMap<i64, Session>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

/// The open pictures. A panic caught at the JNI door must not lock everyone out afterwards, so a
/// poisoned lock is taken over as it is (each session is only read or swapped whole).
fn locked() -> Result<std::sync::MutexGuard<'static, HashMap<i64, Session>>, String> {
    Ok(sessions().lock().unwrap_or_else(|e| e.into_inner()))
}

fn next_id() -> i64 {
    static N: AtomicI64 = AtomicI64::new(1);
    N.fetch_add(1, Ordering::Relaxed)
}

pub fn error(msg: &str) -> String {
    json!({ "error": msg }).to_string()
}

fn fit(img: &RgbaImage, edge: u32) -> RgbaImage {
    let long = img.width().max(img.height());
    if long <= edge {
        return img.clone();
    }
    let k = edge as f32 / long as f32;
    let (w, h) = (((img.width() as f32 * k).round() as u32).max(1), ((img.height() as f32 * k).round() as u32).max(1));
    // Triangle is quick and clean enough for a screen preview; a big step down uses two passes so
    // fine detail does not alias.
    if long > edge * 3 {
        let mid = image::imageops::resize(img, w * 2, h * 2, image::imageops::FilterType::Triangle);
        image::imageops::resize(&mid, w, h, image::imageops::FilterType::Triangle)
    } else {
        image::imageops::resize(img, w, h, image::imageops::FilterType::CatmullRom)
    }
}

fn insert(s: Session) -> i64 {
    let id = next_id();
    locked().map(|mut m| m.insert(id, s)).ok();
    id
}

pub fn open_pixels(w: u32, h: u32, bytes: Vec<u8>) -> i64 {
    let Some(full) = RgbaImage::from_raw(w, h, bytes) else { return 0 };
    let proxy = fit(&full, PROXY_EDGE);
    let mut copies = HashMap::new();
    copies.insert(PROXY_EDGE, Arc::new(proxy));
    insert(Session { full: Some(Arc::new(full)), raw: None, copies, baseline: None })
}

pub fn open_raw(path: &str) -> i64 {
    let Some(img) = rawdev::develop_for(std::path::Path::new(path), PROXY_EDGE) else { return 0 };
    let proxy = fit(&img.to_rgba8(), PROXY_EDGE);
    let baseline = develop::raw_baseline(&proxy);
    let mut copies = HashMap::new();
    copies.insert(PROXY_EDGE, Arc::new(proxy));
    insert(Session { full: None, raw: Some(path.to_string()), copies, baseline: Some(baseline) })
}

pub fn close(id: i64) {
    locked().map(|mut m| m.remove(&id)).ok();
}

/// The working copy whose long side is at most `edge`, made once and kept.
fn copy_for(id: i64, edge: u32) -> Result<Arc<RgbaImage>, String> {
    let edge = edge.min(PROXY_EDGE);
    let mut m = locked()?;
    let s = m.get_mut(&id).ok_or("This picture is no longer open.")?;
    if let Some(c) = s.copies.get(&edge) {
        return Ok(c.clone());
    }
    let proxy = s.copies.get(&PROXY_EDGE).cloned().ok_or("This picture is no longer open.")?;
    let c = Arc::new(fit(&proxy, edge));
    // Keep only a few sizes: the proxy, and the latest smaller ones.
    if s.copies.len() > 4 {
        s.copies.retain(|k, _| *k == PROXY_EDGE);
    }
    s.copies.insert(edge, c.clone());
    Ok(c)
}

fn parse_edit(text: &str) -> Result<Edit, String> {
    if text.trim().is_empty() {
        return Ok(Edit::default());
    }
    serde_json::from_str(text).map_err(|e| format!("The edit could not be read: {e}"))
}

pub fn render(id: i64, edit: &str, edge: u32) -> Result<RgbaImage, String> {
    let e = parse_edit(edit)?;
    let src = copy_for(id, edge)?;
    Ok(develop::render(&src, &e))
}

fn full_picture(id: i64) -> Result<Arc<RgbaImage>, String> {
    let raw = {
        let m = locked()?;
        let s = m.get(&id).ok_or("This picture is no longer open.")?;
        if let Some(f) = &s.full {
            return Ok(f.clone());
        }
        s.raw.clone().ok_or("This picture is no longer open.")?
    };
    let img = rawdev::develop(std::path::Path::new(&raw)).ok_or("The RAW file could not be developed at full size.")?;
    let full = Arc::new(img.to_rgba8());
    if let Ok(mut m) = locked()
        && let Some(s) = m.get_mut(&id)
    {
        s.full = Some(full.clone());
    }
    Ok(full)
}

pub fn export_jpeg(id: i64, edit: &str, quality: u8, edge: u32) -> Result<Vec<u8>, String> {
    let e = parse_edit(edit)?;
    let src = if edge > 0 && edge <= PROXY_EDGE { copy_for(id, edge)? } else { full_picture(id)? };
    let mut out = develop::render(&src, &e);
    if edge > 0 && out.width().max(out.height()) > edge {
        out = fit(&out, edge);
    }
    // JPEG has no see-through: corners a straightened picture leaves empty become white.
    let rgb = image::DynamicImage::ImageRgba8(out).to_rgb8();
    let mut bytes = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
    rgb.write_with_encoder(enc).map_err(|e| format!("The picture could not be saved: {e}"))?;
    Ok(bytes)
}

fn session_info(id: i64) -> Result<Value, String> {
    let m = locked()?;
    let s = m.get(&id).ok_or("This picture is no longer open.")?;
    let p = s.copies.get(&PROXY_EDGE).ok_or("This picture is no longer open.")?;
    let (w, h) = s.full.as_ref().map(|f| f.dimensions()).unwrap_or(p.dimensions());
    Ok(json!({ "w": w, "h": h, "raw": s.raw.is_some(), "baseline": s.baseline }))
}

fn ok(v: impl serde::Serialize) -> String {
    json!({ "ok": v }).to_string()
}

/// The non-pixel calls. `args` is a JSON object.
pub fn call(method: &str, args: &str) -> String {
    let a: Value = serde_json::from_str(args).unwrap_or(Value::Null);
    let id = a["id"].as_i64().unwrap_or(0);
    let edit = |a: &Value| -> Result<Edit, String> { if a["edit"].is_null() { Ok(Edit::default()) } else { serde_json::from_value(a["edit"].clone()).map_err(|e| format!("The edit could not be read: {e}")) } };
    let result: Result<String, String> = (|| match method {
        "themes" => Ok(format!("{{\"ok\":{THEMES}}}")),
        "defaultEdit" => Ok(ok(Edit::default())),
        "presets" => Ok(ok(crate::looks::all().iter().map(|l| json!({ "name": l.name, "group": l.group, "edit": l.edit })).collect::<Vec<_>>())),
        // A look laid over the picture's own turn, straighten and crop.
        "applyPreset" => {
            let name = a["name"].as_str().unwrap_or("");
            let l = crate::looks::find(name).ok_or("There is no look with that name.")?;
            let k = a["amount"].as_f64().unwrap_or(1.0) as f32;
            Ok(ok(crate::looks::at_strength(&l.edit, k).with_geometry_of(&edit(&a)?)))
        }
        "info" => Ok(ok(session_info(id)?)),
        "autoTone" => {
            let src = copy_for(id, 512)?;
            let base = edit(&a)?;
            // Measured on the picture as it is turned and colored now, without the light settings.
            let probe = Edit { exposure: 0.0, contrast: 0.0, highlights: 0.0, shadows: 0.0, whites: 0.0, blacks: 0.0, ..base.clone() };
            let t = develop::auto_tone(&develop::render(&src, &probe));
            Ok(ok(Edit { exposure: t[0], contrast: t[1], highlights: t[2], shadows: t[3], whites: t[4], blacks: t[5], ..base }))
        }
        "autoWhiteBalance" => {
            let src = copy_for(id, 512)?;
            let base = edit(&a)?;
            let probe = Edit { temp: 0.0, tint: 0.0, ..base.clone() };
            let (t, ti) = develop::auto_white_balance(&develop::render(&src, &probe));
            Ok(ok(Edit { temp: t, tint: ti, ..base }))
        }
        "describe" => {
            let from = serde_json::from_value::<Edit>(a["from"].clone()).unwrap_or_default();
            Ok(ok(from.describe_change(&edit(&a)?)))
        }
        "isDefault" => Ok(ok(edit(&a)?.is_default())),
        // Size of the picture after quarter turns, straightening and crop (for the crop frame).
        "inscribed" => {
            let (w, h, ang) = (a["w"].as_f64().unwrap_or(1.0) as f32, a["h"].as_f64().unwrap_or(1.0) as f32, a["angle"].as_f64().unwrap_or(0.0) as f32);
            Ok(ok(develop::inscribed_crop(w, h, ang)))
        }
        "kelvin" => Ok(ok(develop::kelvin_for(a["temp"].as_f64().unwrap_or(0.0) as f32).round())),
        // `look`'s settings with this photo's turn, crop, spots and brush masks (for pasting).
        "withGeometry" => {
            let look: Edit = serde_json::from_value(a["look"].clone()).map_err(|e| format!("The copied edit could not be read: {e}"))?;
            Ok(ok(look.with_geometry_of(&edit(&a)?)))
        }
        // The tone curve through `points`, as 65 heights from 0 to 1, for drawing it.
        "curve" => {
            let pts: Vec<[f32; 2]> = serde_json::from_value(a["points"].clone()).unwrap_or_default();
            let lut = develop::curve_lut(&pts);
            Ok(ok((0..=64).map(|i| lut[(i * 4).min(255)]).collect::<Vec<f32>>()))
        }
        // A spot to fix at `at`, with a clean source picked beside it.
        "spot" => {
            let at: [f32; 2] = serde_json::from_value(a["at"].clone()).map_err(|_| "Where to fix is missing.".to_string())?;
            let r = a["radius"].as_f64().unwrap_or(0.03) as f32;
            let aspect = a["aspect"].as_f64().unwrap_or(1.0) as f32;
            Ok(ok(glint_core::local::Spot::new(at, r, aspect)))
        }
        _ => Err(format!("Unknown request: {method}")),
    })();
    result.unwrap_or_else(|e| error(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32) -> Vec<u8> {
        let mut v = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                v.extend_from_slice(&[(x * 255 / w) as u8, (y * 255 / h) as u8, 90, 255]);
            }
        }
        v
    }

    #[test]
    fn preview_is_smaller_and_edits_change_it() {
        let id = open_pixels(3000, 2000, gradient(3000, 2000));
        assert!(id > 0);
        let plain = render(id, "{}", 600).unwrap();
        assert!(plain.width() <= 600 && plain.height() < plain.width());
        let bright = render(id, r#"{"exposure": 1.0}"#, 600).unwrap();
        let sum = |i: &RgbaImage| i.as_raw().iter().map(|&b| b as u64).sum::<u64>();
        assert!(sum(&bright) > sum(&plain));
        close(id);
        assert!(render(id, "{}", 600).is_err());
    }

    #[test]
    fn export_keeps_full_size_and_turns() {
        let id = open_pixels(900, 300, gradient(900, 300));
        let jpeg = export_jpeg(id, r#"{"rot90": 1}"#, 90, 0).unwrap();
        let back = image::load_from_memory(&jpeg).unwrap();
        assert!(back.height() > back.width());
        assert_eq!(back.height(), 900);
        close(id);
    }

    #[test]
    fn calls_answer() {
        assert!(call("themes", "{}").contains("sedge"));
        assert!(call("presets", "{}").contains("Punchy"));
        let id = open_pixels(400, 300, gradient(400, 300));
        let r: Value = serde_json::from_str(&call("applyPreset", &json!({"name": "Punchy", "edit": {"rot90": 1}}).to_string())).unwrap();
        assert_eq!(r["ok"]["rot90"], 1);
        let c: Value = serde_json::from_str(&call("curve", &json!({"points": [[0.5, 0.75]]}).to_string())).unwrap();
        assert!(c["ok"][32].as_f64().unwrap() > 0.6);
        let sp: Value = serde_json::from_str(&call("spot", &json!({"at": [0.5, 0.5], "radius": 0.03, "aspect": 1.5}).to_string())).unwrap();
        assert!(sp["ok"]["from"][0].as_f64().unwrap() > 0.5);
        let g: Value = serde_json::from_str(&call("withGeometry", &json!({"look": {"contrast": 20, "spots": [sp["ok"].clone()]}, "edit": {"rot90": 2}}).to_string())).unwrap();
        assert_eq!(g["ok"]["rot90"], 2);
        assert_eq!(g["ok"]["spots"].as_array().unwrap().len(), 0);
        assert!(r["ok"]["contrast"].as_f64().unwrap() > 0.0);
        let auto: Value = serde_json::from_str(&call("autoTone", &json!({"id": id}).to_string())).unwrap();
        assert!(auto["ok"].is_object(), "{auto}");
        assert!(call("nonsense", "{}").contains("error"));
        close(id);
    }
}
