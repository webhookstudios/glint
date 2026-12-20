//! One photo open for editing: its settings, undo history, and the background thread that draws
//! the edited picture while a slider moves (the newest request always wins).

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use glint_core::develop::{self, Edit};
use glint_core::{Photo, thumbs};

/// Longest side of the picture the sliders work on while editing.
pub const PROXY_EDGE: u32 = 1800;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Compare {
    Off,
    Split,
    Before,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Aspect {
    Free,
    Original,
    /// Width divided by height.
    Fixed(f32),
}

struct Request {
    serial: u64,
    edit: Edit,
    crop_mode: bool,
    want_before: bool,
    /// Draw on a half-size copy (while a slider is being dragged).
    fast: bool,
    /// Also measure color fringing on the full-size picture and report it.
    auto_ca: bool,
    /// Show the picture the way this profile would reproduce it.
    proof: Option<glint_core::proof::Target>,
    /// Also mark the colors the profile cannot show.
    gamut: bool,
}

pub struct Output {
    pub serial: u64,
    pub after: egui::ColorImage,
    pub before: Option<egui::ColorImage>,
    pub hist: [[u32; 64]; 4],
    /// Small copy of the picture before local masks, for masks that find their own area.
    pub mask_src: Option<image::RgbaImage>,
    /// Small copy of the turned and cropped picture with no look applied, sent when the shape changes.
    pub geo_small: Option<image::RgbaImage>,
    /// Size of the turned picture (what crop fractions refer to).
    pub canvas: (u32, u32),
    /// Grey over the colors the proofing profile cannot show.
    pub gamut: Option<egui::ColorImage>,
    pub proof_err: Option<String>,
}

pub enum Msg {
    Failed,
    Ready(Box<Output>),
    /// A small copy of the untouched picture (for auto white balance).
    Sample(image::RgbaImage),
    /// The measured color fringing setting.
    Ca(f32),
}

fn to_color(img: &image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

/// Which tool pane shows beside the picture (Crop and Masks have their own switches).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Pane {
    #[default]
    Edit,
    Presets,
    History,
}

pub struct Dev {
    pub id: i64,
    pub name: String,
    pub edit: Edit,
    pub saved: Edit,
    pub undo: Vec<Edit>,
    pub redo: Vec<Edit>,
    in_gesture: bool,
    tx: Sender<Request>,
    rx: Receiver<Msg>,
    serial: u64,
    sent: Option<(Edit, bool, bool, bool, bool, Option<String>, bool)>,
    /// Show where the picture is blown out (red) or pure black (blue).
    pub clip: bool,
    /// Set by the Lens section's Auto button; the next render also measures color fringing.
    pub want_ca: bool,
    pub ca_note: Option<String>,
    /// Named saved looks for this photo (id, name, created, edit); None until loaded.
    pub snaps: Option<Vec<(i64, String, i64, Edit)>>,
    pub snap_name: String,
    pub clip_tex: Option<egui::TextureHandle>,
    /// Soft proofing: the profile the picture is shown through (None = off), whether to mark
    /// colors it cannot show, and the marks.
    pub proof: Option<glint_core::proof::Target>,
    pub gamut: bool,
    pub gamut_tex: Option<egui::TextureHandle>,
    pub proof_err: Option<String>,
    pub after: Option<egui::TextureHandle>,
    pub before: Option<egui::TextureHandle>,
    pub hist: Option<[[u32; 64]; 4]>,
    pub mask_src: Option<image::RgbaImage>,
    pub geo_small: Option<image::RgbaImage>,
    /// Picking a neutral spot for white balance: the next click on the picture sets it.
    pub pick_wb: bool,
    /// How far the picture is zoomed in on screen (1 fits the window) and where it is moved to.
    pub zoom: f32,
    /// Set by the Z key; the canvas toggles the zoom on its next frame.
    pub zoom_toggle: bool,
    pub pan: egui::Vec2,
    /// Counts new pictures for `mask_src`, so a preview knows when to redraw.
    pub mask_gen: u64,
    pub canvas: (u32, u32),
    pub failed: bool,
    pub compare: Compare,
    pub split: f32,
    pub crop_mode: bool,
    pub aspect: Aspect,
    pub band: usize,
    /// Tone curve channel being edited: 0 all, 1 red, 2 green, 3 blue.
    pub curve_ch: usize,
    pub pane: Pane,
    /// Tab in the Edit pane: 0 light, 1 curve, 2 color, 3 detail, 4 effects.
    pub tab: usize,
    /// Small untouched copy of the picture.
    pub sample: Option<image::RgbaImage>,
    pub last_change: Instant,
    pub raw: bool,
    /// For a RAW photo: the camera named in the file, and the one the user picked for its colour.
    pub camera: String,
    pub profile: Option<String>,
    pub preset_name: String,
    /// The local edits screen (masks and spot removal) is showing.
    pub local_mode: bool,
    pub local: crate::local_ui::LocalState,
}

impl Dev {
    pub fn open(ctx: &egui::Context, photo: &Photo) -> Self {
        let (tx, req_rx) = mpsc::channel::<Request>();
        let (out_tx, rx) = mpsc::channel::<Msg>();
        let (p, ctx2) = (photo.clone(), ctx.clone());
        std::thread::spawn(move || {
            let Some(proxy) = thumbs::load_oriented(&p, PROXY_EDGE) else {
                let _ = out_tx.send(Msg::Failed);
                ctx2.request_repaint();
                return;
            };
            let half = {
                let (w, h) = (proxy.width().div_ceil(2).max(1), proxy.height().div_ceil(2).max(1));
                image::imageops::resize(&proxy, w, h, image::imageops::FilterType::Triangle)
            };
            let _ = out_tx.send(Msg::Sample(image::DynamicImage::ImageRgba8(proxy.clone()).thumbnail(480, 480).to_rgba8()));
            let canvas_of = |e: &Edit| develop::turned_size(proxy.width(), proxy.height(), e);
            let mut before_key: Option<(Edit, bool)> = None;
            let mut geo_key: Option<(Edit, bool)> = None;
            let mut proofer: Option<(String, Result<glint_core::proof::Proofer, String>)> = None;
            while let Ok(mut req) = req_rx.recv() {
                while let Ok(newer) = req_rx.try_recv() {
                    req = newer;
                }
                let base = if req.fast { &half } else { &proxy };
                let after = if req.crop_mode {
                    (develop::color(&develop::geometry(base, &req.edit, false), &Edit { crop: None, ..req.edit.clone() }), None)
                } else {
                    develop::render_with_pre(base, &req.edit, true)
                };
                let (mut after, mask_src) = after;
                let (mut gamut, mut proof_err) = (None, None);
                if let Some(t) = &req.proof {
                    let id = t.id();
                    if proofer.as_ref().is_none_or(|(k, _)| *k != id) {
                        proofer = Some((id, glint_core::proof::Proofer::new(t)));
                    }
                    match &proofer.as_ref().unwrap().1 {
                        Ok(pr) => {
                            let (img, warn) = pr.apply(&after);
                            after = img;
                            if req.gamut {
                                gamut = Some(to_color(&warn));
                            }
                        }
                        Err(e) => proof_err = Some(e.clone()),
                    }
                }
                let hist = develop::histogram(&after);
                let mut before = None;
                if req.want_before && !req.fast {
                    let key = (req.edit.geometry_only(), req.crop_mode);
                    if before_key.as_ref() != Some(&key) {
                        before = Some(to_color(&develop::geometry(&proxy, &req.edit, !req.crop_mode)));
                        before_key = Some(key);
                    }
                }
                let mut geo_small = None;
                if !req.fast {
                    let key = (req.edit.geometry_only(), req.crop_mode);
                    if geo_key.as_ref() != Some(&key) {
                        geo_small = Some(develop::small_copy(&develop::geometry(&proxy, &req.edit, !req.crop_mode)));
                        geo_key = Some(key);
                    }
                }
                if req.auto_ca {
                    let turned = develop::geometry(&proxy, &Edit { rot90: req.edit.rot90, flip_h: req.edit.flip_h, flip_v: req.edit.flip_v, ..Edit::default() }, false);
                    let _ = out_tx.send(Msg::Ca(glint_core::lens::estimate_ca(&turned)));
                }
                let out = Output { serial: req.serial, after: to_color(&after), before, hist, mask_src, geo_small, canvas: canvas_of(&req.edit), gamut, proof_err };
                if out_tx.send(Msg::Ready(Box::new(out))).is_err() {
                    return;
                }
                ctx2.request_repaint();
            }
        });
        let edit = photo.edit.clone().unwrap_or_default();
        Self {
            id: photo.id,
            name: photo.name.clone(),
            saved: edit.clone(),
            edit,
            undo: Vec::new(),
            redo: Vec::new(),
            in_gesture: false,
            tx,
            rx,
            serial: 0,
            sent: None,
            after: None,
            before: None,
            hist: None,
            mask_src: None,
            geo_small: None,
            pick_wb: false,
            zoom: 1.0,
            zoom_toggle: false,
            pan: egui::Vec2::ZERO,
            mask_gen: 0,
            canvas: (photo.shown_size().0.max(1), photo.shown_size().1.max(1)),
            failed: false,
            compare: Compare::Off,
            split: 0.5,
            crop_mode: false,
            aspect: Aspect::Free,
            band: 0,
            curve_ch: 0,
            pane: Pane::Edit,
            tab: 0,
            sample: None,
            clip: false,
            want_ca: false,
            ca_note: None,
            snaps: None,
            snap_name: String::new(),
            clip_tex: None,
            proof: None,
            gamut: true,
            gamut_tex: None,
            proof_err: None,
            last_change: Instant::now(),
            raw: photo.raw,
            camera: photo.camera.clone(),
            profile: photo.profile.clone(),
            preset_name: String::new(),
            local_mode: false,
            local: Default::default(),
        }
    }

    /// Takes finished pictures and asks for a new one when the settings changed. Once per frame.
    /// Draws the picture again (for example after a model was downloaded that masks use).
    pub fn redraw(&mut self) {
        self.sent = None;
    }

    pub fn pump(&mut self, ctx: &egui::Context) {
        let mut newest = None;
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Failed => self.failed = true,
                Msg::Sample(img) => self.sample = Some(img),
                Msg::Ca(v) => {
                    self.edit.lens_ca = v;
                    self.ca_note = Some(if v == 0.0 { "No color fringing found".to_string() } else { "Color fringing set".to_string() });
                }
                Msg::Ready(o) => newest = Some(o),
            }
        }
        if let Some(o) = newest {
            if o.serial == self.serial {
                self.clip_tex = self.clip.then(|| ctx.load_texture(format!("dev-clip-{}", self.id), clip_overlay(&o.after), egui::TextureOptions::NEAREST));
                self.after = Some(ctx.load_texture(format!("dev-after-{}", self.id), o.after, egui::TextureOptions::LINEAR));
                self.gamut_tex = o.gamut.map(|g| ctx.load_texture(format!("dev-gamut-{}", self.id), g, egui::TextureOptions::NEAREST));
                self.proof_err = o.proof_err;
                self.hist = Some(o.hist);
                self.mask_src = o.mask_src;
                if o.geo_small.is_some() {
                    self.geo_small = o.geo_small;
                }
                self.mask_gen += 1;
            }
            if let Some(b) = o.before {
                self.before = Some(ctx.load_texture(format!("dev-before-{}", self.id), b, egui::TextureOptions::LINEAR));
            }
            self.canvas = o.canvas;
        }
        let want_before = self.compare != Compare::Off;
        // While the pointer is down (a slider drag), draw a half-size picture so it keeps up.
        let fast = ctx.input(|i| i.pointer.any_down()) && self.edit != self.saved;
        // Turning the warning on or off asks for a fresh picture so the overlay can be made.
        let key = (self.edit.clone(), self.crop_mode, want_before, fast, self.clip, self.proof.as_ref().map(|t| t.id()), self.gamut);
        let ca = std::mem::take(&mut self.want_ca);
        if (self.sent.as_ref() != Some(&key) || ca) && !self.failed {
            self.serial += 1;
            let _ = self.tx.send(Request { serial: self.serial, edit: self.edit.clone(), crop_mode: self.crop_mode, want_before, fast, auto_ca: ca, proof: self.proof.clone(), gamut: self.gamut });
            self.sent = Some(key);
        }
    }

    /// Call after the screens ran: records undo steps for what changed in this frame.
    pub fn after_ui(&mut self, before_ui: &Edit, pointer_down: bool) {
        if self.edit != *before_ui {
            if !self.in_gesture {
                self.undo.push(before_ui.clone());
                if self.undo.len() > 100 {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.in_gesture = true;
            }
            self.last_change = Instant::now();
        }
        if !pointer_down {
            self.in_gesture = false;
        }
    }

    pub fn undo(&mut self) {
        if let Some(e) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.edit, e));
            self.last_change = Instant::now();
        }
    }

    pub fn redo(&mut self) {
        if let Some(e) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.edit, e));
            self.last_change = Instant::now();
        }
    }

    /// Every state of the edit, oldest first, and which one is showing.
    pub fn states(&self) -> (Vec<&Edit>, usize) {
        let mut v: Vec<&Edit> = self.undo.iter().collect();
        let cur = v.len();
        v.push(&self.edit);
        v.extend(self.redo.iter().rev());
        (v, cur)
    }

    /// Goes to any state in the history list.
    pub fn jump(&mut self, i: usize) {
        let (all, cur) = self.states();
        if i == cur || i >= all.len() {
            return;
        }
        let all: Vec<Edit> = all.into_iter().cloned().collect();
        self.edit = all[i].clone();
        self.undo = all[..i].to_vec();
        self.redo = all[i + 1..].iter().rev().cloned().collect();
        self.last_change = Instant::now();
    }

    pub fn dirty(&self) -> bool {
        self.edit != self.saved
    }
}

