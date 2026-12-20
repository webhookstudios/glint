//! Finding faces in photos and telling people apart. Two small models do the work on this
//! computer: one finds faces and five landmarks, the other turns an aligned face into 128 numbers
//! that are close together for the same person. Nothing leaves the machine.

use image::{imageops, RgbaImage};
use tract_onnx::prelude::*;

use crate::ai::{self, FACE_FIND, FACE_MATCH};

/// A face found in a picture.
#[derive(Clone, Debug)]
pub struct Found {
    /// Box in pixels of the picture it was found in.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
    /// Right eye, left eye, nose, right and left mouth corner (as the person sees themselves,
    /// so the right eye is on the left of the picture), in pixels.
    pub marks: [[f32; 2]; 5],
}

/// Whether both models are on this computer.
pub fn ready() -> bool {
    ai::installed(&FACE_FIND) && ai::installed(&FACE_MATCH)
}

/// Where the five landmarks sit in a 112 by 112 aligned face.
const TEMPLATE: [[f32; 2]; 5] = [[38.2946, 51.6963], [73.5318, 51.5014], [56.0252, 71.7366], [41.5493, 92.3655], [70.7299, 92.2041]];

const MIN_SCORE: f32 = 0.8;
const NMS_IOU: f32 = 0.3;
/// Faces smaller than this many pixels across (in the picture) are too small to tell apart.
const MIN_FACE: f32 = 28.0;

