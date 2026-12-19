//! The local edits screen: masks (brush, linear and radial gradients) with their own adjustments,
//! and spot removal. The panel lists them; the picture shows handles to move them.

use egui::{Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use glint_core::local::{Local, Shape, Spot, Stroke as Paint, Weights};
use sedge_kit::{self as kit, icons};

use crate::dev::Dev;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    /// Just look at and move the handles.
    Move,
    /// Painting into the selected brush mask.
    Brush,
    /// Clicking adds spots.
    Spot,
    /// Clicking the picture picks the color for a color-range mask.
    Pick,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BrushCfg {
    pub size: f32,
    pub feather: f32,
    pub flow: f32,
    pub erase: bool,
}

impl Default for BrushCfg {
    fn default() -> Self {
        Self { size: 0.035, feather: 0.6, flow: 1.0, erase: false }
    }
}

/// State of the local edits screen, kept with the open photo.
pub struct LocalState {
    pub tool: Tool,
    pub sel: Option<usize>,
    pub sel_spot: Option<usize>,
    pub brush: BrushCfg,
    pub spot_size: f32,
    pub spot_heal: bool,
    pub show_mask: bool,
    /// Set by the Subject options' Download button; the screen turns it into an action.
    pub get_model: Option<usize>,
    mask_tex: Option<(Local, f32, u64, egui::TextureHandle)>,
}

impl Default for LocalState {
    fn default() -> Self {
        Self { tool: Tool::Move, sel: None, sel_spot: None, brush: BrushCfg::default(), spot_size: 0.025, spot_heal: true, show_mask: false, get_model: None, mask_tex: None }
    }
}

// ---- canvas --------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Grab {
    SpotAt(usize),
    SpotFrom(usize),
    LinA,
    LinB,
    RadC,
    RadX,
    RadY,
}

fn to_screen(r: Rect, n: [f32; 2]) -> Pos2 {
    Pos2::new(r.left() + n[0] * r.width(), r.top() + n[1] * r.height())
}

fn to_norm(r: Rect, p: Pos2) -> [f32; 2] {
    [((p.x - r.left()) / r.width()).clamp(0.0, 1.0), ((p.y - r.top()) / r.height()).clamp(0.0, 1.0)]
}