// ---- crop dragging -----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handle {
    Move,
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
}

const MIN: f32 = 0.04;

/// Moves or resizes a crop rectangle (x, y, w, h as fractions) by a drag of (dx, dy) fractions.
/// `aspect` is width divided by height in fractions (so it already accounts for the picture's
/// shape); None leaves the shape free.
pub fn drag_crop(start: [f32; 4], h: Handle, dx: f32, dy: f32, aspect: Option<f32>) -> [f32; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (start[0], start[1], start[0] + start[2], start[1] + start[3]);
    if h == Handle::Move {
        let (w, hh) = (x1 - x0, y1 - y0);
        let nx = (x0 + dx).clamp(0.0, 1.0 - w);
        let ny = (y0 + dy).clamp(0.0, 1.0 - hh);
        return [nx, ny, w, hh];
    }
    let west = matches!(h, Handle::W | Handle::NW | Handle::SW);
    let east = matches!(h, Handle::E | Handle::NE | Handle::SE);
    let north = matches!(h, Handle::N | Handle::NW | Handle::NE);
    let south = matches!(h, Handle::S | Handle::SW | Handle::SE);
    if west {
        x0 = (x0 + dx).clamp(0.0, x1 - MIN);
    }
    if east {
        x1 = (x1 + dx).clamp(x0 + MIN, 1.0);
    }
    if north {
        y0 = (y0 + dy).clamp(0.0, y1 - MIN);
    }
    if south {
        y1 = (y1 + dy).clamp(y0 + MIN, 1.0);
    }
    let Some(a) = aspect else { return [x0, y0, x1 - x0, y1 - y0] };
    let corner = (west || east) && (north || south);
    if corner {
        // The opposite corner stays put.
        let (ax, ay) = (if west { start[0] + start[2] } else { start[0] }, if north { start[1] + start[3] } else { start[1] });
        let (mx, my) = (if west { x0 } else { x1 }, if north { y0 } else { y1 });
        let (mut w, mut hh) = ((mx - ax).abs(), (my - ay).abs());
        if w < hh * a {
            w = hh * a;
        } else {
            hh = w / a;
        }
        let avail_w = if west { ax } else { 1.0 - ax };
        let avail_h = if north { ay } else { 1.0 - ay };
        let s = (avail_w / w).min(avail_h / hh).min(1.0);
        let (w, hh) = ((w * s).max(MIN), (hh * s).max(MIN / a.max(0.01)));
        let (nx0, nx1) = if west { (ax - w, ax) } else { (ax, ax + w) };
        let (ny0, ny1) = if north { (ay - hh, ay) } else { (ay, ay + hh) };
        return [nx0, ny0, nx1 - nx0, ny1 - ny0];
    }
    // Edge: the other side follows around the middle.
    let (cx, cy) = (start[0] + start[2] / 2.0, start[1] + start[3] / 2.0);
    if west || east {
        let mut w = x1 - x0;
        let mut hh = w / a;
        if hh > 1.0 {
            hh = 1.0;
            w = a;
        }
        let nx0 = if west { x1 - w } else { x0 };
        let ny0 = (cy - hh / 2.0).clamp(0.0, 1.0 - hh);
        [nx0.clamp(0.0, 1.0 - w), ny0, w, hh]
    } else {
        let mut hh = y1 - y0;
        let mut w = hh * a;
        if w > 1.0 {
            w = 1.0;
            hh = 1.0 / a;
        }
        let ny0 = if north { y1 - hh } else { y0 };
        let nx0 = (cx - w / 2.0).clamp(0.0, 1.0 - w);
        [nx0, ny0.clamp(0.0, 1.0 - hh), w, hh]
    }
}