/// Finds the faces in a picture. None when the finder is not installed or cannot run.
pub fn detect(img: &RgbaImage) -> Option<Vec<Found>> {
    let side = FACE_FIND.side;
    let run = ai::load(&FACE_FIND, side)?;
    let (w, h) = img.dimensions();
    let scale = side as f32 / w.max(h) as f32;
    let (nw, nh) = (((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1));
    let small = imageops::resize(img, nw, nh, imageops::FilterType::Triangle);
    // The picture sits in the top left of a black square; the model wants BGR, 0 to 255.
    let input: Tensor = tract_ndarray::Array4::from_shape_fn((1, 3, side, side), |(_, c, y, x)| {
        if (x as u32) < nw && (y as u32) < nh { small.get_pixel(x as u32, y as u32)[2 - c] as f32 } else { 0.0 }
    })
    .into();
    let out = run.run(tvec!(input.into())).ok()?;
    if out.len() != 12 {
        return None;
    }
    let get = |i: usize| out[i].to_plain_array_view::<f32>().ok().map(|v| v.iter().copied().collect::<Vec<f32>>());
    let mut found: Vec<Found> = Vec::new();
    for (k, stride) in [8usize, 16, 32].into_iter().enumerate() {
        let (cls, obj, bbox, kps) = (get(k)?, get(3 + k)?, get(6 + k)?, get(9 + k)?);
        let cols = side / stride;
        for i in 0..cols * cols {
            let score = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt();
            if score < MIN_SCORE {
                continue;
            }
            let (r, c) = ((i / cols) as f32, (i % cols) as f32);
            let s = stride as f32;
            let (cx, cy) = ((c + bbox[i * 4]) * s, (r + bbox[i * 4 + 1]) * s);
            let (bw, bh) = (bbox[i * 4 + 2].exp() * s, bbox[i * 4 + 3].exp() * s);
            let mut marks = [[0f32; 2]; 5];
            for (j, m) in marks.iter_mut().enumerate() {
                *m = [(kps[i * 10 + 2 * j] + c) * s / scale, (kps[i * 10 + 2 * j + 1] + r) * s / scale];
            }
            found.push(Found { x: (cx - bw / 2.0) / scale, y: (cy - bh / 2.0) / scale, w: bw / scale, h: bh / scale, score, marks });
        }
    }
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Found> = Vec::new();
    for f in found {
        if kept.iter().all(|k| iou(k, &f) < NMS_IOU) {
            kept.push(f);
        }
    }
    kept.retain(|f| f.w.min(f.h) >= MIN_FACE && f.x < w as f32 && f.y < h as f32);
    Some(kept)
}

fn iou(a: &Found, b: &Found) -> f32 {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = ((a.x + a.w).min(b.x + b.w), (a.y + a.h).min(b.y + b.h));
    let inter = (x1 - x0).max(0.0) * (y1 - y0).max(0.0);
    inter / (a.w * a.h + b.w * b.h - inter).max(1e-6)
}

/// The face turned upright and scaled so the eyes, nose and mouth land where the matcher expects
/// them: a 112 by 112 picture.
pub fn align(img: &RgbaImage, marks: &[[f32; 2]; 5]) -> RgbaImage {
    // Best turn, scale and shift from the marks to the template (least squares).
    let n = 5.0;
    let (mut px, mut py, mut qx, mut qy) = (0f32, 0f32, 0f32, 0f32);
    for i in 0..5 {
        px += marks[i][0];
        py += marks[i][1];
        qx += TEMPLATE[i][0];
        qy += TEMPLATE[i][1];
    }
    let (px, py, qx, qy) = (px / n, py / n, qx / n, qy / n);
    let (mut num_a, mut num_b, mut den) = (0f32, 0f32, 0f32);
    for i in 0..5 {
        let (ax, ay) = (marks[i][0] - px, marks[i][1] - py);
        let (bx, by) = (TEMPLATE[i][0] - qx, TEMPLATE[i][1] - qy);
        num_a += ax * bx + ay * by;
        num_b += ax * by - ay * bx;
        den += ax * ax + ay * ay;
    }
    let den = den.max(1e-6);
    let (a, b) = (num_a / den, num_b / den);
    // q = M p + t with M = [[a, -b], [b, a]]; invert to find where each output pixel comes from.
    let (tx, ty) = (qx - (a * px - b * py), qy - (b * px + a * py));
    let det = (a * a + b * b).max(1e-9);
    RgbaImage::from_fn(112, 112, |u, v| {
        let (dx, dy) = (u as f32 - tx, v as f32 - ty);
        let (sx, sy) = ((a * dx + b * dy) / det, (-b * dx + a * dy) / det);
        image::Rgba(sample(img, sx, sy))
    })
}

fn sample(img: &RgbaImage, x: f32, y: f32) -> [u8; 4] {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let (x0, y0) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let px = |xx: i32, yy: i32| img.get_pixel(xx.clamp(0, w - 1) as u32, yy.clamp(0, h - 1) as u32).0;
    let (p00, p10, p01, p11) = (px(x0, y0), px(x0 + 1, y0), px(x0, y0 + 1), px(x0 + 1, y0 + 1));
    let mut out = [255u8; 4];
    for c in 0..3 {
        let top = p00[c] as f32 * (1.0 - fx) + p10[c] as f32 * fx;
        let bottom = p01[c] as f32 * (1.0 - fx) + p11[c] as f32 * fx;
        out[c] = (top * (1.0 - fy) + bottom * fy).round() as u8;
    }
    out
}

pub const EMBED: usize = 128;

/// 128 numbers, scaled to length 1, that describe who is in an aligned face. None when the
/// matcher is not installed or cannot run.
pub fn embed(aligned: &RgbaImage) -> Option<Vec<f32>> {
    let run = ai::load(&FACE_MATCH, FACE_MATCH.side)?;
    let input: Tensor = tract_ndarray::Array4::from_shape_fn((1, 3, 112, 112), |(_, c, y, x)| aligned.get_pixel(x as u32, y as u32)[c] as f32).into();
    let out = run.run(tvec!(input.into())).ok()?;
    let v: Vec<f32> = out.first()?.to_plain_array_view::<f32>().ok()?.iter().copied().collect();
    if v.len() != EMBED {
        return None;
    }
    let len = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    Some(v.into_iter().map(|x| x / len).collect())
}

/// How alike two faces are, from -1 to 1; above about 0.36 they are the same person.
pub fn similarity(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// How alike a new face must be to a group to join it.
pub const JOIN: f32 = 0.58;

/// A person's group: the faces in it, as the numbers `embed` gave.
pub struct Group<'a> {
    pub id: i64,
    pub faces: Vec<&'a [f32]>,
}

/// How well a face fits a group: the average of its closest matches (up to three) among the
/// group's faces, so one odd photo does not decide and a large group is not judged by a blurry one.
pub fn fit(group: &[&[f32]], face: &[f32]) -> f32 {
    let mut sims: Vec<f32> = group.iter().map(|g| similarity(g, face)).collect();
    sims.sort_by(|a, b| b.total_cmp(a));
    let k = sims.len().min(3);
    if k == 0 { -1.0 } else { sims[..k].iter().sum::<f32>() / k as f32 }
}

/// The group a face belongs to, if any fits well enough.
pub fn best_group(groups: &[Group], face: &[f32]) -> Option<i64> {
    groups.iter().map(|g| (g.id, fit(&g.faces, face))).filter(|(_, s)| *s >= JOIN).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(id, _)| id)
}