/// Draws the mask handles and takes mouse input on the picture. `r` is where the picture is drawn.
pub fn overlay(ui: &mut Ui, dev: &mut Dev, r: Rect) {
    let p = kit::palette(ui.ctx());
    let long_px = r.width().max(r.height());
    let aspect = r.width() / r.height().max(1.0);
    let st = &mut dev.local;

    // The selected mask as a red wash.
    if st.show_mask
        && let Some(i) = st.sel
        && let Some(l) = dev.edit.locals.get(i)
    {
        let stale = st.mask_tex.as_ref().is_none_or(|(old, a, g, _)| old != l || (*a - aspect).abs() > 1e-3 || *g != dev.mask_gen);
        if stale {
            let (w, h) = if aspect >= 1.0 { (256usize, (256.0 / aspect).round().max(1.0) as usize) } else { ((256.0 * aspect).round().max(1.0) as usize, 256) };
            let wt = match (&dev.mask_src, l.shape.from_picture()) {
                (Some(src), true) => Weights::for_picture(&l.shape, src),
                _ => Weights::new(&l.shape, w as u32, h as u32),
            };
            let mut px = Vec::with_capacity(w * h);
            for y in 0..h {
                for x in 0..w {
                    let mut m = wt.at(x as f32 + 0.5, y as f32 + 0.5, w as u32, h as u32);
                    if l.invert {
                        m = 1.0 - m;
                    }
                    px.push(Color32::from_rgba_unmultiplied(235, 60, 60, (m * 150.0) as u8));
                }
            }
            let tex = ui.ctx().load_texture("local-mask", egui::ColorImage::new([w, h], px), egui::TextureOptions::LINEAR);
            st.mask_tex = Some((l.clone(), aspect, dev.mask_gen, tex));
        }
        if let Some((_, _, _, tex)) = &st.mask_tex {
            ui.painter().image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
    }

    // Handles that can be picked up.
    let mut handles: Vec<(Grab, Pos2)> = Vec::new();
    let line = Stroke::new(1.6, Color32::WHITE);
    let shadow = Stroke::new(3.2, Color32::from_black_alpha(110));
    let painter = ui.painter().with_clip_rect(r.expand(30.0));
    let circle = |c: Pos2, rad: f32, sel: bool| {
        painter.circle_stroke(c, rad, shadow);
        painter.circle_stroke(c, rad, Stroke::new(if sel { 2.0 } else { 1.2 }, if sel { Color32::WHITE } else { Color32::from_white_alpha(170) }));
    };
    for (i, s) in dev.edit.spots.iter().enumerate() {
        let sel = st.sel_spot == Some(i);
        let (a, f) = (to_screen(r, s.at), to_screen(r, s.from));
        let rad = (s.radius * long_px).max(4.0);
        circle(a, rad, sel);
        if sel {
            painter.circle_stroke(f, rad, Stroke::new(2.0, p.accent));
            painter.line_segment([a, f], Stroke::new(1.2, p.accent));
        }
        handles.push((Grab::SpotAt(i), a));
        if sel {
            handles.push((Grab::SpotFrom(i), f));
        }
    }
    if let Some(i) = st.sel
        && let Some(l) = dev.edit.locals.get(i)
    {
        match &l.shape {
            Shape::Linear { a, b } => {
                let (pa, pb) = (to_screen(r, *a), to_screen(r, *b));
                let d = pb - pa;
                let n = if d.length() > 1.0 { Vec2::new(-d.y, d.x).normalized() } else { Vec2::new(0.0, 1.0) };
                for q in [pa, pb] {
                    painter.line_segment([q - n * 4000.0, q + n * 4000.0], shadow);
                    painter.line_segment([q - n * 4000.0, q + n * 4000.0], Stroke::new(1.2, Color32::from_white_alpha(if q == pa { 230 } else { 120 })));
                }
                painter.line_segment([pa, pb], shadow);
                painter.line_segment([pa, pb], line);
                handles.push((Grab::LinA, pa));
                handles.push((Grab::LinB, pb));
            }
            Shape::Radial { c, r: rr, angle, .. } => {
                let ctr = to_screen(r, *c);
                let (sin, cos) = angle.to_radians().sin_cos();
                let pts: Vec<Pos2> = (0..=64)
                    .map(|k| {
                        let t = k as f32 / 64.0 * std::f32::consts::TAU;
                        let (u, v) = (t.cos() * rr[0] * long_px, t.sin() * rr[1] * long_px);
                        ctr + Vec2::new(u * cos - v * sin, u * sin + v * cos)
                    })
                    .collect();
                painter.add(egui::Shape::line(pts.clone(), shadow));
                painter.add(egui::Shape::line(pts, line));
                handles.push((Grab::RadC, ctr));
                handles.push((Grab::RadX, ctr + Vec2::new(cos, sin) * rr[0] * long_px));
                handles.push((Grab::RadY, ctr + Vec2::new(-sin, cos) * rr[1] * long_px));
            }
            _ => {}
        }
    }
    for (g, pos) in &handles {
        let spot_dest = matches!(g, Grab::SpotAt(_));
        if spot_dest {
            continue;
        }
        painter.circle_filled(*pos, 6.5, Color32::WHITE);
        painter.circle_stroke(*pos, 6.5, Stroke::new(1.0, Color32::from_black_alpha(140)));
    }

    let resp = ui.interact(r, ui.scope_id().with("local-canvas"), Sense::click_and_drag());
    let hover = ui.input(|i| i.pointer.hover_pos()).filter(|q| r.contains(*q));
    let key = egui::Id::unique(("local-grab", dev.id));
    let near = |pos: Pos2| handles.iter().filter(|(_, hp)| hp.distance(pos) < 14.0).min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos))).map(|(g, _)| *g);
    // A spot's own circle also picks it up.
    let spot_discs: Vec<(Pos2, f32)> = dev.edit.spots.iter().map(|s| (to_screen(r, s.at), (s.radius * long_px).max(8.0))).collect();
    let spot_hit = |pos: Pos2| spot_discs.iter().position(|(c, rad)| c.distance(pos) <= *rad);
    let painting = st.tool == Tool::Brush && st.sel.is_some_and(|i| matches!(dev.edit.locals.get(i).map(|l| &l.shape), Some(Shape::Brush { .. })));

    if resp.drag_started()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let grab = if painting && st.tool == Tool::Brush { None } else { near(pos).or_else(|| spot_hit(pos).map(Grab::SpotAt)) };
        ui.data_mut(|d| d.insert_temp(key, grab));
        if let Some(Grab::SpotAt(i) | Grab::SpotFrom(i)) = grab {
            st.sel_spot = Some(i);
        }
        if grab.is_none() && painting && let Some(i) = st.sel {
            let b = st.brush;
            if let Some(Local { shape: Shape::Brush { strokes }, .. }) = dev.edit.locals.get_mut(i) {
                strokes.push(Paint { pts: vec![to_norm(r, pos)], size: b.size, feather: b.feather, flow: b.flow, erase: b.erase });
            }
        }
    }
    if resp.dragged()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let grab: Option<Grab> = ui.data(|d| d.get_temp::<Option<Grab>>(key)).flatten();
        let n = to_norm(r, pos);
        match grab {
            Some(Grab::SpotAt(i)) => {
                if let Some(s) = dev.edit.spots.get_mut(i) {
                    let d = [s.from[0] - s.at[0], s.from[1] - s.at[1]];
                    s.at = n;
                    s.from = [(n[0] + d[0]).clamp(0.0, 1.0), (n[1] + d[1]).clamp(0.0, 1.0)];
                }
            }
            Some(Grab::SpotFrom(i)) => {
                if let Some(s) = dev.edit.spots.get_mut(i) {
                    s.from = n;
                }
            }
            Some(g @ (Grab::LinA | Grab::LinB)) => {
                if let Some(i) = st.sel
                    && let Some(Local { shape: Shape::Linear { a, b }, .. }) = dev.edit.locals.get_mut(i)
                {
                    if g == Grab::LinA { *a = n } else { *b = n }
                }
            }
            Some(g @ (Grab::RadC | Grab::RadX | Grab::RadY)) => {
                if let Some(i) = st.sel
                    && let Some(Local { shape: Shape::Radial { c, r: rr, angle, .. }, .. }) = dev.edit.locals.get_mut(i)
                {
                    let ctr = to_screen(r, *c);
                    match g {
                        Grab::RadC => *c = n,
                        Grab::RadX => rr[0] = (pos.distance(ctr) / long_px).clamp(0.01, 1.5),
                        _ => rr[1] = (pos.distance(ctr) / long_px).clamp(0.01, 1.5),
                    }
                    let _ = angle;
                }
            }
            None if painting => {
                if let Some(i) = st.sel
                    && let Some(Local { shape: Shape::Brush { strokes }, .. }) = dev.edit.locals.get_mut(i)
                    && let Some(s) = strokes.last_mut()
                    && s.pts.last().is_none_or(|l| (l[0] - n[0]).hypot(l[1] - n[1]) > 0.0015)
                {
                    s.pts.push(n);
                }
            }
            None => {}
        }
    }
    if resp.clicked()
        && st.tool == Tool::Pick
        && let Some(pos) = resp.interact_pointer_pos()
        && let Some(i) = st.sel
        && let Some(src) = &dev.mask_src
    {
        let n = to_norm(r, pos);
        let (hue, sat) = glint_core::select::pick_hue(src, n[0], n[1]);
        if let Some(Local { shape: Shape::Color { hue: hh, sat_min, .. }, .. }) = dev.edit.locals.get_mut(i) {
            *hh = hue;
            *sat_min = (sat * 0.5).clamp(0.08, 0.6);
        }
        st.tool = Tool::Move;
    } else if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        if painting {
            let b = st.brush;
            if let Some(i) = st.sel
                && let Some(Local { shape: Shape::Brush { strokes }, .. }) = dev.edit.locals.get_mut(i)
            {
                strokes.push(Paint { pts: vec![to_norm(r, pos)], size: b.size, feather: b.feather, flow: b.flow, erase: b.erase });
            }
        } else if st.tool == Tool::Spot {
            if let Some(i) = spot_hit(pos) {
                st.sel_spot = Some(i);
            } else {
                let mut s = Spot::new(to_norm(r, pos), st.spot_size, aspect);
                s.heal = st.spot_heal;
                dev.edit.spots.push(s);
                st.sel_spot = Some(dev.edit.spots.len() - 1);
            }
        } else if let Some(i) = spot_hit(pos) {
            st.sel_spot = Some(i);
        }
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| d.remove::<Option<Grab>>(key));
    }

    // Cursor: a ring the size of the brush or the next spot.
    if let Some(pos) = hover {
        let ring = match st.tool {
            Tool::Brush if painting => Some(st.brush.size),
            Tool::Spot => Some(st.spot_size),
            _ => None,
        };
        if let Some(sz) = ring {
            let rad = (sz * long_px).max(3.0);
            painter.circle_stroke(pos, rad, Stroke::new(3.0, Color32::from_black_alpha(120)));
            painter.circle_stroke(pos, rad, Stroke::new(1.4, if st.brush.erase && st.tool == Tool::Brush { Color32::from_rgb(255, 120, 110) } else { Color32::WHITE }));
            ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Crosshair);
        } else if near(pos).is_some() {
            ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Grab);
        }
    }
    let _ = CornerRadius::ZERO;
}