/// The biggest rectangle of the given shape inside `within` (x, y, w, h fractions), centered on it.
pub fn fit_aspect(within: [f32; 4], aspect: f32) -> [f32; 4] {
    let [x, y, w, h] = within;
    let (nw, nh) = if w / h > aspect { (h * aspect, h) } else { (w, w / aspect) };
    [x + (w - nw) / 2.0, y + (h - nh) / 2.0, nw, nh]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(r: [f32; 4]) -> bool {
        r[0] >= -1e-4 && r[1] >= -1e-4 && r[0] + r[2] <= 1.0001 && r[1] + r[3] <= 1.0001 && r[2] > 0.0 && r[3] > 0.0
    }

    #[test]
    fn moving_stays_inside_the_picture() {
        let r = drag_crop([0.2, 0.2, 0.5, 0.5], Handle::Move, 2.0, -2.0, None);
        assert_eq!(r, [0.5, 0.0, 0.5, 0.5]);
    }

    #[test]
    fn free_resize_follows_the_pointer_and_never_flips() {
        let r = drag_crop([0.2, 0.2, 0.5, 0.5], Handle::SE, 0.1, 0.1, None);
        assert!((r[2] - 0.6).abs() < 1e-5 && (r[3] - 0.6).abs() < 1e-5);
        let r = drag_crop([0.2, 0.2, 0.5, 0.5], Handle::W, 5.0, 0.0, None);
        assert!(r[2] >= MIN - 1e-5 && inside(r));
    }

    #[test]
    fn locked_shape_is_kept_for_every_handle() {
        let a = 1.5;
        for h in [Handle::N, Handle::S, Handle::E, Handle::W, Handle::NE, Handle::NW, Handle::SE, Handle::SW] {
            for (dx, dy) in [(0.1, 0.05), (-0.2, 0.3), (0.5, 0.5), (-0.5, -0.5), (0.0, 0.2)] {
                let r = drag_crop([0.3, 0.3, 0.3, 0.2], h, dx, dy, Some(a));
                assert!(inside(r), "{h:?} {dx},{dy} -> {r:?}");
                assert!((r[2] / r[3] - a).abs() < 0.02, "{h:?} {dx},{dy} -> {r:?} shape {}", r[2] / r[3]);
            }
        }
    }

    #[test]
    fn fitting_a_shape_centers_it() {
        let r = fit_aspect([0.0, 0.0, 1.0, 1.0], 2.0);
        assert!((r[2] - 1.0).abs() < 1e-6 && (r[3] - 0.5).abs() < 1e-6 && (r[1] - 0.25).abs() < 1e-6);
    }
}