// ---- the catalog side ----------------------------------------------------------------------------

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;
use rusqlite::params;

use crate::catalog::{row_to_photo, Catalog, Photo, PHOTO_COLS};

/// A face ready to be stored.
pub struct NewFace {
    /// Box as fractions (0 to 1) of the upright picture.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
    pub emb: Vec<f32>,
    /// A small upright picture of the face (JPEG), for lists.
    pub crop: Vec<u8>,
}

/// A face that might be a named person, waiting for the user to say yes or no.
#[derive(Clone, Debug)]
pub struct Maybe {
    pub face: i64,
    pub photo: i64,
    pub crop: Vec<u8>,
}

/// New faces that might be one named person.
#[derive(Clone, Debug)]
pub struct Suggestion {
    pub person: i64,
    pub name: String,
    pub faces: Vec<Maybe>,
}

/// A new face is offered to a named person (instead of joining them silently) when it fits them
/// at least this well and no other group fits clearly better.
pub const MAYBE: f32 = 0.50;

/// Where a new face goes: `(group, suggested person)`. A face that fits a named person (even only
/// a little) is held back as a suggestion, so nobody is added to a named person without a yes.
pub fn place(groups: &[Group], named: &std::collections::HashSet<i64>, face: &[f32]) -> (Option<i64>, Option<i64>) {
    let fits: Vec<(i64, f32)> = groups.iter().map(|g| (g.id, fit(&g.faces, face))).collect();
    let best_named = fits.iter().filter(|(id, _)| named.contains(id)).max_by(|a, b| a.1.total_cmp(&b.1)).copied();
    let best_any_unnamed = fits.iter().filter(|(id, s)| !named.contains(id) && *s >= JOIN).max_by(|a, b| a.1.total_cmp(&b.1)).copied();
    if let Some((id, s)) = best_named
        && s >= MAYBE
        && best_any_unnamed.is_none_or(|(_, u)| s + 0.05 >= u)
    {
        return (None, Some(id));
    }
    (best_any_unnamed.map(|(id, _)| id), None)
}

/// A group of faces that look like one person.
#[derive(Clone, Debug)]
pub struct Person {
    pub id: i64,
    /// Empty until the user names them.
    pub name: String,
    pub hidden: bool,
    /// How many photos they are in.
    pub photos: i64,
    pub avatar: Vec<u8>,
}