// ---- panel ---------------------------------------------------------------------------------------

fn value_slider(ui: &mut Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, scale: f32, _unit: &str) {
    let mut shown = *v * scale;
    crate::develop_ui::slider_plain(ui, label, &mut shown, (*range.start() * scale)..=(*range.end() * scale), 1.0, 0);
    *v = shown / scale;
}

fn adj_slider(ui: &mut Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, step: f64, decimals: usize) {
    crate::develop_ui::slider(ui, label, v, range, step, decimals);
}

fn small_header(ui: &mut Ui, text: &str) {
    crate::develop_ui::head(ui, text, false);
}

fn new_name(locals: &[Local], base: &str) -> String {
    let n = locals.iter().filter(|l| l.kind() == base).count() + 1;
    format!("{base} {n}")
}

pub fn panel(ui: &mut Ui, dev: &mut Dev) {
    let p = kit::palette(ui.ctx());
    crate::develop_ui::pane_title(ui, "Local edits");
    ui.label(RichText::new("Change just part of the picture.").small().color(p.muted));

    small_header(ui, "Add a mask");
    let mut add: Option<Shape> = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        if ui.button(format!("{}  Brush", icons::PAINT_BRUSH)).on_hover_text("Paint the area to change").clicked() {
            add = Some(Shape::Brush { strokes: Vec::new() });
        }
        if ui.button(format!("{}  Linear", icons::GRADIENT)).on_hover_text("A graduated band, like for a sky").clicked() {
            add = Some(Shape::Linear { a: [0.5, 0.2], b: [0.5, 0.55] });
        }
        if ui.button(format!("{}  Radial", icons::CIRCLE_DASHED)).on_hover_text("An oval, inside or outside").clicked() {
            add = Some(Shape::Radial { c: [0.5, 0.5], r: [0.28, 0.2], angle: 0.0, feather: 0.5 });
        }
        if ui.button(format!("{}  Sky", icons::CLOUD)).on_hover_text("Finds the sky for you").clicked() {
            add = Some(Shape::Sky { sensitivity: 0.5, feather: 0.2 });
        }
        if ui.button(format!("{}  Subject", icons::USER_FOCUS)).on_hover_text("Finds the main thing in the picture").clicked() {
            add = Some(Shape::Subject { sensitivity: 0.5, feather: 0.2 });
        }
        if ui.button(format!("{}  Brightness", icons::SUN_HORIZON)).on_hover_text("Everything between two brightness levels").clicked() {
            add = Some(Shape::Luminance { lo: 0.0, hi: 0.35, feather: 0.4 });
        }
        if ui.button(format!("{}  Color", icons::EYEDROPPER)).on_hover_text("Everything near one color").clicked() {
            add = Some(Shape::Color { hue: 210.0, range: 30.0, sat_min: 0.25, feather: 0.4 });
        }
    });
    if let Some(shape) = add {
        let kind = Local::new(shape.clone(), "").kind();
        let name = new_name(&dev.edit.locals, kind);
        let is_brush = matches!(shape, Shape::Brush { .. });
        let from_picture = shape.from_picture();
        dev.edit.locals.push(Local::new(shape, &name));
        dev.local.sel = Some(dev.edit.locals.len() - 1);
        dev.local.tool = if is_brush { Tool::Brush } else { Tool::Move };
        dev.local.show_mask |= from_picture;
        dev.local.sel_spot = None;
    }

    // The list.
    let mut delete: Option<usize> = None;
    if !dev.edit.locals.is_empty() {
        small_header(ui, "Masks");
        for i in 0..dev.edit.locals.len() {
            let selected = dev.local.sel == Some(i);
            let l = &mut dev.edit.locals[i];
            ui.horizontal(|ui| {
                let eye = if l.on { icons::EYE } else { icons::EYE_SLASH };
                if kit::icon_button_sized(ui, eye, if l.on { "Switch off" } else { "Switch on" }, 16.0, true, None).clicked() {
                    l.on = !l.on;
                }
                let text = RichText::new(&l.name).size(13.5);
                let r = ui.selectable_label(selected, if l.adj.is_zero() { text.color(p.muted) } else { text });
                if r.clicked() {
                    dev.local.sel = Some(i);
                    dev.local.sel_spot = None;
                    dev.local.tool = if matches!(l.shape, Shape::Brush { .. }) { Tool::Brush } else { Tool::Move };
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::icon_button_sized(ui, icons::TRASH, "Delete this mask", 16.0, true, None).clicked() {
                        delete = Some(i);
                    }
                });
            });
        }
    }
    if let Some(i) = delete {
        dev.edit.locals.remove(i);
        dev.local.sel = None;
        dev.local.tool = Tool::Move;
    }

    // The selected mask.
    if let Some(i) = dev.local.sel
        && i < dev.edit.locals.len()
    {
        ui.add_space(6.0);
        let brush_cfg = &mut dev.local.brush;
        let l = &mut dev.edit.locals[i];
        ui.label(RichText::new(&l.name).strong().size(13.5));
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut l.invert, "Invert");
            ui.checkbox(&mut dev.local.show_mask, "Show mask");
        });
        match &mut l.shape {
            Shape::Brush { strokes } => {
                small_header(ui, "Brush");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if kit::pill_small(ui, !brush_cfg.erase, "Paint").clicked() {
                        brush_cfg.erase = false;
                        dev.local.tool = Tool::Brush;
                    }
                    if kit::pill_small(ui, brush_cfg.erase, "Erase").clicked() {
                        brush_cfg.erase = true;
                        dev.local.tool = Tool::Brush;
                    }
                    if dev.local.tool != Tool::Brush && kit::pill_small(ui, false, "Resume painting").clicked() {
                        dev.local.tool = Tool::Brush;
                    }
                });
                value_slider(ui, "Size", &mut brush_cfg.size, 0.005..=0.18, 1000.0, "");
                value_slider(ui, "Feather", &mut brush_cfg.feather, 0.0..=1.0, 100.0, "");
                value_slider(ui, "Flow", &mut brush_cfg.flow, 0.05..=1.0, 100.0, "");
                if !strokes.is_empty() && ui.small_button("Clear the paint").clicked() {
                    strokes.clear();
                }
            }
            Shape::Sky { sensitivity, feather } => {
                small_header(ui, "Sky");
                value_slider(ui, "Reach", sensitivity, 0.0..=1.0, 100.0, "");
                value_slider(ui, "Feather", feather, 0.0..=1.0, 100.0, "");
                if glint_core::ai::installed(&glint_core::ai::SCENE) {
                    ui.label(RichText::new("Found with the sky model on this computer. Raise Reach if some sky is missing, lower it if the mask spills.").small().color(p.muted));
                } else {
                    ui.label(RichText::new("Found from the picture. Raise Reach if some sky is missing, lower it if the mask spills.").small().color(p.muted));
                    ui.label(RichText::new(format!("A sky model is more exact around trees and roofs and ignores white walls indoors ({:.0} MB, runs on this computer).", glint_core::ai::SCENE.size as f32 / 1_000_000.0)).small().color(p.muted));
                    if ui.small_button(format!("{}  Download the sky model", icons::DOWNLOAD_SIMPLE)).clicked() {
                        dev.local.get_model = Some(1);
                    }
                }
            }
            Shape::Subject { sensitivity, feather } => {
                small_header(ui, "Subject");
                value_slider(ui, "Reach", sensitivity, 0.0..=1.0, 100.0, "");
                value_slider(ui, "Feather", feather, 0.0..=1.0, 100.0, "");
                if glint_core::ai::installed(&glint_core::ai::SUBJECT) {
                    ui.label(RichText::new("Found with the subject model on this computer. Use Invert for the background.").small().color(p.muted));
                } else {
                    ui.label(RichText::new("Picks what stands out from the edges of the picture. Use Invert for the background.").small().color(p.muted));
                    ui.label(RichText::new(format!("For people, animals and objects, a small model does much better ({:.1} MB, runs on this computer).", glint_core::ai::SUBJECT.size as f32 / 1_000_000.0)).small().color(p.muted));
                    if ui.small_button(format!("{}  Download the subject model", icons::DOWNLOAD_SIMPLE)).clicked() {
                        dev.local.get_model = Some(0);
                    }
                }
            }
            Shape::Luminance { lo, hi, feather } => {
                small_header(ui, "Brightness range");
                value_slider(ui, "From", lo, 0.0..=1.0, 100.0, "");
                value_slider(ui, "To", hi, 0.0..=1.0, 100.0, "");
                value_slider(ui, "Feather", feather, 0.0..=1.0, 100.0, "");
                if *lo > *hi {
                    std::mem::swap(lo, hi);
                }
            }
            Shape::Color { hue, range, sat_min, feather } => {
                small_header(ui, "Color range");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 9.0, { let (r, g, b) = crate::develop_ui::hue_rgb(*hue); Color32::from_rgb(r, g, b) });
                    let on = dev.local.tool == Tool::Pick;
                    if kit::pill_small(ui, on, &format!("{}  Pick from the picture", icons::EYEDROPPER)).clicked() {
                        dev.local.tool = if on { Tool::Move } else { Tool::Pick };
                    }
                });
                crate::develop_ui::slider_plain(ui, "Hue", hue, 0.0..=360.0, 1.0, 0);
                value_slider(ui, "Range", range, 1.0..=90.0, 1.0, "");
                value_slider(ui, "Color amount", sat_min, 0.0..=1.0, 100.0, "");
                value_slider(ui, "Feather", feather, 0.0..=1.0, 100.0, "");
            }
            Shape::Linear { .. } => {
                ui.label(RichText::new("Drag the two dots. Full effect at the first line, none at the second.").small().color(p.muted));
            }
            Shape::Radial { angle, feather, .. } => {
                small_header(ui, "Shape");
                value_slider(ui, "Feather", feather, 0.0..=1.0, 100.0, "");
                adj_slider(ui, "Turn", angle, -90.0..=90.0, 1.0, 0);
                ui.label(RichText::new("Drag the centre to move it and the side dots to resize.").small().color(p.muted));
            }
        }
        let dirty = !l.adj.is_zero();
        let a = &mut l.adj;
        if crate::develop_ui::head(ui, "What it changes", dirty) {
            *a = Default::default();
        }
        adj_slider(ui, "Temperature", &mut a.temp, -100.0..=100.0, 1.0, 0);
        adj_slider(ui, "Tint", &mut a.tint, -100.0..=100.0, 1.0, 0);
        adj_slider(ui, "Exposure", &mut a.exposure, -4.0..=4.0, 0.01, 2);
        adj_slider(ui, "Contrast", &mut a.contrast, -100.0..=100.0, 1.0, 0);
        adj_slider(ui, "Highlights", &mut a.highlights, -100.0..=100.0, 1.0, 0);
        adj_slider(ui, "Shadows", &mut a.shadows, -100.0..=100.0, 1.0, 0);
        adj_slider(ui, "Whites", &mut a.whites, -100.0..=100.0, 1.0, 0);
        adj_slider(ui, "Blacks", &mut a.blacks, -100.0..=100.0, 1.0, 0);
        adj_slider(ui, "Vibrance", &mut a.vibrance, -100.0..=100.0, 1.0, 0);
        adj_slider(ui, "Saturation", &mut a.saturation, -100.0..=100.0, 1.0, 0);
    }

    // Spot removal.
    crate::develop_ui::head(ui, "Spot removal", false);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let on = dev.local.tool == Tool::Spot;
        if kit::pill_small(ui, on, &format!("{}  Click to add spots", icons::BANDAIDS)).clicked() {
            dev.local.tool = if on { Tool::Move } else { Tool::Spot };
        }
    });
    if dev.local.tool == Tool::Spot {
        small_header(ui, "Next spot");
        value_slider(ui, "Size", &mut dev.local.spot_size, 0.005..=0.12, 1000.0, "");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if kit::pill_small(ui, dev.local.spot_heal, "Heal").on_hover_text("Matches brightness and color to the surroundings").clicked() {
                dev.local.spot_heal = true;
            }
            if kit::pill_small(ui, !dev.local.spot_heal, "Clone").on_hover_text("Copies the source exactly").clicked() {
                dev.local.spot_heal = false;
            }
        });
        ui.label(RichText::new("Click a blemish. Drag the circles to pick a better source.").small().color(p.muted));
    }
    let mut remove_spot: Option<usize> = None;
    if let Some(i) = dev.local.sel_spot
        && let Some(s) = dev.edit.spots.get_mut(i)
    {
        small_header(ui, &format!("Spot {}", i + 1));
        value_slider(ui, "Size", &mut s.radius, 0.005..=0.12, 1000.0, "");
        value_slider(ui, "Feather", &mut s.feather, 0.0..=1.0, 100.0, "");
        value_slider(ui, "Opacity", &mut s.opacity, 0.0..=1.0, 100.0, "");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if kit::pill_small(ui, s.heal, "Heal").clicked() {
                s.heal = true;
            }
            if kit::pill_small(ui, !s.heal, "Clone").clicked() {
                s.heal = false;
            }
            if ui.small_button("Remove spot").clicked() {
                remove_spot = Some(i);
            }
        });
    }
    if let Some(i) = remove_spot {
        dev.edit.spots.remove(i);
        dev.local.sel_spot = None;
    }
    if !dev.edit.spots.is_empty() {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} spot{}", dev.edit.spots.len(), if dev.edit.spots.len() == 1 { "" } else { "s" })).small().color(p.muted));
            if ui.small_button("Remove all").clicked() {
                dev.edit.spots.clear();
                dev.local.sel_spot = None;
            }
        });
    }

    ui.add_space(6.0);
    ui.label(RichText::new("Masks and spots follow the finished picture, so set the crop first.").small().color(p.muted));
    let _ = Sense::hover();
}