#[cfg(test)]
mod history_tests {
    use super::*;

    #[test]
    fn jumping_in_the_history_moves_between_states_and_keeps_undo_and_redo_working() {
        let ctx = egui::Context::default();
        let mut d = Dev::open(&ctx, &Photo::default());
        let steps = [1.0f32, 2.0, 3.0];
        for v in steps {
            let before = d.edit.clone();
            d.edit.exposure = v;
            d.after_ui(&before, false);
        }
        let (all, cur) = d.states();
        assert_eq!((all.len(), cur), (4, 3));
        d.jump(1);
        assert_eq!(d.edit.exposure, 1.0);
        assert_eq!((d.undo.len(), d.redo.len()), (1, 2));
        d.redo();
        assert_eq!(d.edit.exposure, 2.0);
        d.jump(3);
        assert_eq!(d.edit.exposure, 3.0);
        d.undo();
        d.undo();
        d.undo();
        assert_eq!(d.edit.exposure, 0.0);
        d.jump(99);
        assert_eq!(d.edit.exposure, 0.0);
    }
}

/// Red where a pixel has a channel at (nearly) full, blue where all channels are (nearly) black.
pub fn clip_overlay(img: &egui::ColorImage) -> egui::ColorImage {
    let pixels = img
        .pixels()
        .iter()
        .map(|c| {
            let mx = c.r().max(c.g()).max(c.b());
            if mx >= 253 {
                egui::Color32::from_rgba_unmultiplied(235, 40, 40, 190)
            } else if mx <= 2 {
                egui::Color32::from_rgba_unmultiplied(40, 90, 245, 190)
            } else {
                egui::Color32::TRANSPARENT
            }
        })
        .collect();
    egui::ColorImage::new(img.size(), pixels)
}

#[cfg(test)]
mod clip_tests {
    use super::*;

    #[test]
    fn overlay_marks_blown_and_black_pixels_only() {
        let px = vec![egui::Color32::from_rgb(255, 200, 200), egui::Color32::from_gray(128), egui::Color32::BLACK];
        let o = clip_overlay(&egui::ColorImage::new([3, 1], px));
        let o = o.pixels();
        assert!(o[0].r() > 150 && o[0].a() > 100);
        assert_eq!(o[1], egui::Color32::TRANSPARENT);
        assert!(o[2].b() > 150 && o[2].a() > 100);
    }
}