fn pack(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn unpack(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

impl Catalog {
    /// Photos whose faces have not been looked for yet (virtual copies share their original's).
    pub fn faces_unscanned(&self) -> Vec<Photo> {
        let sql = format!("SELECT {PHOTO_COLS} FROM photos WHERE copy_of IS NULL AND id NOT IN (SELECT photo_id FROM face_scans) ORDER BY id");
        let Ok(mut st) = self.conn().prepare(&sql) else { return Vec::new() };
        st.query_map([], row_to_photo).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// Everything stored about faces, for placing new ones: person id and each face's numbers.
    pub fn face_numbers(&self) -> Vec<(i64, Vec<f32>)> {
        let Ok(mut st) = self.conn().prepare("SELECT person_id, emb FROM faces WHERE person_id IS NOT NULL") else { return Vec::new() };
        st.query_map([], |r| Ok((r.get::<_, i64>(0)?, unpack(&r.get::<_, Vec<u8>>(1)?)))).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    pub fn new_person(&self) -> Option<i64> {
        self.conn().execute("INSERT INTO people(name) VALUES('')", []).ok()?;
        Some(self.conn().last_insert_rowid())
    }

    /// Stores what was found in a photo (possibly nothing) and notes the photo as looked at.
    /// `people` gives each face's person.
    pub fn add_faces(&self, photo_id: i64, faces: &[NewFace], people: &[Option<i64>]) {
        self.add_faces_with(photo_id, faces, people, &vec![None; faces.len()]);
    }
    /// Like `add_faces`, and `suggests` holds the named person a face might be (still unconfirmed).
    pub fn add_faces_with(&self, photo_id: i64, faces: &[NewFace], people: &[Option<i64>], suggests: &[Option<i64>]) {
        for ((f, person), suggest) in faces.iter().zip(people).zip(suggests) {
            let _ = self.conn().execute(
                "INSERT INTO faces(photo_id,x,y,w,h,score,emb,crop,person_id,suggest_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![photo_id, f.x, f.y, f.w, f.h, f.score, pack(&f.emb), f.crop, person, suggest],
            );
        }
        let _ = self.conn().execute("INSERT OR IGNORE INTO face_scans(photo_id) VALUES(?1)", [photo_id]);
    }

    pub fn people(&self) -> Vec<Person> {
        let Ok(mut st) = self.conn().prepare(
            "SELECT p.id, p.name, p.hidden,
                    (SELECT COUNT(DISTINCT photo_id) FROM faces f WHERE f.person_id=p.id),
                    COALESCE((SELECT crop FROM faces f WHERE f.person_id=p.id ORDER BY score*w DESC LIMIT 1), x'')
             FROM people p ORDER BY 4 DESC, p.name COLLATE NOCASE, p.id",
        ) else {
            return Vec::new();
        };
        st.query_map([], |r| Ok(Person { id: r.get(0)?, name: r.get(1)?, hidden: r.get::<_, i64>(2)? != 0, photos: r.get(3)?, avatar: r.get(4)? }))
            .map(|r| r.filter_map(Result::ok).filter(|p| p.photos > 0).collect())
            .unwrap_or_default()
    }

    pub fn rename_person(&self, id: i64, name: &str) {
        let _ = self.conn().execute("UPDATE people SET name=?1 WHERE id=?2", params![name.trim(), id]);
    }

    pub fn hide_person(&self, id: i64, hidden: bool) {
        let _ = self.conn().execute("UPDATE people SET hidden=?1 WHERE id=?2", params![hidden as i64, id]);
    }

    /// Joins one person's faces onto another's. A name already on the target is kept; otherwise
    /// the name carries over.
    /// Faces waiting for a yes or no, grouped by the named person they might be (most first).
    pub fn suggestions(&self) -> Vec<Suggestion> {
        let Ok(mut st) = self.conn().prepare(
            "SELECT f.suggest_id, p.name, f.id, f.photo_id, f.crop FROM faces f JOIN people p ON p.id=f.suggest_id
             WHERE f.person_id IS NULL AND p.name<>'' AND p.hidden=0 ORDER BY f.suggest_id, f.score*f.w DESC",
        ) else {
            return Vec::new();
        };
        let rows: Vec<(i64, String, Maybe)> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, Maybe { face: r.get(2)?, photo: r.get(3)?, crop: r.get(4)? })))
            .map(|r| r.filter_map(Result::ok).collect())
            .unwrap_or_default();
        let mut out: Vec<Suggestion> = Vec::new();
        for (person, name, m) in rows {
            match out.last_mut() {
                Some(s) if s.person == person => s.faces.push(m),
                _ => out.push(Suggestion { person, name, faces: vec![m] }),
            }
        }
        out.sort_by(|a, b| b.faces.len().cmp(&a.faces.len()).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        out
    }
    /// The user's answer for one person's suggestions: `yes` faces join them. `no` faces are not
    /// them, so each goes to the group it fits best, or starts a new one.
    pub fn answer_suggestions(&self, person: i64, yes: &[i64], no: &[i64]) {
        for id in yes {
            let _ = self.conn().execute("UPDATE faces SET person_id=?1, suggest_id=NULL WHERE id=?2 AND person_id IS NULL", params![person, id]);
        }
        if no.is_empty() {
            return;
        }
        let known = self.face_numbers();
        let mut groups: Vec<(i64, Vec<Vec<f32>>)> = Vec::new();
        for (pid, e) in known {
            if pid == person {
                continue;
            }
            match groups.iter_mut().find(|(id, _)| *id == pid) {
                Some((_, v)) => v.push(e),
                None => groups.push((pid, vec![e])),
            }
        }
        for id in no {
            let emb: Option<Vec<f32>> = self.conn().query_row("SELECT emb FROM faces WHERE id=?1", [id], |r| r.get::<_, Vec<u8>>(0)).ok().map(|b| unpack(&b));
            let Some(emb) = emb else { continue };
            let list: Vec<Group> = groups.iter().map(|(gid, v)| Group { id: *gid, faces: v.iter().map(|e| e.as_slice()).collect() }).collect();
            let target = best_group(&list, &emb).or_else(|| self.new_person());
            if let Some(t) = target {
                let _ = self.conn().execute("UPDATE faces SET person_id=?1, suggest_id=NULL, manual=1 WHERE id=?2", params![t, id]);
                match groups.iter_mut().find(|(gid, _)| *gid == t) {
                    Some((_, v)) => v.push(emb),
                    None => groups.push((t, vec![emb])),
                }
            }
        }
    }
    pub fn merge_people(&self, from: i64, into: i64) {
        if from == into {
            return;
        }
        let _ = self.conn().execute("UPDATE faces SET suggest_id=?2 WHERE suggest_id=?1", params![from, into]);
        let _ = self.conn().execute("UPDATE people SET name=(SELECT name FROM people WHERE id=?1) WHERE id=?2 AND name=''", params![from, into]);
        let _ = self.conn().execute("UPDATE faces SET person_id=?2 WHERE person_id=?1", params![from, into]);
        let _ = self.conn().execute("DELETE FROM people WHERE id=?1", [from]);
    }

    /// Takes a photo's faces out of a person's group, for good (they will not be put back by a scan).
    pub fn not_this_person(&self, photo_id: i64, person: i64) {
        let _ = self.conn().execute("UPDATE faces SET person_id=NULL, manual=1 WHERE photo_id=?1 AND person_id=?2", params![photo_id, person]);
    }

    /// Who is in a photo: (person id, name).
    pub fn people_in(&self, photo_id: i64) -> Vec<(i64, String)> {
        let Ok(mut st) = self.conn().prepare("SELECT DISTINCT p.id, p.name FROM faces f JOIN people p ON p.id=f.person_id WHERE f.photo_id=?1 ORDER BY f.x") else { return Vec::new() };
        st.query_map([photo_id], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// Photos that have not been looked at, and how many faces are stored.
    pub fn face_counts(&self) -> (i64, i64) {
        let pending = self.conn().query_row("SELECT COUNT(*) FROM photos WHERE copy_of IS NULL AND id NOT IN (SELECT photo_id FROM face_scans)", [], |r| r.get(0)).unwrap_or(0);
        let faces = self.conn().query_row("SELECT COUNT(*) FROM faces", [], |r| r.get(0)).unwrap_or(0);
        (pending, faces)
    }

    /// Marks photos as already looked at, without looking (for tests on a slice of a library).
    #[doc(hidden)]
    pub fn skip_faces_for_test(&self, ids: &[i64]) {
        for id in ids {
            let _ = self.conn().execute("INSERT OR IGNORE INTO face_scans(photo_id) VALUES(?1)", [id]);
        }
    }

    /// Forgets every face and person, so the next scan starts over.
    pub fn forget_faces(&self) {
        let _ = self.conn().execute_batch("DELETE FROM faces; DELETE FROM people; DELETE FROM face_scans;");
    }
}

/// Progress of a scan.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
    pub faces: usize,
}

/// Looks for faces in every photo not looked at yet and files them under people. Runs on the
/// calling thread (the app starts it on its own); `on` hears about progress.
pub fn scan(catalog_file: &Path, cancel: &AtomicBool, on: impl Fn(ScanProgress)) -> Result<ScanProgress, String> {
    if !ready() {
        return Err("The face models are not installed".into());
    }
    let cat = Catalog::open(catalog_file).map_err(|e| e.to_string())?;
    let todo = cat.faces_unscanned();
    let mut prog = ScanProgress { done: 0, total: todo.len(), faces: 0 };
    on(prog);
    // People so far, with each face's numbers, grown as faces are placed.
    let mut known: Vec<(i64, Vec<Vec<f32>>)> = Vec::new();
    for (pid, e) in cat.face_numbers() {
        match known.iter_mut().find(|(id, _)| *id == pid) {
            Some((_, v)) => v.push(e),
            None => known.push((pid, vec![e])),
        }
    }
    let named: std::collections::HashSet<i64> = cat.people().into_iter().filter(|p| !p.name.is_empty()).map(|p| p.id).collect();
    for chunk in todo.chunks(8) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let found: Vec<(i64, Vec<NewFace>)> = chunk.par_iter().map(|p| (p.id, faces_in(p))).collect();
        cat.begin().map_err(|e| e.to_string())?;
        for (photo_id, faces) in found {
            let mut people = Vec::with_capacity(faces.len());
            let mut suggests = Vec::with_capacity(faces.len());
            for f in &faces {
                let groups: Vec<Group> = known.iter().map(|(id, v)| Group { id: *id, faces: v.iter().map(|e| e.as_slice()).collect() }).collect();
                let (joined, suggested) = place(&groups, &named, &f.emb);
                suggests.push(suggested);
                if suggested.is_some() {
                    // Held back until the user confirms; it joins no group meanwhile.
                    people.push(None);
                    continue;
                }
                let pid = match joined {
                    Some(id) => Some(id),
                    None => cat.new_person().inspect(|id| known.push((*id, Vec::new()))),
                };
                if let Some(id) = pid {
                    if let Some((_, v)) = known.iter_mut().find(|(i, _)| *i == id) {
                        v.push(f.emb.clone());
                    }
                }
                people.push(pid);
            }
            cat.add_faces_with(photo_id, &faces, &people, &suggests);
            prog.faces += faces.len();
        }
        cat.commit().map_err(|e| e.to_string())?;
        prog.done += chunk.len();
        on(prog);
    }
    Ok(prog)
}

/// The faces in one photo, with what is needed to store them. Nothing for photos that cannot be
/// read, so they are not asked about again either.
fn faces_in(p: &Photo) -> Vec<NewFace> {
    let Some(img) = crate::thumbs::load_oriented(p, 1600) else { return Vec::new() };
    let Some(found) = detect(&img) else { return Vec::new() };
    let (w, h) = (img.width() as f32, img.height() as f32);
    found
        .into_iter()
        .filter_map(|f| {
            let aligned = align(&img, &f.marks);
            let emb = embed(&aligned)?;
            let small = imageops::resize(&aligned, 80, 80, imageops::FilterType::Triangle);
            let mut crop = Vec::new();
            let rgb = image::DynamicImage::ImageRgba8(small).to_rgb8();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut crop, 85).encode_image(&rgb).ok()?;
            Some(NewFace { x: (f.x / w).clamp(0.0, 1.0), y: (f.y / h).clamp(0.0, 1.0), w: (f.w / w).min(1.0), h: (f.h / h).min(1.0), score: f.score, emb, crop })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(v: &[f32]) -> Vec<f32> {
        let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        v.iter().map(|x| x / l).collect()
    }

    #[test]
    fn faces_group_by_how_alike_they_are() {
        let a1 = unit(&[1.0, 0.1, 0.0]);
        let a2 = unit(&[1.0, 0.2, 0.05]);
        let b = unit(&[0.0, 1.0, 0.3]);
        let groups = [Group { id: 7, faces: vec![&a1, &a2] }, Group { id: 9, faces: vec![&b] }];
        assert_eq!(best_group(&groups, &unit(&[0.9, 0.15, 0.0])), Some(7));
        assert_eq!(best_group(&groups, &unit(&[0.0, 0.9, 0.35])), Some(9));
        assert_eq!(best_group(&groups, &unit(&[0.0, 0.0, 1.0])), None, "someone new");
        assert_eq!(best_group(&[], &a1), None);
    }

    #[test]
    fn numbers_survive_the_database_and_people_can_be_named_merged_and_hidden() {
        let c = Catalog::open_memory().unwrap();
        let mk = |n: &str| Photo { path: format!("/x/{n}.jpg"), folder: "/x".into(), name: format!("{n}.jpg"), ext: "jpg".into(), ..Default::default() };
        let (p1, p2) = (c.insert(&mk("a")).unwrap().unwrap(), c.insert(&mk("b")).unwrap().unwrap());
        assert_eq!(c.faces_unscanned().len(), 2);
        let e1 = unit(&[1.0, 0.0, 0.5]);
        let face = |emb: &[f32]| NewFace { x: 0.1, y: 0.1, w: 0.3, h: 0.3, score: 0.9, emb: emb.to_vec(), crop: vec![1, 2, 3] };
        let (ann, bob) = (c.new_person().unwrap(), c.new_person().unwrap());
        c.add_faces(p1, &[face(&e1), face(&unit(&[0.0, 1.0, 0.0]))], &[Some(ann), Some(bob)]);
        c.add_faces(p2, &[face(&e1)], &[Some(ann)]);
        assert!(c.faces_unscanned().is_empty());
        let nums = c.face_numbers();
        assert_eq!(nums.len(), 3);
        assert!(nums.iter().any(|(id, v)| *id == ann && similarity(v, &e1) > 0.999));

        let people = c.people();
        assert_eq!(people.len(), 2);
        assert_eq!(people.iter().find(|p| p.id == ann).unwrap().photos, 2);
        c.rename_person(bob, "  Bob ");
        let order: Vec<i64> = c.people().iter().map(|p| p.id).collect();
        assert_eq!(order, vec![ann, bob], "most photos first, named or not (Ann is in 2 photos, Bob in 1)");
        assert_eq!(c.people().iter().find(|p| p.id == bob).unwrap().name, "Bob");
        assert_eq!(c.people_in(p1).len(), 2);

        let both = crate::catalog::Filter { scope: crate::Scope::Person(ann), ..Default::default() };
        assert_eq!(c.query(&both).len(), 2);
        // A virtual copy of a photo shows with the person too.
        let copy = c.make_copy(p2).unwrap();
        assert_eq!(c.query(&both).len(), 3, "{copy}");

        c.not_this_person(p2, ann);
        assert_eq!(c.query(&both).len(), 1, "that photo and its copy are no longer theirs");
        c.merge_people(bob, ann);
        assert_eq!(c.people().len(), 1);
        assert_eq!(c.people()[0].name, "Bob", "the name carries over to the unnamed target");
        c.hide_person(ann, true);
        assert!(c.people()[0].hidden);
        c.forget_faces();
        assert!(c.people().is_empty() && c.face_counts().1 == 0 && c.faces_unscanned().len() == 2);
    }

    #[test]
    fn with_the_models_faces_are_found_aligned_and_matched() {
        let Some(dir) = std::env::var_os("GLINT_FACE_DIR") else { return };
        ai::set_dir_for_this_thread(std::path::PathBuf::from(dir));
        if !ready() {
            return;
        }
        // A flat grey picture has no faces; the matcher still gives unit-length numbers.
        let blank = RgbaImage::from_pixel(640, 480, image::Rgba([120, 120, 120, 255]));
        assert!(detect(&blank).unwrap().is_empty());
        let e = embed(&RgbaImage::from_pixel(112, 112, image::Rgba([90, 80, 70, 255]))).unwrap();
        assert_eq!(e.len(), EMBED);
        assert!((similarity(&e, &e) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn faces_that_might_be_a_named_person_wait_for_a_yes_and_the_rest_go_elsewhere() {
        use std::collections::HashSet;
        let a = unit(&[1.0, 0.1, 0.0]);
        let b = unit(&[0.0, 1.0, 0.3]);
        let groups = [Group { id: 1, faces: vec![&a] }, Group { id: 2, faces: vec![&b] }];
        let named: HashSet<i64> = [1].into();
        // Looks like the named person: held back, not added.
        assert_eq!(place(&groups, &named, &unit(&[0.9, 0.2, 0.0])), (None, Some(1)));
        // Looks like the unnamed group: joins it as before.
        assert_eq!(place(&groups, &named, &unit(&[0.0, 0.9, 0.35])), (Some(2), None));
        // Nobody: new person.
        assert_eq!(place(&groups, &named, &unit(&[0.0, 0.0, 1.0])), (None, None));

        let c = Catalog::open_memory().unwrap();
        let mk = |n: &str| Photo { path: format!("/x/{n}.jpg"), folder: "/x".into(), name: format!("{n}.jpg"), ext: "jpg".into(), ..Default::default() };
        let ids: Vec<i64> = ["a", "b", "c"].iter().map(|n| c.insert(&mk(n)).unwrap().unwrap()).collect();
        let (ann, other) = (c.new_person().unwrap(), c.new_person().unwrap());
        c.rename_person(ann, "Ann");
        let face = |emb: &[f32]| NewFace { x: 0.1, y: 0.1, w: 0.3, h: 0.3, score: 0.9, emb: emb.to_vec(), crop: vec![9] };
        c.add_faces(ids[0], &[face(&a)], &[Some(ann)]);
        c.add_faces(ids[1], &[face(&b)], &[Some(other)]);
        // Two new faces held back for Ann: one really is her, one looks like the other group.
        c.add_faces_with(ids[2], &[face(&unit(&[0.9, 0.2, 0.0])), face(&unit(&[0.0, 0.9, 0.35]))], &[None, None], &[Some(ann), Some(ann)]);
        let s = c.suggestions();
        assert_eq!((s.len(), s[0].person, s[0].faces.len(), s[0].name.as_str()), (1, ann, 2, "Ann"));
        assert_eq!(c.people().iter().find(|p| p.id == ann).unwrap().photos, 1, "not counted until confirmed");
        let (yes, no) = (s[0].faces[0].face, s[0].faces[1].face);
        c.answer_suggestions(ann, &[yes], &[no]);
        assert!(c.suggestions().is_empty());
        let people = c.people();
        assert_eq!(people.iter().find(|p| p.id == ann).unwrap().photos, 2);
        assert_eq!(people.iter().find(|p| p.id == other).unwrap().photos, 2, "the one that was not Ann went to the group it fits");
    }
}
