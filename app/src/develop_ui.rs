//! The Develop screen: the bar on top, the picture (with before/after and the crop tool) and
//! the sliders on the right.

use std::ops::RangeInclusive;

use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use glint_core::develop::{self, Edit, HSL_BANDS};
use glint_core::proof::Target;
use sedge_kit::{self as kit, icons};

use crate::dev::{Aspect, Compare, Dev, Handle, Pane, drag_crop, fit_aspect};
use crate::state::{Action, Studio};
use crate::widgets::{self, GOLD};

// ---- top bar -----------------------------------------------------------------------------------

pub fn show_bar(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    let Some(dev) = s.dev.as_mut() else { return };
    let mut leave = false;
    let mut export = false;
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if kit::icon_button(ui, icons::ARROW_LEFT, "Back to the photo (Esc)").clicked() {
            leave = true;
        }
        ui.label(RichText::new(&dev.name).strong());
        if dev.dirty() || dev.edit != Edit::default() {
            ui.label(RichText::new(if dev.dirty() { "Saving…" } else { "Edited" }).small().color(p.muted));
        }
        ui.add_space(8.0);
        if kit::icon_button_sized(ui, icons::ARROW_COUNTER_CLOCKWISE, "Undo (Ctrl+Z)", 18.0, !dev.undo.is_empty(), Some("nothing to undo yet")).clicked() {
            dev.undo();
        }
        if kit::icon_button_sized(ui, icons::ARROW_CLOCKWISE, "Redo (Ctrl+Shift+Z)", 18.0, !dev.redo.is_empty(), Some("nothing to redo")).clicked() {
            dev.redo();
        }
        ui.add_space(8.0);
        let mut cmp = dev.compare;
        ui.scope(|ui| {
            ui.set_width(210.0);
            kit::segmented(ui, "compare", &mut cmp, &[(Compare::Off, "After"), (Compare::Split, "Split"), (Compare::Before, "Before")]);
        });
        dev.compare = cmp;
        ui.add_space(6.0);
        if kit::icon_button(ui, icons::WARNING, if dev.clip { "Hide clipping warning (J)" } else { "Show where the picture is blown out (red) or pure black (blue) (J)" }).clicked() {
            dev.clip = !dev.clip;
        }
        proof_controls(ui, dev, &mut s.settings, &s.paths.config, &mut s.actions);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::suggested_button(ui, "Done").clicked() {
                leave = true;
            }
            if ui.button("Export").clicked() {
                export = true;
            }
        });
    });
    if export {
        s.actions.push(Action::OpenExport);
    }
    if leave {
        s.actions.push(Action::LeaveDevelop);
    }
}

/// The soft-proofing button, and when it is on, the profile menu and the out-of-range switch.
fn proof_controls(ui: &mut Ui, dev: &mut crate::dev::Dev, settings: &mut glint_core::settings::Settings, config: &std::path::Path, actions: &mut Vec<Action>) {
    let p = kit::palette(ui.ctx());
    let target = Target::from_id(&settings.proof).unwrap_or(Target::Srgb);
    let on = dev.proof.is_some();
    if tool_toggle(ui, on, icons::PRINTER, if on { "Stop soft proofing (Y)" } else { "Soft proof: see the picture the way a printer or another color space would show it (Y)" }).clicked() {
        dev.proof = if on { None } else { Some(target.clone()) };
    }
    if !on {
        return;
    }
    let mut chosen: Option<Target> = None;
    let mut browse = false;
    egui::ComboBox::from_id_salt("proof-target").selected_text(target.label()).width(170.0).show_ui(ui, |ui| {
        for t in Target::BUILT_IN {
            if ui.selectable_label(t == target, t.label()).clicked() {
                chosen = Some(t);
            }
        }
        let found = glint_core::proof::installed_profiles();
        if !found.is_empty() {
            ui.separator();
            ui.label(RichText::new("On this computer").small().color(p.muted));
            for t in found {
                if ui.selectable_label(t == target, t.label()).clicked() {
                    chosen = Some(t);
                }
            }
        }
        ui.separator();
        if ui.button("Choose a profile file…").clicked() {
            browse = true;
            ui.close();
        }
    });
    ui.checkbox(&mut dev.gamut, "Mark colors it can't show").on_hover_text("Grey over colors the profile cannot reproduce. A profile wider than sRGB, like Display P3, can show everything an sRGB picture has.");
    if let Some(e) = &dev.proof_err {
        ui.label(RichText::new(e).small().color(Color32::from_rgb(220, 90, 80)));
    }
    if let Some(t) = chosen {
        settings.proof = t.id();
        settings.save(config);
        dev.proof = Some(t);
    }
    if browse {
        actions.push(Action::ChooseProfile);
    }
}

fn tool_toggle(ui: &mut Ui, on: bool, icon: &str, tip: &str) -> egui::Response {
    let p = kit::palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    if on {
        ui.painter().rect_filled(rect, CornerRadius::same(9), p.accent_bg);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(9), p.hover);
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(19.0), if on { p.accent_fg } else { p.fg });
    resp.on_hover_text(tip)
}

// ---- canvas ------------------------------------------------------------------------------------

fn fit_rect(area: Rect, w: f32, h: f32) -> Rect {
    let a = w / h.max(1.0);
    let size = if area.width() / area.height().max(1.0) > a { Vec2::new(area.height() * a, area.height()) } else { Vec2::new(area.width(), area.width() / a) };
    Rect::from_center_size(area.center(), size)
}

const FULL_UV: Rect = Rect { min: Pos2::ZERO, max: Pos2::new(1.0, 1.0) };

pub fn show_canvas(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    let area = ui.max_rect();
    let Some(dev) = s.dev.as_mut() else { return };
    if dev.failed {
        ui.painter().text(area.center(), Align2::CENTER_CENTER, "This photo can't be opened for editing", FontId::proportional(15.0), p.muted);
        return;
    }
    let Some(after) = dev.after.clone() else {
        ui.painter().text(area.center(), Align2::CENTER_CENTER, "Opening…", FontId::proportional(15.0), p.muted);
        return;
    };
    let res = after.resolution_vec2();
    let fit = fit_rect(area.shrink(20.0), res.x, res.y);
    let plain_mode = !dev.crop_mode && !dev.local_mode && !dev.pick_wb && dev.compare != Compare::Split;
    // Panning with the main button only when nothing else on the picture uses it.
    let pan_resp = plain_mode.then(|| ui.interact(area, ui.scope_id().with("pan"), Sense::click_and_drag()));
    view_input(ui, dev, area, fit, pan_resp.as_ref());
    let r = zoomed_rect(fit, dev.zoom, dev.pan);
    let tint = Color32::WHITE;
    let compare = if dev.crop_mode { Compare::Off } else { dev.compare };
    match (compare, dev.before.clone()) {
        (Compare::Before, Some(b)) => {
            ui.painter().image(b.id(), r, FULL_UV, tint);
            tag(ui, r.left_top() + Vec2::new(10.0, 10.0), "Before");
        }
        (Compare::Split, Some(b)) => {
            let x = r.left() + r.width() * dev.split;
            ui.painter().with_clip_rect(Rect::from_min_max(r.min, Pos2::new(x, r.bottom()))).image(b.id(), r, FULL_UV, tint);
            ui.painter().with_clip_rect(Rect::from_min_max(Pos2::new(x, r.top()), r.max)).image(after.id(), r, FULL_UV, tint);
            ui.painter().line_segment([Pos2::new(x, r.top()), Pos2::new(x, r.bottom())], Stroke::new(2.0, Color32::WHITE));
            let grip = Rect::from_center_size(Pos2::new(x, r.center().y), Vec2::new(26.0, 26.0));
            let resp = ui.interact(Rect::from_min_max(Pos2::new(x - 12.0, r.top()), Pos2::new(x + 12.0, r.bottom())), ui.scope_id().with("split"), Sense::drag());
            ui.painter().circle_filled(grip.center(), 13.0, Color32::from_black_alpha(170));
            ui.painter().text(grip.center(), Align2::CENTER_CENTER, icons::ARROWS_HORIZONTAL, FontId::proportional(16.0), Color32::WHITE);
            if resp.dragged() {
                dev.split = ((ui.input(|i| i.pointer.interact_pos()).map(|q| q.x).unwrap_or(x) - r.left()) / r.width()).clamp(0.02, 0.98);
            }
            resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            tag(ui, r.left_top() + Vec2::new(10.0, 10.0), "Before");
            tag(ui, Pos2::new(r.right() - 62.0, r.top() + 10.0), "After");
        }
        _ => {
            ui.painter().image(after.id(), r, FULL_UV, tint);
            if dev.clip && let Some(c) = &dev.clip_tex {
                ui.painter().image(c.id(), r, FULL_UV, Color32::WHITE);
            }
            if dev.proof.is_some() && dev.gamut && let Some(g) = &dev.gamut_tex {
                ui.painter().image(g.id(), r, FULL_UV, Color32::WHITE);
            }
        }
    }
    if dev.crop_mode {
        crop_overlay(ui, dev, r);
    } else if dev.local_mode && compare == Compare::Off {
        crate::local_ui::overlay(ui, dev, r);
    } else if dev.pick_wb {
        wb_pick(ui, dev, r);
    }
    if dev.zoom > 1.0 {
        let pct = r.width() * ui.ctx().pixels_per_point() / res.x * 100.0;
        tag(ui, Pos2::new(area.right() - 250.0, area.bottom() - 34.0), &format!("{pct:.0}%  ·  double-click or Z to fit"));
    }
    if dev.raw {
        tag(ui, Pos2::new(area.left() + 14.0, area.bottom() - 34.0), "RAW: edited from the camera's raw data");
    }
}

/// Click something that should be neutral grey or white and the white balance follows.
fn wb_pick(ui: &mut Ui, dev: &mut Dev, r: Rect) {
    let resp = ui.interact(r, ui.scope_id().with("wb-pick"), Sense::click());
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        dev.pick_wb = false;
        return;
    }
    if resp.hovered() {
        ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Crosshair);
        if let Some(q) = resp.hover_pos() {
            tag(ui, Pos2::new(r.left() + 10.0, r.bottom() - 34.0), "Click something that should be grey or white");
            ui.painter().circle_stroke(q, 9.0, Stroke::new(3.0, Color32::from_black_alpha(130)));
            ui.painter().circle_stroke(q, 9.0, Stroke::new(1.4, Color32::WHITE));
        }
    }
    if resp.clicked()
        && let Some(q) = resp.interact_pointer_pos()
        && let Some(src) = &dev.geo_small
        && let Some((t, ti)) = develop::white_balance_at(src, (q.x - r.left()) / r.width(), (q.y - r.top()) / r.height())
    {
        dev.edit.temp = t;
        dev.edit.tint = ti;
        dev.pick_wb = false;
    }
}

/// A strip of small pictures along the bottom to hop to another photo without leaving Develop.
pub fn show_filmstrip(ui: &mut Ui, s: &mut Studio) {
    use std::collections::HashSet;
    const CELL: f32 = 62.0;
    const GAP: f32 = 6.0;
    let p = kit::palette(ui.ctx());
    let current = s.viewer;
    let n = s.photos.len();
    if n == 0 {
        return;
    }
    let seen = egui::Id::new("filmstrip-last");
    let moved = ui.data(|d| d.get_temp::<Option<i64>>(seen)) != Some(current);
    ui.data_mut(|d| d.insert_temp(seen, current));
    let mut visible: HashSet<i64> = HashSet::new();
    let mut go: Option<i64> = None;
    let mut pick: Option<(i64, egui::Modifiers)> = None;
    egui::ScrollArea::horizontal().auto_shrink([false, true]).scroll_source(egui::containers::scroll_area::ScrollSource::ALL).show_viewport(ui, |ui, viewport| {
        let (full, _) = ui.allocate_exact_size(Vec2::new(n as f32 * (CELL + GAP), CELL + 4.0), Sense::hover());
        if moved && let Some(i) = current.and_then(|c| s.index_of(c)) {
            let x = full.left() + i as f32 * (CELL + GAP);
            ui.scroll_to_rect(Rect::from_min_size(Pos2::new(x - 2.0 * (CELL + GAP), full.top()), Vec2::new(5.0 * (CELL + GAP), CELL)), Some(egui::Align::Center));
        }
        let from = ((viewport.min.x / (CELL + GAP)).floor() as usize).saturating_sub(1);
        let to = (((viewport.max.x / (CELL + GAP)).ceil() as usize) + 1).min(n);
        for idx in from..to {
            let photo = s.photos[idx].clone();
            visible.insert(photo.id);
            let rect = Rect::from_min_size(Pos2::new(full.left() + idx as f32 * (CELL + GAP), full.top() + 2.0), Vec2::splat(CELL));
            let resp = ui.interact(rect, ui.scope_id().with(("film", photo.id)), Sense::click());
            let here = Some(photo.id) == current;
            ui.painter().rect_filled(rect, CornerRadius::same(6), p.card_bg);
            match s.loader.thumb(&photo) {
                Some(Some(tex)) => {
                    let ta = tex.resolution()[0] as f32 / tex.resolution()[1].max(1) as f32;
                    let inner = rect.shrink(3.0);
                    let size = if ta >= 1.0 { Vec2::new(inner.width(), inner.width() / ta) } else { Vec2::new(inner.height() * ta, inner.height()) };
                    ui.painter().image(tex.id(), Rect::from_center_size(inner.center(), size), FULL_UV, if photo.flag < 0 { Color32::from_white_alpha(90) } else { Color32::WHITE });
                }
                _ => {}
            }
            if here {
                ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(2.5, p.accent), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.5, p.muted), egui::StrokeKind::Inside);
            }
            if photo.copy_of.is_some() {
                ui.painter().text(Pos2::new(rect.left() + 4.0, rect.bottom() - 3.0), egui::Align2::LEFT_BOTTOM, icons::COPY_SIMPLE, egui::FontId::proportional(11.0), Color32::WHITE);
            }
            if photo.edit.is_some() {
                ui.painter().circle_filled(Pos2::new(rect.right() - 8.0, rect.top() + 8.0), 3.5, p.accent);
            }
            if s.selected.contains(&photo.id) && !here {
                ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(2.0, p.accent.gamma_multiply(0.7)), egui::StrokeKind::Inside);
                ui.painter().circle_filled(Pos2::new(rect.left() + 9.0, rect.top() + 9.0), 4.5, p.accent);
            }
            if resp.clicked() {
                let m = ui.input(|i| i.modifiers);
                if m.command || m.shift {
                    pick = Some((photo.id, m));
                } else if !here {
                    go = Some(photo.id);
                }
            }
            resp.on_hover_text(&photo.name);
        }
    });
    s.loader.tidy(&visible, &HashSet::new());
    if let Some((id, m)) = pick {
        s.click_pick(id, m);
    }
    if let Some(id) = go {
        s.actions.push(Action::Develop(id));
    }
}

/// The picture's place on screen when zoomed in (1.0 is the fitted size).
fn zoomed_rect(fit: Rect, zoom: f32, pan: Vec2) -> Rect {
    Rect::from_center_size(fit.center() + pan, fit.size() * zoom)
}

/// The pan that keeps the point `q` of the screen still while the zoom goes from `zoom` to `new`.
fn pan_after_zoom(fit: Rect, zoom: f32, pan: Vec2, q: Pos2, new: f32) -> Vec2 {
    let c0 = fit.center() + pan;
    let c1 = q + (c0 - q) * (new / zoom);
    c1 - fit.center()
}

/// Keeps a zoomed picture from being dragged out of sight.
fn clamp_pan(area: Rect, fit: Rect, zoom: f32, pan: Vec2) -> Vec2 {
    let half = fit.size() * zoom / 2.0;
    let (mx, my) = ((half.x + area.width() / 2.0 - 80.0).max(0.0), (half.y + area.height() / 2.0 - 80.0).max(0.0));
    Vec2::new(pan.x.clamp(-mx, mx), pan.y.clamp(-my, my))
}

/// Scroll to zoom toward the pointer, drag to move, double-click to jump between fitted and close up.
fn view_input(ui: &mut Ui, dev: &mut Dev, area: Rect, fit: Rect, pan_resp: Option<&egui::Response>) {
    let hover = ui.input(|i| i.pointer.hover_pos()).filter(|q| area.contains(*q));
    let scroll = if hover.is_some() { ui.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
    if let (Some(q), true) = (hover, scroll != 0.0) {
        let new = (dev.zoom * (scroll * 0.0025).exp()).clamp(1.0, 8.0);
        dev.pan = pan_after_zoom(fit, dev.zoom, dev.pan, q, new);
        dev.zoom = new;
    }
    if std::mem::take(&mut dev.zoom_toggle) {
        toggle_zoom(dev, fit, hover.unwrap_or(area.center()));
    }
    if hover.is_some() && ui.input(|i| i.pointer.middle_down()) {
        dev.pan += ui.input(|i| i.pointer.delta());
    }
    if let Some(pr) = pan_resp {
        if pr.dragged() && dev.zoom > 1.0 {
            dev.pan += pr.drag_delta();
            ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Grabbing);
        } else if pr.hovered() && dev.zoom > 1.0 {
            ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Grab);
        }
        if pr.double_clicked() {
            toggle_zoom(dev, fit, pr.interact_pointer_pos().unwrap_or(area.center()));
        }
    }
    if dev.zoom <= 1.001 {
        dev.zoom = 1.0;
        dev.pan = Vec2::ZERO;
    } else {
        dev.pan = clamp_pan(area, fit, dev.zoom, dev.pan);
    }
}

/// Fitted to close up (about three times) at `q`, or back.
pub fn toggle_zoom(dev: &mut Dev, fit: Rect, q: Pos2) {
    if dev.zoom > 1.0 {
        dev.zoom = 1.0;
        dev.pan = Vec2::ZERO;
    } else {
        dev.pan = pan_after_zoom(fit, 1.0, dev.pan, q, 3.0);
        dev.zoom = 3.0;
    }
}

fn tag(ui: &Ui, pos: Pos2, text: &str) {
    let g = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(12.0), Color32::WHITE);
    let r = Rect::from_min_size(pos, g.size() + Vec2::new(14.0, 8.0));
    ui.painter().rect_filled(r, CornerRadius::same(7), Color32::from_black_alpha(150));
    ui.painter().galley(r.min + Vec2::new(7.0, 4.0), g, Color32::WHITE);
}

fn crop_overlay(ui: &mut Ui, dev: &mut Dev, r: Rect) {
    let p = kit::palette(ui.ctx());
    let c = dev.edit.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let crop_rect = |c: [f32; 4]| Rect::from_min_size(Pos2::new(r.left() + c[0] * r.width(), r.top() + c[1] * r.height()), Vec2::new(c[2] * r.width(), c[3] * r.height()));
    let cr = crop_rect(c);
    let dim = Color32::from_black_alpha(150);
    let painter = ui.painter();
    painter.rect_filled(Rect::from_min_max(r.min, Pos2::new(r.right(), cr.top())), 0.0, dim);
    painter.rect_filled(Rect::from_min_max(Pos2::new(r.left(), cr.bottom()), r.max), 0.0, dim);
    painter.rect_filled(Rect::from_min_max(Pos2::new(r.left(), cr.top()), Pos2::new(cr.left(), cr.bottom())), 0.0, dim);
    painter.rect_filled(Rect::from_min_max(Pos2::new(cr.right(), cr.top()), Pos2::new(r.right(), cr.bottom())), 0.0, dim);
    painter.rect_stroke(cr, 0.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Outside);
    for i in 1..3 {
        let f = i as f32 / 3.0;
        let line = Stroke::new(1.0, Color32::from_white_alpha(90));
        painter.line_segment([Pos2::new(cr.left() + cr.width() * f, cr.top()), Pos2::new(cr.left() + cr.width() * f, cr.bottom())], line);
        painter.line_segment([Pos2::new(cr.left(), cr.top() + cr.height() * f), Pos2::new(cr.right(), cr.top() + cr.height() * f)], line);
    }
    let handles = [
        (Handle::NW, cr.left_top()),
        (Handle::NE, cr.right_top()),
        (Handle::SW, cr.left_bottom()),
        (Handle::SE, cr.right_bottom()),
        (Handle::N, cr.center_top()),
        (Handle::S, cr.center_bottom()),
        (Handle::W, cr.left_center()),
        (Handle::E, cr.right_center()),
    ];
    for (_, pos) in handles {
        painter.circle_filled(pos, 6.0, Color32::WHITE);
        painter.circle_stroke(pos, 6.0, Stroke::new(1.0, Color32::from_black_alpha(120)));
    }
    let resp = ui.interact(r.expand(14.0), ui.scope_id().with("crop"), Sense::click_and_drag());
    let key = egui::Id::unique(("crop-drag", dev.id));
    let size_px = Vec2::new(dev.canvas.0 as f32, dev.canvas.1 as f32);
    let aspect_n = match dev.aspect {
        Aspect::Free => None,
        Aspect::Original => Some(1.0),
        Aspect::Fixed(a) => Some(a * size_px.y / size_px.x),
    };
    if resp.drag_started()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let pick = handles.iter().find(|(_, hp)| hp.distance(pos) < 14.0).map(|(h, _)| *h).or_else(|| cr.contains(pos).then_some(Handle::Move));
        ui.data_mut(|d| d.insert_temp(key, pick.map(|h| (h, c))));
    }
    if resp.dragged() {
        let drag: Option<(Handle, [f32; 4])> = ui.data(|d| d.get_temp::<Option<(Handle, [f32; 4])>>(key)).flatten();
        if let Some((h, start)) = drag {
            let d = resp.drag_delta();
            // Total movement since the drag began, kept in the data so edges don't drift.
            let tot: Vec2 = ui.data_mut(|dm| {
                let t = dm.get_temp::<Vec2>(key.with("tot")).unwrap_or(Vec2::ZERO) + d;
                dm.insert_temp(key.with("tot"), t);
                t
            });
            let new = drag_crop(start, h, tot.x / r.width(), tot.y / r.height(), aspect_n.filter(|a| *a > 0.0));
            dev.edit.crop = Some(new);
        }
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| {
            d.remove::<Vec2>(key.with("tot"));
        });
    }
    let _ = (p, GOLD);
    if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
        let icon = if let Some((h, _)) = handles.iter().find(|(_, hp)| hp.distance(pos) < 14.0) {
            match h {
                Handle::N | Handle::S => egui::CursorIcon::ResizeVertical,
                Handle::E | Handle::W => egui::CursorIcon::ResizeHorizontal,
                Handle::NE | Handle::SW => egui::CursorIcon::ResizeNeSw,
                _ => egui::CursorIcon::ResizeNwSe,
            }
        } else if cr.contains(pos) {
            egui::CursorIcon::Grab
        } else {
            egui::CursorIcon::Default
        };
        ui.output_mut(|o| o.cursor_icon = icon);
    }
    // Size readout.
    let (pw, ph) = ((c[2] * size_px.x).round(), (c[3] * size_px.y).round());
    tag(ui, Pos2::new(cr.left(), cr.bottom() + 8.0), &format!("{pw:.0} × {ph:.0}"));
}

// ---- right panel -------------------------------------------------------------------------------

pub(crate) fn slider(ui: &mut Ui, label: &str, v: &mut f32, range: RangeInclusive<f32>, step: f64, decimals: usize) {
    slider_with(ui, label, v, range, step, decimals, None, false);
}

/// Like `slider`, for settings that have no neutral middle (sizes, opacity): shown as a plain number.
pub(crate) fn slider_plain(ui: &mut Ui, label: &str, v: &mut f32, range: RangeInclusive<f32>, step: f64, decimals: usize) {
    slider_with(ui, label, v, range, step, decimals, None, true);
}

/// A slider whose track shows the colors the setting moves between (temperature, tint).
fn slider_grad(ui: &mut Ui, label: &str, v: &mut f32, range: RangeInclusive<f32>, step: f64, decimals: usize, ends: [Color32; 3]) {
    slider_with(ui, label, v, range, step, decimals, Some(ends), false);
}

/// One compact row: the name, a thin track (filled from the middle for settings that go both
/// ways) and the value. Drag anywhere on the row; double-click puts it back to zero.
fn slider_with(ui: &mut Ui, label: &str, v: &mut f32, range: RangeInclusive<f32>, step: f64, decimals: usize, grad: Option<[Color32; 3]>, plain: bool) {
    let p = kit::palette(ui.ctx());
    let (lo, hi) = (*range.start(), *range.end());
    let id = ui.next_auto_id();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let (label_w, value_w) = (98.0, 40.0);
    // The number on the right can be typed into (double-click it); everything else is the slider.
    let value_rect = Rect::from_min_max(Pos2::new(rect.right() - value_w, rect.top()), rect.max);
    let resp = ui.interact(Rect::from_min_max(rect.min, Pos2::new(value_rect.left(), rect.bottom())), id, Sense::click_and_drag());
    let vresp = ui.interact(value_rect, id.with("value"), Sense::click());
    let edit_id = id.with("typed");
    let mut typed: Option<String> = ui.data(|d| d.get_temp::<String>(edit_id));
    if vresp.double_clicked() && typed.is_none() {
        typed = Some(if plain { format!("{:.*}", decimals, *v) } else { format!("{:.*}", decimals, *v) });
        ui.data_mut(|d| d.insert_temp(edit_id, typed.clone().unwrap()));
        ui.memory_mut(|m| m.request_focus(id.with("typed-field")));
    }
    let track = Rect::from_min_max(Pos2::new(rect.left() + label_w, rect.center().y - 1.5), Pos2::new(rect.right() - value_w - 6.0, rect.center().y + 1.5));
    let hit = track.expand2(Vec2::new(6.0, 0.0));
    if let Some(pos) = resp.interact_pointer_pos()
        && (resp.dragged() || resp.drag_started() || resp.clicked())
    {
        let t = ((pos.x - hit.left() - 6.0) / track.width()).clamp(0.0, 1.0);
        let raw = lo + t * (hi - lo);
        let snapped = if step > 0.0 { ((raw as f64 / step).round() * step) as f32 } else { raw };
        *v = snapped.clamp(lo, hi);
    }
    if resp.double_clicked() {
        if !plain {
            *v = 0.0f32.clamp(lo, hi);
        }
    }
    let changed = plain || *v != 0.0;
    let at = |x: f32| track.left() + (x - lo) / (hi - lo) * track.width();
    let paint = ui.painter();
    paint.text(Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(12.5), if changed { p.fg } else { p.muted });
    match grad {
        Some(c) => {
            let n = 28;
            for i in 0..n {
                let (a, b) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
                let m = (a + b) / 2.0;
                let col = if m < 0.5 { kit::mix(c[0], c[1], m * 2.0) } else { kit::mix(c[1], c[2], (m - 0.5) * 2.0) };
                paint.rect_filled(Rect::from_min_max(Pos2::new(track.left() + a * track.width(), track.top()), Pos2::new(track.left() + b * track.width() + 0.5, track.bottom())), 0.0, col);
            }
        }
        None => {
            paint.rect_filled(track, CornerRadius::same(2), kit::mix(p.line, p.fg, 0.12));
            let from = if lo < 0.0 { at(0.0) } else { track.left() };
            let (x0, x1) = (from.min(at(*v)), from.max(at(*v)));
            if x1 - x0 > 0.5 {
                paint.rect_filled(Rect::from_min_max(Pos2::new(x0, track.top()), Pos2::new(x1, track.bottom())), CornerRadius::same(2), p.accent);
            }
        }
    }
    let hot = resp.hovered() || resp.dragged();
    paint.circle_filled(Pos2::new(at(*v), track.center().y), if hot { 6.5 } else { 5.5 }, p.header_bg);
    paint.circle_stroke(Pos2::new(at(*v), track.center().y), if hot { 6.5 } else { 5.5 }, Stroke::new(1.6, if changed { p.accent } else { p.muted }));
    if let Some(mut buf) = typed {
        let field = ui.put(value_rect.shrink2(Vec2::new(0.0, 2.0)), egui::TextEdit::singleline(&mut buf).id(id.with("typed-field")).font(FontId::proportional(12.0)).align(Align2::RIGHT_CENTER).desired_width(value_w));
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if esc {
            ui.data_mut(|d| d.remove::<String>(edit_id));
        } else if enter || field.lost_focus() {
            if let Ok(n) = buf.trim().trim_start_matches('+').parse::<f32>() {
                *v = n.clamp(lo, hi);
            }
            ui.data_mut(|d| d.remove::<String>(edit_id));
        } else {
            ui.data_mut(|d| d.insert_temp(edit_id, buf));
        }
        return;
    }
    let text = if plain {
        format!("{:.*}", decimals, *v)
    } else if !changed { format!("{:.*}", decimals, 0.0) } else { format!("{:+.*}", decimals, *v) };
    paint.text(Pos2::new(rect.right(), rect.center().y), Align2::RIGHT_CENTER, text, FontId::proportional(12.0), if changed { p.accent } else { p.muted });
    resp.on_hover_text("Drag to change. Double-click to reset. Double-click the number to type one.");
}

/// A bold section title with a Reset link when something in it was changed. True when Reset was
/// clicked.
pub(crate) fn head(ui: &mut Ui, title: &str, dirty: bool) -> bool {
    let p = kit::palette(ui.ctx());
    let mut reset = false;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong().size(13.5).color(p.fg));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if dirty && ui.add(egui::Label::new(RichText::new("Reset").size(12.0).color(p.accent)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                reset = true;
            }
        });
    });
    ui.add_space(2.0);
    reset
}

/// The rail of tools down the left edge of Develop.
pub fn show_rail(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    let ai_on = s.settings.assistant_open;
    let Some(dev) = s.dev.as_mut() else { return };
    let current = if dev.crop_mode {
        1
    } else if dev.local_mode {
        2
    } else {
        match dev.pane {
            Pane::Edit => 0,
            Pane::Presets => 3,
            Pane::History => 4,
        }
    };
    let mut pick: Option<usize> = None;
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.add_space(2.0);
        for (i, (icon, tip)) in [(icons::SLIDERS_HORIZONTAL, "Edit: light, color and detail"), (icons::CROP, "Crop and straighten (C)"), (icons::PAINT_BRUSH, "Local edits: masks and spot removal (M)"), (icons::MAGIC_WAND, "Presets"), (icons::CLOCK_COUNTER_CLOCKWISE, "History")].into_iter().enumerate() {
            if tool_toggle(ui, current == i, icon, tip).clicked() {
                pick = Some(i);
            }
        }
    });
    if let Some(i) = pick {
        dev.crop_mode = i == 1;
        dev.local_mode = i == 2;
        match i {
            0 => dev.pane = Pane::Edit,
            3 => dev.pane = Pane::Presets,
            4 => dev.pane = Pane::History,
            _ => {}
        }
    }
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
        ui.add_space(2.0);
        if tool_toggle(ui, ai_on, icons::SPARKLE, "Assistant (Ctrl+J)").clicked() {
            s.settings.assistant_open = !ai_on;
        }
        let _ = p;
    });
}

/// A serif title for a pane, like the Quill and Dais panes have.
pub(crate) fn pane_title(ui: &mut Ui, text: &str) {
    ui.label(kit::display(text, 19.0));
    ui.add_space(4.0);
}

pub fn show_panel(ui: &mut Ui, s: &mut Studio) {
    let Some(dev) = s.dev.as_mut() else { return };
    let dev: &mut Dev = dev;
    if dev.crop_mode || dev.local_mode || dev.pane != Pane::Edit || dev.tab != 0 {
        dev.pick_wb = false;
    }
    if dev.crop_mode {
        let mut msg: Option<String> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width());
            msg = crop_panel(ui, dev);
        });
        if let Some(m) = msg {
            s.say(m);
        }
        return;
    }
    if dev.local_mode {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width());
            crate::local_ui::panel(ui, dev);
        });
        if let Some(i) = dev.local.get_model.take() {
            s.actions.push(Action::GetModel(i));
        }
        return;
    }
    match dev.pane {
        Pane::Edit => edit_pane(ui, dev, &s.clip, &s.custom_cameras, &mut s.actions),
        Pane::History => {
            pane_title(ui, "History");
            history(ui, dev);
            snapshots(ui, dev, &s.catalog);
        }
        Pane::Presets => {
            let mut save: Option<String> = None;
            presets_pane(ui, dev, &s.user_presets, &mut save);
            if let Some(name) = save {
                let look = Edit { crop: None, angle: 0.0, rot90: 0, flip_h: false, flip_v: false, ..dev.edit.clone() };
                s.user_presets.retain(|(n, _)| *n != name);
                s.user_presets.push((name.clone(), look));
                s.save_presets();
                s.say(format!("Preset “{name}” saved"));
            }
        }
    }
}

fn presets_pane(ui: &mut Ui, dev: &mut Dev, yours: &[(String, Edit)], save: &mut Option<String>) {
    let p = kit::palette(ui.ctx());
    pane_title(ui, "Presets");
    let mut apply: Option<Edit> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Built in").strong().size(13.5));
        ui.add_space(2.0);
        for pr in develop::builtin_presets() {
            if ui.add_sized([ui.available_width(), 28.0], egui::Button::new(pr.name).fill(Color32::TRANSPARENT)).clicked() {
                apply = Some((pr.edit)());
            }
        }
        if !yours.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("Yours").strong().size(13.5));
            ui.add_space(2.0);
            for (name, e) in yours {
                if ui.add_sized([ui.available_width(), 28.0], egui::Button::new(name).fill(Color32::TRANSPARENT)).clicked() {
                    apply = Some(e.clone());
                }
            }
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Save these settings as a preset").strong().size(13.5));
        ui.add_space(2.0);
        let r = ui.add(egui::TextEdit::singleline(&mut dev.preset_name).hint_text("Preset name").desired_width(ui.available_width()));
        let go = ui.input(|i| i.key_pressed(egui::Key::Enter)) && r.lost_focus();
        ui.add_space(4.0);
        if (ui.add_enabled(!dev.preset_name.trim().is_empty(), egui::Button::new("Save preset")).clicked() || go) && !dev.preset_name.trim().is_empty() {
            *save = Some(dev.preset_name.trim().to_string());
            dev.preset_name.clear();
        }
        ui.add_space(6.0);
        ui.label(RichText::new("A preset keeps the look, not the crop.").small().color(p.muted));
    });
    if let Some(e) = apply {
        dev.edit = e.with_geometry_of(&dev.edit);
    }
}

fn edit_pane(ui: &mut Ui, dev: &mut Dev, clip: &Option<Edit>, custom: &[(String, String)], actions: &mut Vec<Action>) {
    pane_title(ui, "Edit");
    histogram(ui, dev);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (i, (icon, tip)) in [(icons::SUN, "Light and white balance"), (icons::CHART_LINE, "Tone curve"), (icons::PALETTE, "Color"), (icons::TARGET, "Detail"), (icons::CIRCLE_HALF, "Effects")].into_iter().enumerate() {
            if tool_toggle(ui, dev.tab == i, icon, tip).clicked() {
                dev.tab = i;
            }
        }
    });
    egui::Panel::bottom("dev_footer").frame(egui::Frame::NONE).show_separator_line(false).show(ui, |ui| {
        ui.add_space(6.0);
        // Wraps when the panel is narrow, so "Reset all" is never cut off.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if ui.button("Copy").on_hover_text("Copy these settings (Ctrl+Shift+C)").clicked() {
                actions.push(Action::CopyEdit);
            }
            if ui.add_enabled(clip.is_some(), egui::Button::new("Paste…")).on_hover_text("Choose what to paste (Ctrl+Alt+V)").clicked() {
                actions.push(Action::OpenPaste);
            }
            if ui.button("Sync…").on_hover_text("Put these settings on the other photos you picked in the strip below, Ctrl+click to pick (Ctrl+Shift+S)").clicked() {
                actions.push(Action::OpenSync);
            }
            if ui.add_enabled(dev.edit != Edit::default(), egui::Button::new("Reset all")).clicked() {
                dev.edit = Edit::default();
            }
        });
        ui.add_space(2.0);
    });
    let tab = dev.tab;
    let Dev { edit: e, sample, band, curve_ch, pick_wb, raw, camera, profile, .. } = dev;
    let d = Edit::default();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        match tab {
            0 => {
                if *raw {
                    camera_row(ui, camera, profile, custom, actions);
                }
                if head(ui, "Light", e.exposure != 0.0 || e.contrast != 0.0 || e.highlights != 0.0 || e.shadows != 0.0 || e.whites != 0.0 || e.blacks != 0.0) {
                    (e.exposure, e.contrast, e.highlights, e.shadows, e.whites, e.blacks) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                }
                if ui.add_enabled(sample.is_some(), egui::Button::new(format!("{}  Auto tone", icons::MAGIC_WAND))).on_hover_text("Sets a clean starting point for the light from this picture").clicked()
                    && let Some(img) = sample
                {
                    let [ex, co, hi, sh, wh, bl] = develop::auto_tone(img);
                    (e.exposure, e.contrast, e.highlights, e.shadows, e.whites, e.blacks) = (ex, co, hi, sh, wh, bl);
                }
                ui.add_space(4.0);
                slider(ui, "Exposure", &mut e.exposure, -4.0..=4.0, 0.01, 2);
                slider(ui, "Contrast", &mut e.contrast, -100.0..=100.0, 1.0, 0);
                slider(ui, "Highlights", &mut e.highlights, -100.0..=100.0, 1.0, 0);
                slider(ui, "Shadows", &mut e.shadows, -100.0..=100.0, 1.0, 0);
                slider(ui, "Whites", &mut e.whites, -100.0..=100.0, 1.0, 0);
                slider(ui, "Blacks", &mut e.blacks, -100.0..=100.0, 1.0, 0);
                if head(ui, "White balance", e.temp != 0.0 || e.tint != 0.0) {
                    (e.temp, e.tint) = (0.0, 0.0);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if ui.add_enabled(sample.is_some(), egui::Button::new("Auto white balance")).on_hover_text("Makes the average color neutral").clicked()
                        && let Some(img) = sample
                    {
                        (e.temp, e.tint) = develop::auto_white_balance(img);
                    }
                    if tool_toggle(ui, *pick_wb, icons::EYEDROPPER, "Pick a neutral spot on the picture").clicked() {
                        *pick_wb = !*pick_wb;
                    }
                });
                ui.add_space(4.0);
                slider_grad(ui, "Temperature", &mut e.temp, -develop::WB_MAX..=develop::WB_MAX, 1.0, 0, [Color32::from_rgb(0x6C, 0x9B, 0xE0), Color32::from_gray(150), Color32::from_rgb(0xE7, 0xB5, 0x65)]);
                ui.label(RichText::new(format!("About {} K", develop::kelvin_for(e.temp))).size(11.0).color(kit::palette(ui.ctx()).muted)).on_hover_text("A rough guide: pictures carry no true temperature. Higher is warmer.");
                slider_grad(ui, "Tint", &mut e.tint, -develop::WB_MAX..=develop::WB_MAX, 1.0, 0, [Color32::from_rgb(0x69, 0xB9, 0x7F), Color32::from_gray(150), Color32::from_rgb(0xD8, 0x7B, 0xBB)]);
            }
            1 => {
                if head(ui, "Tone curve", e.curves.iter().any(|c| !c.is_empty())) {
                    e.curves = Default::default();
                }
                curve_editor(ui, e, curve_ch);
            }
            2 => {
                if head(ui, "Presence", e.vibrance != 0.0 || e.saturation != 0.0 || e.bw) {
                    (e.vibrance, e.saturation, e.bw) = (0.0, 0.0, false);
                }
                ui.checkbox(&mut e.bw, "Black and white");
                ui.add_space(2.0);
                ui.add_enabled_ui(!e.bw, |ui| {
                    slider(ui, "Vibrance", &mut e.vibrance, -100.0..=100.0, 1.0, 0);
                    slider(ui, "Saturation", &mut e.saturation, -100.0..=100.0, 1.0, 0);
                });
                if head(ui, if e.bw { "Black and white mix" } else { "Color mixer" }, e.hsl != d.hsl) {
                    e.hsl = d.hsl;
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let cols = [(0xE0, 0x52, 0x4A), (0xE8, 0x8A, 0x3A), (0xE6, 0xCC, 0x3C), (0x5C, 0xB8, 0x5C), (0x3C, 0xBE, 0xC0), (0x4A, 0x82, 0xE0), (0x8A, 0x62, 0xD8), (0xD8, 0x56, 0xB0)];
                    for (i, (r, g, b)) in cols.iter().enumerate() {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        ui.painter().circle_filled(rect.center(), 8.0, Color32::from_rgb(*r, *g, *b));
                        if *band == i {
                            ui.painter().circle_stroke(rect.center(), 10.5, Stroke::new(2.0, kit::palette(ui.ctx()).fg));
                        } else if e.hsl[i].iter().any(|v| *v != 0.0) {
                            ui.painter().circle_filled(rect.center(), 2.5, Color32::WHITE);
                        }
                        if resp.on_hover_text(HSL_BANDS[i]).clicked() {
                            *band = i;
                        }
                    }
                });
                ui.add_space(4.0);
                let b = &mut e.hsl[*band];
                if !e.bw {
                    slider(ui, "Hue", &mut b[0], -100.0..=100.0, 1.0, 0);
                    slider(ui, "Saturation", &mut b[1], -100.0..=100.0, 1.0, 0);
                }
                slider(ui, "Luminance", &mut b[2], -100.0..=100.0, 1.0, 0);
                if head(ui, "Color grading", e.grade != d.grade || e.grade_balance != 0.0) {
                    e.grade = d.grade;
                    e.grade_balance = 0.0;
                }
                grading(ui, e);
            }
            3 => {
                if head(ui, "Detail", e.clarity != 0.0 || e.sharpen != 0.0 || e.noise != 0.0 || e.noise_color != 0.0 || e.defringe != 0.0) {
                    (e.clarity, e.sharpen, e.noise, e.noise_color, e.defringe) = (0.0, 0.0, 0.0, 0.0, 0.0);
                }
                slider(ui, "Clarity", &mut e.clarity, -100.0..=100.0, 1.0, 0);
                slider(ui, "Sharpening", &mut e.sharpen, 0.0..=100.0, 1.0, 0);
                slider(ui, "Noise", &mut e.noise, 0.0..=100.0, 1.0, 0);
                slider(ui, "Color noise", &mut e.noise_color, 0.0..=100.0, 1.0, 0);
                slider(ui, "Remove halos", &mut e.defringe, 0.0..=100.0, 1.0, 0);
            }
            _ => {
                if head(ui, "Effects", e.vignette != 0.0) {
                    e.vignette = 0.0;
                }
                slider(ui, "Vignette", &mut e.vignette, -100.0..=100.0, 1.0, 0);
            }
        }
        ui.add_space(8.0);
        let p = kit::palette(ui.ctx());
        ui.label(RichText::new("Your original file is never changed.").small().color(p.muted));
    });
}

/// Every step of this editing session, newest first. Click one to go back (or forward) to it.
/// Cameras by brand, built once.
fn camera_brands() -> &'static Vec<(&'static str, Vec<&'static glint_core::camera::Camera>)> {
    static B: std::sync::OnceLock<Vec<(&'static str, Vec<&'static glint_core::camera::Camera>)>> = std::sync::OnceLock::new();
    B.get_or_init(glint_core::camera::brands)
}

/// For a RAW photo: which camera's colors it is developed with. Automatic follows the camera named
/// in the file; the menu lists every camera Glint has colors for, grouped by brand.
fn camera_row(ui: &mut Ui, camera: &str, profile: &Option<String>, custom: &[(String, String)], actions: &mut Vec<Action>) {
    use glint_core::camera as cam;
    let p = kit::palette(ui.ctx());
    let auto = cam::find(None, camera).map(|c| cam::label(c));
    let shown = match (profile, &auto) {
        (Some(c), _) => c.clone(),
        (None, Some(a)) => format!("Automatic ({a})"),
        (None, None) => "Automatic".to_string(),
    };
    ui.label(RichText::new("Camera colors").size(11.0).color(p.muted)).on_hover_text("RAW files carry no finished colors. Glint uses the file's own color data, or a measured table for the camera. Pick another camera here if your body is missing or looks off.");
    ui.menu_button(format!("{shown}  {}", icons::CARET_DOWN), |ui| {
        ui.set_min_width(220.0);
        if ui.radio(profile.is_none(), "Automatic").clicked() {
            actions.push(Action::SetCameraProfile(None));
            ui.close();
        }
        if !custom.is_empty() {
            ui.menu_button(if profile.as_deref().is_some_and(|c| custom.iter().any(|(n, _)| n == c)) { format!("Your cameras  {}", icons::CHECK) } else { "Your cameras".to_string() }, |ui| {
                for (name, json) in custom {
                    ui.horizontal(|ui| {
                        if ui.radio(profile.as_deref() == Some(name.as_str()), name.strip_prefix("Custom: ").unwrap_or(name)).clicked() {
                            actions.push(Action::SetCameraProfile(Some((name.clone(), Some(json.clone())))));
                            ui.close();
                        }
                        if ui.small_button(icons::X).on_hover_text("Forget this camera").clicked() {
                            actions.push(Action::ForgetCustomCamera(name.clone()));
                        }
                    });
                }
            });
        }
        if ui.button(format!("{}  Add colors from a DNG file…", icons::FILE_PLUS)).on_hover_text("Pick a DNG made from this camera's RAW files (for example with a free DNG converter). Glint reads the camera's color data from it and keeps it for your other photos.").clicked() {
            actions.push(Action::AddCameraFromDng);
            ui.close();
        }
        ui.separator();
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for (brand, models) in camera_brands() {
                let on_brand = profile.as_deref().is_some_and(|c| models.iter().any(|m| cam::label(m) == c));
                ui.menu_button(if on_brand { format!("{brand}  {}", icons::CHECK) } else { brand.to_string() }, |ui| {
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        for m in models {
                            let l = cam::label(m);
                            if ui.radio(profile.as_deref() == Some(l.as_str()), m.model).clicked() {
                                actions.push(Action::SetCameraProfile(Some((l, None))));
                                ui.close();
                            }
                        }
                    });
                });
            }
        });
    });
    ui.add_space(6.0);
}

fn history(ui: &mut Ui, dev: &mut Dev) {
    let p = kit::palette(ui.ctx());
    let (rows, cur): (Vec<String>, usize) = {
        let (states, cur) = dev.states();
        let mut rows = vec!["Opened".to_string()];
        for w in states.windows(2) {
            rows.push(w[0].describe_change(w[1]));
        }
        (rows, cur)
    };
    if rows.len() == 1 {
        ui.label(RichText::new("Your changes will be listed here.").small().color(p.muted));
        return;
    }
    let mut go = None;
    egui::ScrollArea::vertical().max_height(220.0).id_salt("history").show(ui, |ui| {
        for (i, label) in rows.iter().enumerate().rev() {
            let now = i == cur;
            let text = RichText::new(label).size(12.5).color(if now { p.accent } else if i > cur { p.muted } else { p.fg });
            if ui.selectable_label(now, text).on_hover_text("Go to this step").clicked() {
                go = Some(i);
            }
        }
    });
    if let Some(i) = go {
        dev.jump(i);
    }
}

/// Named copies of the whole edit, to try a look and come back to another one.
fn snapshots(ui: &mut Ui, dev: &mut Dev, cat: &glint_core::catalog::Catalog) {
    let p = kit::palette(ui.ctx());
    ui.add_space(14.0);
    ui.label(RichText::new("Snapshots").family(kit::display_family()).size(16.0).color(p.fg));
    ui.label(RichText::new("Save the picture as it is now, then switch between looks.").small().color(p.muted));
    ui.add_space(4.0);
    if dev.snaps.is_none() {
        dev.snaps = Some(cat.snapshots(dev.id));
    }
    let mut save = false;
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut dev.snap_name).hint_text("Name (optional)").desired_width(ui.available_width() - 70.0));
        save = ui.button("Save").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
    });
    if save {
        let name = if dev.snap_name.trim().is_empty() { format!("Look {}", dev.snaps.as_ref().map_or(1, |v| v.len() + 1)) } else { dev.snap_name.clone() };
        cat.add_snapshot(dev.id, &name, &dev.edit);
        dev.snap_name.clear();
        dev.snaps = None;
        return;
    }
    let list = dev.snaps.clone().unwrap_or_default();
    if list.is_empty() {
        return;
    }
    ui.add_space(4.0);
    let (mut apply, mut delete): (Option<Edit>, Option<i64>) = (None, None);
    for (id, name, _, edit) in &list {
        let current = *edit == dev.edit;
        ui.horizontal(|ui| {
            let w = ui.available_width() - 30.0;
            let text = RichText::new(name).size(12.5).color(if current { p.accent } else { p.fg });
            if ui.add_sized([w, 22.0], egui::Button::selectable(current, text)).on_hover_text(if current { "This is the current look" } else { "Go to this look (you can undo it)" }).clicked() {
                apply = Some(edit.clone());
            }
            if kit::icon_button(ui, icons::TRASH, "Delete this snapshot").clicked() {
                delete = Some(*id);
            }
        });
    }
    if let Some(e) = apply {
        dev.edit = e;
    }
    if let Some(id) = delete {
        cat.delete_snapshot(id);
        dev.snaps = None;
    }
}

/// Three color wheels: drag inside a wheel to pick the tint (angle is the color, distance is how
/// strong); the slider under it lightens or darkens that range.
fn grading(ui: &mut Ui, e: &mut Edit) {
    let p = kit::palette(ui.ctx());
    let side = ((ui.available_width() - 24.0) / 3.0).clamp(70.0, 110.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (i, name) in ["Shadows", "Midtones", "Highlights"].iter().enumerate() {
            ui.vertical(|ui| {
                ui.set_width(side);
                ui.label(RichText::new(*name).size(12.5).color(if e.grade[i][1] != 0.0 || e.grade[i][2] != 0.0 { p.accent } else { p.muted }));
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click_and_drag());
                let (c, r) = (rect.center(), side / 2.0 - 3.0);
                let paint = ui.painter_at(rect.expand(2.0));
                // A fan of triangles: grey in the middle, full color at the rim.
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(c, Color32::from_gray(70));
                let n = 72;
                for k in 0..=n {
                    let a = k as f32 / n as f32 * std::f32::consts::TAU;
                    let (rr, gg, bb) = hue_rgb(a.to_degrees());
                    mesh.colored_vertex(c + Vec2::new(a.cos(), a.sin()) * r, Color32::from_rgb(rr, gg, bb));
                }
                for k in 0..n as u32 {
                    mesh.add_triangle(0, k + 1, k + 2);
                }
                paint.add(egui::Shape::mesh(mesh));
                paint.circle_stroke(c, r, Stroke::new(1.0, p.line));
                if let Some(pos) = resp.interact_pointer_pos()
                    && (resp.dragged() || resp.clicked())
                {
                    let d = pos - c;
                    e.grade[i][0] = d.y.atan2(d.x).to_degrees().rem_euclid(360.0).round();
                    e.grade[i][1] = (d.length() / r * 100.0).clamp(0.0, 100.0).round();
                }
                if resp.double_clicked() {
                    e.grade[i][1] = 0.0;
                }
                let a = e.grade[i][0].to_radians();
                let dot = c + Vec2::new(a.cos(), a.sin()) * (e.grade[i][1] / 100.0 * r);
                paint.circle_filled(dot, 4.5, Color32::WHITE);
                paint.circle_stroke(dot, 4.5, Stroke::new(1.5, Color32::BLACK));
                resp.on_hover_text("Drag to tint. Double-click to clear.");
                let (track_rect, r2) = ui.allocate_exact_size(Vec2::new(side, 16.0), Sense::click_and_drag());
                let pal = kit::palette(ui.ctx());
                let tr = Rect::from_min_max(Pos2::new(track_rect.left() + 6.0, track_rect.center().y - 1.5), Pos2::new(track_rect.right() - 6.0, track_rect.center().y + 1.5));
                if let Some(pos) = r2.interact_pointer_pos() && (r2.dragged() || r2.clicked()) {
                    e.grade[i][2] = ((pos.x - tr.left()) / tr.width()).clamp(0.0, 1.0) * 200.0 - 100.0;
                }
                if r2.double_clicked() {
                    e.grade[i][2] = 0.0;
                }
                let kx = tr.left() + (e.grade[i][2] + 100.0) / 200.0 * tr.width();
                ui.painter().rect_filled(tr, CornerRadius::same(2), kit::mix(pal.line, pal.fg, 0.12));
                ui.painter().circle_filled(Pos2::new(kx, tr.center().y), 5.0, pal.header_bg);
                ui.painter().circle_stroke(Pos2::new(kx, tr.center().y), 5.0, Stroke::new(1.6, if e.grade[i][2] != 0.0 { pal.accent } else { pal.muted }));
                r2.on_hover_text("Brightness of this range (double-click to reset)");
            });
        }
    });
    ui.add_space(6.0);
    slider(ui, "Balance", &mut e.grade_balance, -100.0..=100.0, 1.0, 0);
    if (e.grade.iter().any(|g| g.iter().any(|v| *v != 0.0)) || e.grade_balance != 0.0) && ui.small_button("Reset color grading").clicked() {
        e.grade = [[0.0; 3]; 3];
        e.grade_balance = 0.0;
    }
}

pub(crate) fn hue_rgb(h: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0) / 60.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let (r, g, b) = match h as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    ((r * 235.0) as u8, (g * 235.0) as u8, (b * 235.0) as u8)
}

/// A tone curve: click to add a point, drag to move it, double-click or right-click to remove.
fn curve_editor(ui: &mut Ui, e: &mut Edit, ch: &mut usize) {
    let p = kit::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (i, name) in ["RGB", "Red", "Green", "Blue"].iter().enumerate() {
            let label = if !e.curves[i].is_empty() { format!("{name} •") } else { (*name).to_string() };
            if kit::pill_small(ui, *ch == i, &label).clicked() {
                *ch = i;
            }
        }
    });
    ui.add_space(4.0);
    let side = (ui.available_width() - 8.0).clamp(120.0, 300.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click_and_drag());
    let tint = [p.fg, Color32::from_rgb(0xE0, 0x52, 0x4A), Color32::from_rgb(0x5C, 0xB8, 0x5C), Color32::from_rgb(0x4A, 0x82, 0xE0)][(*ch).min(3)];
    let pts = &mut e.curves[(*ch).min(3)];
    let to_screen = |q: [f32; 2]| Pos2::new(rect.left() + q[0] * rect.width(), rect.bottom() - q[1] * rect.height());
    let from_screen = |pos: Pos2| [((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0), ((rect.bottom() - pos.y) / rect.height()).clamp(0.0, 1.0)];
    let drag_id = resp.id.with("drag");
    let mut dragging: Option<usize> = ui.data(|d| d.get_temp(drag_id));
    let near = |pts: &Vec<[f32; 2]>, pos: Pos2| pts.iter().position(|q| to_screen(*q).distance(pos) < 11.0);
    if let Some(pos) = resp.interact_pointer_pos() {
        if resp.drag_started() || resp.clicked() {
            dragging = match near(pts, pos) {
                Some(i) => Some(i),
                None if resp.drag_started() || resp.clicked_by(egui::PointerButton::Primary) => {
                    pts.push(from_screen(pos));
                    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
                    near(pts, pos)
                }
                None => None,
            };
        }
        if resp.double_clicked() || resp.secondary_clicked() {
            if let Some(i) = near(pts, pos) {
                pts.remove(i);
                dragging = None;
            }
        } else if resp.dragged()
            && let Some(i) = dragging.filter(|i| *i < pts.len())
        {
            let mut q = from_screen(pos);
            let lo = if i > 0 { pts[i - 1][0] + 0.01 } else { 0.0 };
            let hi = if i + 1 < pts.len() { pts[i + 1][0] - 0.01 } else { 1.0 };
            q[0] = q[0].clamp(lo, hi.max(lo));
            pts[i] = q;
        }
    }
    if !resp.dragged() {
        dragging = None;
    }
    ui.data_mut(|d| match dragging {
        Some(i) => {
            d.insert_temp(drag_id, i);
        }
        None => d.remove::<usize>(drag_id),
    });
    let paint = ui.painter_at(rect);
    paint.rect_filled(rect, CornerRadius::same(6), p.view_bg);
    for k in 1..4 {
        let t = k as f32 / 4.0;
        paint.line_segment([Pos2::new(rect.left() + t * rect.width(), rect.top()), Pos2::new(rect.left() + t * rect.width(), rect.bottom())], Stroke::new(1.0, p.line));
        paint.line_segment([Pos2::new(rect.left(), rect.top() + t * rect.height()), Pos2::new(rect.right(), rect.top() + t * rect.height())], Stroke::new(1.0, p.line));
    }
    paint.line_segment([rect.left_bottom(), rect.right_top()], Stroke::new(1.0, p.muted.gamma_multiply(0.5)));
    let lut = develop::curve_lut(pts);
    let line: Vec<Pos2> = (0..=64).map(|i| {
        let x = i as f32 / 64.0;
        to_screen([x, lut[(x * 255.0).round() as usize]])
    }).collect();
    paint.add(egui::Shape::line(line, Stroke::new(2.0, tint)));
    for q in pts.iter() {
        paint.circle_filled(to_screen(*q), 5.0, tint);
        paint.circle_stroke(to_screen(*q), 5.0, Stroke::new(1.5, p.popover_bg));
    }
    resp.on_hover_text("Click to add a point, drag to move it, double-click to remove it");
    ui.horizontal(|ui| {
        if !e.curves[(*ch).min(3)].is_empty() && ui.small_button("Reset this curve").clicked() {
            e.curves[(*ch).min(3)].clear();
        }
    });
}

fn histogram(ui: &mut Ui, dev: &Dev) {
    let p = kit::palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 84.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), kit::mix(p.window_bg, Color32::BLACK, if p.dark { 0.35 } else { 0.08 }));
    let Some(h) = &dev.hist else { return };
    let max = h.iter().flat_map(|c| c.iter()).copied().max().unwrap_or(1).max(1) as f32;
    let colors = [Color32::from_rgba_unmultiplied(230, 70, 60, 120), Color32::from_rgba_unmultiplied(70, 200, 90, 120), Color32::from_rgba_unmultiplied(70, 120, 235, 120), Color32::from_white_alpha(70)];
    let inner = rect.shrink2(Vec2::new(8.0, 6.0));
    let bw = inner.width() / 64.0;
    for (ci, col) in [3usize, 0, 1, 2].into_iter().enumerate() {
        let _ = ci;
        for (i, v) in h[col].iter().enumerate() {
            let t = (*v as f32 / max).sqrt().min(1.0);
            if t <= 0.0 {
                continue;
            }
            let x = inner.left() + i as f32 * bw;
            ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x, inner.bottom() - inner.height() * t), Pos2::new(x + bw + 0.5, inner.bottom())), 0.0, colors[col]);
        }
    }
}

fn crop_panel(ui: &mut Ui, dev: &mut Dev) -> Option<String> {
    let mut s_say: Option<String> = None;
    let p = kit::palette(ui.ctx());
    pane_title(ui, "Crop");
    let size = (dev.canvas.0 as f32, dev.canvas.1 as f32);
    let canvas_aspect = size.0 / size.1.max(1.0);
    let mut chosen: Option<Aspect> = None;
    head(ui, "Shape", false);
    ui.horizontal_wrapped(|ui| {
        for (label, a) in [
            ("Free", Aspect::Free),
            ("Original", Aspect::Original),
            ("1:1", Aspect::Fixed(1.0)),
            ("4:5", Aspect::Fixed(0.8)),
            ("5:4", Aspect::Fixed(1.25)),
            ("3:2", Aspect::Fixed(1.5)),
            ("2:3", Aspect::Fixed(2.0 / 3.0)),
            ("4:3", Aspect::Fixed(4.0 / 3.0)),
            ("16:9", Aspect::Fixed(16.0 / 9.0)),
            ("9:16", Aspect::Fixed(9.0 / 16.0)),
        ] {
            if kit::pill_small(ui, dev.aspect == a, label).clicked() {
                chosen = Some(a);
            }
        }
    });
    if let Some(a) = chosen {
        dev.aspect = a;
        let want = match a {
            Aspect::Free => None,
            Aspect::Original => Some(canvas_aspect),
            Aspect::Fixed(v) => Some(v),
        };
        if let Some(w) = want {
            let within = dev.edit.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
            // Work in picture pixels: fit the shape, then turn back into fractions.
            let px = [within[0] * size.0, within[1] * size.1, within[2] * size.0, within[3] * size.1];
            let f = fit_aspect(px, w);
            dev.edit.crop = Some([f[0] / size.0, f[1] / size.1, f[2] / size.0, f[3] / size.1]);
        }
    }
    head(ui, "Rotate and flip", false);
    ui.horizontal(|ui| {
        if kit::icon_button(ui, icons::ARROW_ARC_LEFT, "Turn left").clicked() {
            dev.edit.rot90 = (dev.edit.rot90 + 3) % 4;
            dev.edit.crop = None;
        }
        if kit::icon_button(ui, icons::ARROW_ARC_RIGHT, "Turn right").clicked() {
            dev.edit.rot90 = (dev.edit.rot90 + 1) % 4;
            dev.edit.crop = None;
        }
        if kit::icon_button(ui, icons::FLIP_HORIZONTAL, "Mirror left to right").clicked() {
            dev.edit.flip_h = !dev.edit.flip_h;
        }
        if kit::icon_button(ui, icons::FLIP_VERTICAL, "Mirror top to bottom").clicked() {
            dev.edit.flip_v = !dev.edit.flip_v;
        }
        if kit::icon_button(ui, icons::ARROWS_LEFT_RIGHT, "Swap wide and tall").clicked()
            && let Aspect::Fixed(a) = dev.aspect
        {
            dev.aspect = Aspect::Fixed(1.0 / a);
            let within = dev.edit.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
            let px = [within[0] * size.0, within[1] * size.1, within[2] * size.0, within[3] * size.1];
            let f = fit_aspect(px, 1.0 / a);
            dev.edit.crop = Some([f[0] / size.0, f[1] / size.1, f[2] / size.0, f[3] / size.1]);
        }
    });
    if head(ui, "Straighten", dev.edit.angle != 0.0) {
        dev.edit.angle = 0.0;
    }
    let before = dev.edit.angle;
    slider(ui, "Angle", &mut dev.edit.angle, -45.0..=45.0, 0.1, 1);
    if dev.edit.angle != before {
        // Keep the crop inside the straightened picture unless the person has drawn their own.
        let old_fit = develop::inscribed_crop(size.0, size.1, before);
        let own = dev.edit.crop.is_some_and(|c| c.iter().zip(old_fit).any(|(a, b)| (a - b).abs() > 0.01));
        if dev.edit.angle == 0.0 && !own {
            dev.edit.crop = None;
        } else if !own {
            dev.edit.crop = Some(develop::inscribed_crop(size.0, size.1, dev.edit.angle));
        }
    }
    ui.add_space(8.0);
    if head(ui, "Perspective", dev.edit.persp_v != 0.0 || dev.edit.persp_h != 0.0) {
        (dev.edit.persp_v, dev.edit.persp_h) = (0.0, 0.0);
    }
    if ui.button("Auto straighten lines").on_hover_text("Finds leaning walls and horizons and pulls them straight. Works best on buildings.").clicked() {
        match &dev.geo_small {
            Some(img) => {
                let (dv, dh) = glint_core::persp::estimate(img);
                if dv == 0.0 && dh == 0.0 {
                    s_say = Some("No leaning lines found".to_string());
                } else {
                    dev.edit.persp_v = (dev.edit.persp_v + dv).clamp(-100.0, 100.0);
                    dev.edit.persp_h = (dev.edit.persp_h + dh).clamp(-100.0, 100.0);
                }
            }
            None => s_say = Some("The picture is still loading".to_string()),
        }
    }
    ui.add_space(4.0);
    slider(ui, "Vertical", &mut dev.edit.persp_v, -100.0..=100.0, 1.0, 0);
    slider(ui, "Horizontal", &mut dev.edit.persp_h, -100.0..=100.0, 1.0, 0);
    ui.add_space(8.0);
    if head(ui, "Lens", dev.edit.lens_distortion != 0.0 || dev.edit.lens_ca != 0.0) {
        (dev.edit.lens_distortion, dev.edit.lens_ca) = (0.0, 0.0);
    }
    slider(ui, "Distortion", &mut dev.edit.lens_distortion, -100.0..=100.0, 1.0, 0);
    ui.label(RichText::new("Plus straightens lines that bow outward (wide lenses).").small().color(p.muted));
    ui.add_space(4.0);
    slider(ui, "Color fringing", &mut dev.edit.lens_ca, -100.0..=100.0, 1.0, 0);
    if ui.button("Auto fix color fringing").on_hover_text("Measures red and blue edges toward the corners and lines them up with green.").clicked() {
        dev.want_ca = true;
        dev.ca_note = Some("Measuring…".into());
    }
    if let Some(n) = &dev.ca_note {
        ui.label(RichText::new(n).small().color(p.muted));
    }
    ui.add_space(12.0);
    if ui.add_enabled(dev.edit.crop.is_some() || dev.edit.angle != 0.0, egui::Button::new("Reset crop")).clicked() {
        dev.edit.crop = None;
        dev.edit.angle = 0.0;
        dev.aspect = Aspect::Free;
    }
    ui.add_space(8.0);
    ui.label(RichText::new("Drag the corners or edges. Drag inside to move the crop.").small().color(p.muted));
    let _ = (Margin::ZERO, widgets::GOLD);
    s_say
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev::Compare;
    use glint_core::settings::Paths;
    use std::sync::atomic::AtomicBool;

    fn frame(ctx: &egui::Context, s: &mut Studio, w: f32) -> (Rect, Rect) {
        let (mut panel, mut central) = (Rect::NOTHING, Rect::NOTHING);
        for _ in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, 800.0))), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                if let Some(d) = s.dev.as_mut() {
                    d.pump(ui.ctx());
                }
                egui::Panel::top("bar").exact_size(44.0).show(ui, |ui| show_bar(ui, s));
                panel = egui::Panel::right("panel").exact_size(316.0).show(ui, |ui| show_panel(ui, s)).response.rect;
                central = egui::CentralPanel::default().show(ui, |ui| show_canvas(ui, s)).response.rect;
            });
            out.textures_delta.clear();
        }
        (panel, central)
    }

    #[test]
    fn develop_screen_draws_edits_crops_and_saves() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-devui", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        image::RgbImage::from_fn(600, 400, |x, y| image::Rgb([(x / 3) as u8, (y / 2) as u8, 90])).save(root.join("photos/a.png")).unwrap();
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();

        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        s.settings.edit_copy = false;
        sedge_kit::install_fonts(&ctx);
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let id = s.photos[0].id;
        s.apply_action(&ctx, Action::Develop(id));
        assert!(s.dev.is_some());

        let wait = |ctx: &egui::Context, s: &mut Studio, f: &dyn Fn(&Dev) -> bool| {
            for _ in 0..200 {
                frame(ctx, s, 1280.0);
                if f(s.dev.as_ref().unwrap()) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            panic!("develop never got there");
        };
        wait(&ctx, &mut s, &|d| d.after.is_some() && d.hist.is_some());
        let (panel, central) = frame(&ctx, &mut s, 1280.0);
        assert!((panel.width() - 316.0).abs() < 2.0 && central.max.x <= panel.min.x + 2.0, "panel {panel:?} central {central:?}");

        // A slider change reaches the picture and the undo list.
        let d = s.dev.as_mut().unwrap();
        let before_edit = d.edit.clone();
        d.edit.exposure = 1.2;
        d.after_ui(&before_edit, false);
        assert_eq!(d.undo.len(), 1);
        d.compare = Compare::Split;
        wait(&ctx, &mut s, &|d| d.before.is_some());
        frame(&ctx, &mut s, 1280.0);

        // Crop mode draws and accepts a drag-sized crop.
        let d = s.dev.as_mut().unwrap();
        d.crop_mode = true;
        d.edit.crop = Some([0.1, 0.1, 0.5, 0.5]);
        d.edit.angle = 3.0;
        wait(&ctx, &mut s, &|d| d.canvas.0 == 600);
        frame(&ctx, &mut s, 900.0);

        // Saving puts the edit in the catalog and on the grid's photo.
        s.save_dev(true);
        let saved = s.catalog.photo(id).unwrap().edit.unwrap();
        assert_eq!(saved.exposure, 1.2);
        assert!(s.photo(id).unwrap().edit.is_some());
        s.apply_action(&ctx, Action::CopyEdit);
        s.apply_action(&ctx, Action::ResetEdits);
        assert!(s.catalog.photo(id).unwrap().edit.is_none());
        s.apply_action(&ctx, Action::PasteEdit);
        let pasted = s.catalog.photo(id).unwrap().edit.unwrap();
        assert_eq!(pasted.exposure, 1.2);
        s.apply_action(&ctx, Action::LeaveDevelop);
        assert!(s.dev.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sync_puts_one_photos_settings_on_the_rest_and_can_match_brightness() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-sync", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        for (n, v) in [("a", 40u8), ("b", 90), ("c", 150)] {
            image::RgbImage::from_fn(200, 120, |x, _| { let g = (v as u32 + x / 8) as u8; image::Rgb([g, g, g]) }).save(root.join(format!("photos/{n}.png"))).unwrap();
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        let by = |s: &Studio, n: &str| s.photos.iter().find(|p| p.name.starts_with(n)).unwrap().id;
        let (a, b, c) = (by(&s, "a"), by(&s, "b"), by(&s, "c"));

        // Nothing to sync with one photo selected.
        s.select_only(c);
        s.apply_action(&ctx, Action::OpenSync);
        assert!(s.dialog.is_none());

        // c is the source: a look plus a crop. Select all, with c clicked last.
        s.store_edit(&[c], &Edit { contrast: 25.0, temp: 12.0, crop: Some([0.1, 0.1, 0.5, 0.5]), ..Default::default() });
        s.store_edit(&[a], &Edit { vignette: -30.0, ..Default::default() });
        s.selected = [a, b, c].into_iter().collect();
        s.active = Some(c);
        s.apply_action(&ctx, Action::OpenSync);
        assert!(matches!(&s.dialog, Some(crate::state::Dialog::Sync { from, to }) if *from == c && to.len() == 2));
        s.settings.sync_match = false;
        s.apply_action(&ctx, Action::SyncChosen);
        assert!(s.dialog.is_none());
        let ea = s.catalog.photo(a).unwrap().edit.unwrap();
        assert_eq!((ea.contrast, ea.temp, ea.vignette, ea.crop), (25.0, 12.0, 0.0, None), "the look comes over, the crop does not");
        assert_eq!(s.catalog.photo(c).unwrap().edit.unwrap().contrast, 25.0, "the source is untouched");

        // With brightness matching, the dark one is lifted and the bright one pulled down.
        s.selected = [a, b, c].into_iter().collect();
        s.active = Some(b);
        s.settings.sync = glint_core::develop::PasteParts::none();
        s.settings.sync_match = true;
        s.apply_action(&ctx, Action::OpenSync);
        s.apply_action(&ctx, Action::SyncChosen);
        assert!(s.sync.is_some());
        for _ in 0..300 {
            s.poll_sync();
            if s.sync.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(s.sync.is_none(), "sync never finished");
        let ex = |s: &Studio, id: i64| s.catalog.photo(id).unwrap().edit.map(|e| e.exposure).unwrap_or(0.0);
        assert!(ex(&s, a) > 0.3, "dark one lifted: {}", ex(&s, a));
        assert!(ex(&s, c) < -0.2, "bright one pulled down: {}", ex(&s, c));

        // While developing, Ctrl+click in the strip picks places to sync to without leaving the photo.
        s.apply_action(&ctx, Action::Develop(b));
        assert!(s.sync_pair().is_none());
        s.click_pick(c, egui::Modifiers::COMMAND);
        assert_eq!(s.viewer, Some(b));
        assert_eq!(s.sync_pair(), Some((b, vec![c])));
        s.apply_action(&ctx, Action::OpenSync);
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))), ..Default::default() };
        sedge_kit::install_fonts(&ctx);
        let mut out = ctx.run_ui(raw, |ui| crate::export_ui::sync_window(ui.ctx(), &mut s));
        out.textures_delta.clear();
        assert!(matches!(s.dialog, Some(crate::state::Dialog::Sync { .. })));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_first_change_to_a_photo_goes_onto_a_copy_unless_turned_off() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-editcopy", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        image::RgbImage::from_fn(200, 120, |x, y| image::Rgb([x as u8, y as u8, 90])).save(root.join("photos/a.png")).unwrap();
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        assert!(s.settings.edit_copy, "on by default");
        let id = s.photos[0].id;
        s.apply_action(&ctx, Action::Develop(id));
        s.save_dev(true);
        assert_eq!(s.photos.len(), 1, "opening alone makes no copy");
        s.dev.as_mut().unwrap().edit.exposure = 0.7;
        s.save_dev(true);
        assert_eq!(s.photos.len(), 2);
        let copy = s.dev.as_ref().unwrap().id;
        assert_ne!(copy, id);
        assert_eq!(s.viewer, Some(copy));
        assert_eq!(s.photo(copy).unwrap().copy_of, Some(id));
        assert_eq!(s.photo(copy).unwrap().edit.as_ref().unwrap().exposure, 0.7);
        assert!(s.catalog.photo(id).unwrap().edit.is_none(), "the original keeps no edit");
        // More changes stay on the copy.
        s.dev.as_mut().unwrap().edit.exposure = 0.9;
        s.save_dev(true);
        assert_eq!(s.photos.len(), 2);
        assert_eq!(s.catalog.photo(copy).unwrap().edit.unwrap().exposure, 0.9);

        // Off: the edit goes on the photo itself.
        s.apply_action(&ctx, Action::LeaveDevelop);
        s.settings.edit_copy = false;
        s.apply_action(&ctx, Action::Develop(id));
        s.dev.as_mut().unwrap().edit.exposure = -0.3;
        s.save_dev(true);
        assert_eq!(s.photos.len(), 2);
        assert_eq!(s.catalog.photo(id).unwrap().edit.unwrap().exposure, -0.3);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_virtual_copy_is_edited_apart_from_its_original() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-vcopy", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        image::RgbImage::from_fn(200, 120, |x, y| image::Rgb([(x) as u8, (y) as u8, 90])).save(root.join("photos/a.png")).unwrap();
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        let id = s.photos[0].id;
        s.store_edit(&[id], &Edit { exposure: 0.5, ..Default::default() });
        s.select_only(id);
        s.apply_action(&ctx, Action::MakeCopy);
        assert_eq!(s.photos.len(), 2);
        let copy = s.active.unwrap();
        assert_ne!(copy, id);
        assert_eq!(s.selected.len(), 1, "the new copy is the one selected");
        assert_eq!(s.photo(copy).unwrap().copy_of, Some(id));
        assert_eq!(s.photo(copy).unwrap().edit.as_ref().unwrap().exposure, 0.5);
        s.store_edit(&[copy], &Edit { exposure: -1.0, ..Default::default() });
        assert_eq!(s.photo(id).unwrap().edit.as_ref().unwrap().exposure, 0.5);
        // Making a copy while developing keeps the current, unsaved look and stays on the photo.
        s.apply_action(&ctx, Action::Develop(id));
        s.dev.as_mut().unwrap().edit.exposure = 0.9;
        s.apply_action(&ctx, Action::MakeCopy);
        assert_eq!(s.viewer, Some(id));
        assert_eq!(s.photos.len(), 3);
        let newest = s.photos.iter().filter(|p| p.copy_of == Some(id) && p.id != copy).next().unwrap();
        assert_eq!(newest.edit.as_ref().unwrap().exposure, 0.9);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn paste_sync_and_reset_on_several_photos_can_be_undone_and_redone() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-batchundo", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        for n in ["a", "b", "c"] {
            image::RgbImage::from_fn(100, 60, |x, y| image::Rgb([x as u8, y as u8, 80])).save(root.join(format!("photos/{n}.png"))).unwrap();
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        let ids: Vec<i64> = s.photos.iter().map(|p| p.id).collect();
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        let exp = |s: &Studio, id: i64| s.catalog.photo(id).unwrap().edit.map(|e| e.exposure);
        s.apply_action(&ctx, Action::UndoBatch);
        assert!(s.undo_steps.is_empty());

        // Paste onto b and c, where c already had its own look.
        s.store_edit(&[a], &Edit { exposure: 1.0, ..Default::default() });
        s.store_edit(&[c], &Edit { exposure: -0.5, ..Default::default() });
        s.select_only(a);
        s.apply_action(&ctx, Action::CopyEdit);
        s.selected = [b, c].into_iter().collect();
        s.active = Some(b);
        s.apply_action(&ctx, Action::PasteEdit);
        assert_eq!((exp(&s, b), exp(&s, c)), (Some(1.0), Some(1.0)));
        assert!(s.toast.as_ref().is_some_and(|t| t.undo));
        s.apply_action(&ctx, Action::UndoBatch);
        assert_eq!((exp(&s, b), exp(&s, c)), (None, Some(-0.5)), "back to what they were");
        s.apply_action(&ctx, Action::RedoBatch);
        assert_eq!((exp(&s, b), exp(&s, c)), (Some(1.0), Some(1.0)));
        s.apply_action(&ctx, Action::UndoBatch);

        // Reset, then undo.
        s.apply_action(&ctx, Action::ResetEdits);
        assert_eq!((exp(&s, b), exp(&s, c)), (None, None));
        s.apply_action(&ctx, Action::UndoBatch);
        assert_eq!(exp(&s, c), Some(-0.5));

        // Sync from a (clicked last) onto the others, then undo; a new change drops the redo list.
        s.selected = [a, b, c].into_iter().collect();
        s.active = Some(a);
        s.apply_action(&ctx, Action::OpenSync);
        s.settings.sync_match = false;
        s.apply_action(&ctx, Action::SyncChosen);
        assert_eq!((exp(&s, a), exp(&s, b), exp(&s, c)), (Some(1.0), Some(1.0), Some(1.0)));
        s.apply_action(&ctx, Action::UndoBatch);
        assert_eq!((exp(&s, a), exp(&s, b), exp(&s, c)), (Some(1.0), None, Some(-0.5)));
        assert_eq!(s.redo_steps.len(), 1);
        s.apply_action(&ctx, Action::ResetEdits);
        assert!(s.redo_steps.is_empty());

        // Open photo: undo reaches into the editor too.
        s.apply_action(&ctx, Action::Develop(c));
        s.dev.as_mut().unwrap().edit.exposure = 0.2;
        s.select_only(c);
        s.apply_action(&ctx, Action::ResetEdits);
        assert_eq!(s.dev.as_ref().unwrap().edit.exposure, 0.0);
        s.apply_action(&ctx, Action::UndoBatch);
        assert_eq!(s.dev.as_ref().unwrap().edit.exposure, 0.2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stacks_hide_their_members_until_opened_and_go_away_with_the_photos() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-stacks", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        for n in ["a", "b", "c", "d"] {
            image::RgbImage::from_fn(60, 40, |x, y| image::Rgb([x as u8, y as u8, 80])).save(root.join(format!("photos/{n}.png"))).unwrap();
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        s.apply_action(&ctx, Action::StackSelected);
        assert_eq!(s.photos.len(), 4, "nothing selected, nothing stacked");
        let ids: Vec<i64> = s.photos.iter().map(|p| p.id).collect();
        s.selected = ids[..3].iter().copied().collect();
        s.apply_action(&ctx, Action::StackSelected);
        assert_eq!(s.photos.len(), 2, "three become one thumbnail");
        let top = s.active.unwrap();
        assert_eq!(s.stack_sizes[&top], 3);
        assert!(s.photo(top).unwrap().stack == Some(top));
        // Open it, close it.
        s.apply_action(&ctx, Action::ToggleStack(top));
        assert_eq!(s.photos.len(), 4);
        let other = s.photos.iter().find(|p| p.stack == Some(top) && p.id != top).unwrap().id;
        s.apply_action(&ctx, Action::MakeStackTop(other));
        assert_eq!(s.photos.len(), 2);
        assert_eq!(s.active, Some(other));
        // Removing a closed stack removes all of it.
        s.select_only(other);
        s.apply_action(&ctx, Action::AskRemove);
        assert_eq!(s.confirm_remove.as_ref().map(|v| v.len()), Some(3));
        s.confirm_remove = None;
        // Unstack puts everything back.
        s.apply_action(&ctx, Action::Unstack);
        assert_eq!(s.photos.len(), 4);
        assert!(s.photos.iter().all(|p| p.stack.is_none()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn soft_proofing_draws_through_a_profile_marks_what_it_cannot_show_and_reports_a_bad_file() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-proof", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        image::RgbImage::from_fn(200, 120, |x, _| image::Rgb([(x % 2 * 255) as u8, 255, 0])).save(root.join("photos/a.png")).unwrap();
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        sedge_kit::install_fonts(&ctx);
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let mut s = Studio::with_paths(&ctx, paths);
        let id = s.photos[0].id;
        s.apply_action(&ctx, Action::Develop(id));
        let wait = |ctx: &egui::Context, s: &mut Studio, f: &dyn Fn(&Dev) -> bool| {
            for _ in 0..300 {
                frame(ctx, s, 1280.0);
                if f(s.dev.as_ref().unwrap()) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            panic!("develop never got there");
        };
        wait(&ctx, &mut s, &|d| d.after.is_some());
        assert!(s.dev.as_ref().unwrap().gamut_tex.is_none(), "no proofing, no marks");
        // A wide profile shows everything: drawn, nothing marked.
        s.dev.as_mut().unwrap().proof = Some(glint_core::proof::Target::AdobeRgb);
        wait(&ctx, &mut s, &|d| d.gamut_tex.is_some());
        assert!(s.dev.as_ref().unwrap().proof_err.is_none());
        // A file that is not a profile says so instead of failing quietly.
        let bad = root.join("bad.icc");
        std::fs::write(&bad, b"nope").unwrap();
        s.dev.as_mut().unwrap().proof = Some(glint_core::proof::Target::File(bad));
        wait(&ctx, &mut s, &|d| d.proof_err.is_some());
        s.dev.as_mut().unwrap().proof = None;
        wait(&ctx, &mut s, &|d| d.proof_err.is_none() && d.gamut_tex.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_watched_folder_adds_new_photos_on_its_own_and_can_be_dropped() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-watchui", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        let make = |n: &str| {
            let f = root.join("photos").join(n);
            image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8, y as u8, 9])).save(&f).unwrap();
            std::fs::OpenOptions::new().write(true).open(&f).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60)).unwrap();
        };
        make("a.png");
        let paths = Paths::under(&root.join("profile"));
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        assert!(s.photos.is_empty());
        let dir: String = root.join("photos").to_string_lossy().into();
        s.apply_action(&ctx, Action::WatchFolder(dir.clone()));
        assert_eq!(s.settings.watched, vec![dir.clone()]);
        let wait_for = |ctx: &egui::Context, s: &mut Studio, n: usize| {
            for _ in 0..300 {
                s.poll_watch(ctx);
                if s.photos.len() == n {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            panic!("never saw {n} photos, have {}", s.photos.len());
        };
        wait_for(&ctx, &mut s, 1);
        assert!(s.toast.as_ref().is_some_and(|t| t.text.contains("watched folders")));
        // A photo that shows up later is found at the next look.
        make("b.png");
        s.watch_due_now();
        wait_for(&ctx, &mut s, 2);
        // Stop watching: a third photo is left alone.
        s.apply_action(&ctx, Action::UnwatchFolder(dir));
        assert!(s.settings.watched.is_empty());
        make("c.png");
        s.watch_due_now();
        for _ in 0..10 {
            s.poll_watch(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(s.photos.len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn photos_whose_files_are_gone_are_marked_not_removed_until_asked() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-missing", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        for n in ["a", "b", "c"] {
            image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8, y as u8, 9])).save(root.join(format!("photos/{n}.png"))).unwrap();
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        assert_eq!(s.photos.len(), 3);
        let gone = s.photos.iter().find(|p| p.name == "b.png").unwrap().id;
        s.apply_action(&ctx, Action::AskRemoveMissing);
        assert!(s.confirm_remove.is_none(), "nothing missing yet");
        s.select_only(gone);
        s.apply_action(&ctx, Action::MakeCopy);
        std::fs::remove_file(root.join("photos/b.png")).unwrap();
        s.apply_action(&ctx, Action::CheckMissing);
        for _ in 0..300 {
            s.poll_missing(&ctx);
            if !s.missing.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(s.missing.len(), 2, "the photo and its virtual copy");
        assert!(s.toast.as_ref().is_some_and(|t| t.text.contains("missing")));
        assert_eq!(s.catalog.count(), 4, "still in the library");
        s.apply_action(&ctx, Action::Develop(gone));
        assert!(s.dev.is_none(), "cannot edit a missing file");
        // The Missing view lists only them.
        s.apply_action(&ctx, Action::SetScope(glint_core::catalog::Scope::Missing));
        assert_eq!(s.photos.len(), 2);
        // Asking to remove them, and saying yes.
        s.apply_action(&ctx, Action::AskRemoveMissing);
        assert_eq!(s.confirm_remove.as_ref().map(|v| v.len()), Some(2));
        s.apply_action(&ctx, Action::ConfirmRemove);
        assert_eq!(s.catalog.count(), 2);
        assert!(s.missing.is_empty());
        assert_eq!(s.filter.scope, glint_core::catalog::Scope::All);
        assert!(root.join("photos/a.png").exists() && root.join("photos/c.png").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn locating_one_moved_photo_finds_the_rest_of_its_folder_and_keeps_ratings_and_edits() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-locate", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        for n in ["a", "b", "c"] {
            image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8, y as u8, 9])).save(root.join(format!("photos/{n}.png"))).unwrap();
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        let by = |s: &Studio, n: &str| s.photos.iter().find(|p| p.name == n).unwrap().id;
        let b = by(&s, "b.png");
        s.select_only(b);
        s.apply_action(&ctx, Action::Rate(4));
        s.store_edit(&[b], &Edit { exposure: 0.8, ..Default::default() });
        // The whole folder moves, and one photo is pointed at its new place.
        std::fs::rename(root.join("photos"), root.join("moved")).unwrap();
        s.apply_action(&ctx, Action::CheckMissing);
        for _ in 0..300 {
            s.poll_missing(&ctx);
            if s.missing.len() == 3 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(s.missing.len(), 3);
        s.relink(b, &root.join("moved/b.png"));
        assert!(s.toast.as_ref().is_some_and(|t| t.text.contains("3 photos")), "{:?}", s.toast.as_ref().map(|t| &t.text));
        for _ in 0..300 {
            s.poll_missing(&ctx);
            if s.missing.is_empty() && s.missing_job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(s.missing.is_empty());
        let nb = s.photo(b).unwrap();
        assert!(nb.path.ends_with("moved/b.png") && nb.folder.ends_with("moved"));
        assert_eq!((nb.rating, nb.edit.as_ref().map(|e| e.exposure)), (4, Some(0.8)));
        assert!(s.photos.iter().all(|p| p.path.contains("/moved/")));
        // A file that is already another photo in Glint is refused.
        std::fs::copy(root.join("moved/a.png"), root.join("moved/z.png")).unwrap();
        glint_core::import::import_path(&s.paths.catalog_file(), &root.join("moved/z.png"), &AtomicBool::new(false), |_| {}).unwrap();
        s.refresh();
        let a = by(&s, "a.png");
        s.relink(a, &root.join("moved/z.png"));
        assert!(s.toast.as_ref().is_some_and(|t| t.text.contains("already")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_survey_shows_many_photos_and_lets_you_take_some_out() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-survey", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        for n in 0..7 {
            image::RgbImage::from_fn(60, 40, |x, y| image::Rgb([x as u8, y as u8, 80])).save(root.join(format!("photos/p{n}.png"))).unwrap();
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        sedge_kit::install_fonts(&ctx);
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let mut s = Studio::with_paths(&ctx, paths);
        let ids: Vec<i64> = s.photos.iter().map(|p| p.id).collect();
        s.select_only(ids[0]);
        s.apply_action(&ctx, Action::OpenSurvey);
        assert!(s.compare.is_none(), "one photo is no survey");
        s.apply_action(&ctx, Action::SelectAll);
        s.apply_action(&ctx, Action::OpenSurvey);
        let v = s.compare.as_ref().unwrap();
        assert!(v.survey && v.ids.len() == 7);
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| crate::compare::show(ui, &mut s));
        out.textures_delta.clear();
        s.select_only(ids[3]);
        s.apply_action(&ctx, Action::Rate(5));
        assert_eq!(s.photo(ids[3]).unwrap().rating, 5);
        s.apply_action(&ctx, Action::CloseCompare);
        assert!(s.compare.is_none() && s.selected.len() == 7);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn compare_shows_up_to_four_photos_and_keeps_the_best() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-compare", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        for n in ["a", "b", "c", "d", "e"] {
            image::RgbImage::from_fn(60, 40, |x, y| image::Rgb([x as u8, y as u8, 80])).save(root.join(format!("photos/{n}.png"))).unwrap();
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        sedge_kit::install_fonts(&ctx);
        let mut s = Studio::with_paths(&ctx, paths);
        let ids: Vec<i64> = s.photos.iter().map(|p| p.id).collect();

        s.select_only(ids[0]);
        s.apply_action(&ctx, Action::OpenCompare);
        assert!(s.compare.is_none(), "one photo is nothing to compare");
        s.selected = ids.iter().copied().collect();
        s.apply_action(&ctx, Action::OpenCompare);
        assert_eq!(s.compare.as_ref().unwrap().ids, ids[..4].to_vec(), "four at most");
        assert_eq!((s.selected.len(), s.active), (1, Some(ids[0])), "the first one has the focus");

        // It draws (with nothing loaded yet) and keys act on the focused photo.
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| crate::compare::show(ui, &mut s));
        out.textures_delta.clear();
        s.select_only(ids[1]);
        s.apply_action(&ctx, Action::Rate(4));
        assert_eq!(s.photo(ids[1]).unwrap().rating, 4);
        assert_eq!(s.photo(ids[0]).unwrap().rating, 0);

        // Rejecting one drops it out of the comparison; down to one photo, it closes.
        s.apply_action(&ctx, Action::Flag(-1));
        assert_eq!(s.compare.as_ref().unwrap().ids.len(), 3);

        // Keep only one: it is picked, the others rejected, and the view closes.
        s.apply_action(&ctx, Action::KeepOnly(ids[2]));
        assert!(s.compare.is_none());
        assert_eq!(s.catalog.photo(ids[2]).unwrap().flag, 1);
        assert_eq!((s.catalog.photo(ids[0]).unwrap().flag, s.catalog.photo(ids[3]).unwrap().flag), (-1, -1));
        assert_eq!(s.catalog.photo(ids[4]).unwrap().flag, 0, "photos not in the comparison are left alone");
        assert_eq!(s.active, Some(ids[2]));
        let _ = std::fs::remove_dir_all(&root);
    }

    fn frame_events(ctx: &egui::Context, s: &mut Studio, events: Vec<egui::Event>) -> Rect {
        let mut central = Rect::NOTHING;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            if let Some(d) = s.dev.as_mut() {
                d.pump(ui.ctx());
            }
            egui::Panel::top("bar").exact_size(44.0).show(ui, |ui| show_bar(ui, s));
            egui::Panel::right("panel").exact_size(316.0).show(ui, |ui| show_panel(ui, s));
            central = egui::CentralPanel::default().show(ui, |ui| show_canvas(ui, s)).response.rect;
        });
        out.textures_delta.clear();
        central
    }

    #[test]
    fn local_edits_screen_paints_places_and_saves() {
        use crate::local_ui::Tool;
        use glint_core::local::{Local, Shape};
        let root = std::env::temp_dir().join(format!("glint-test-{}-localui", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        image::RgbImage::from_fn(600, 400, |x, y| image::Rgb([(x / 3) as u8, (y / 2) as u8, 90])).save(root.join("photos/a.png")).unwrap();
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        s.settings.edit_copy = false;
        sedge_kit::install_fonts(&ctx);
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let id = s.photos[0].id;
        s.apply_action(&ctx, Action::Develop(id));
        for _ in 0..200 {
            frame(&ctx, &mut s, 1280.0);
            if s.dev.as_ref().unwrap().after.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // Turn the screen on with a brush mask, a gradient and a radial mask, and a spot.
        let d = s.dev.as_mut().unwrap();
        d.local_mode = true;
        d.edit.locals.push(Local::new(Shape::Brush { strokes: vec![] }, "Brush 1"));
        d.edit.locals.push(Local::new(Shape::Linear { a: [0.5, 0.1], b: [0.5, 0.6] }, "Linear 1"));
        d.edit.locals.push(Local::new(Shape::Radial { c: [0.5, 0.5], r: [0.2, 0.15], angle: 20.0, feather: 0.4 }, "Radial 1"));
        d.edit.locals[1].adj.exposure = 0.8;
        d.local.sel = Some(0);
        d.local.tool = Tool::Brush;
        d.local.show_mask = true;
        let central = frame(&ctx, &mut s, 1280.0).1;
        // Drag across the picture with the left button.
        let r = fit_rect(central.shrink(20.0), 600.0, 400.0);
        let a = r.left_top() + Vec2::new(r.width() * 0.3, r.height() * 0.5);
        let b = r.left_top() + Vec2::new(r.width() * 0.6, r.height() * 0.5);
        let btn = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame_events(&ctx, &mut s, vec![egui::Event::PointerMoved(a)]);
        frame_events(&ctx, &mut s, vec![btn(a, true)]);
        frame_events(&ctx, &mut s, vec![egui::Event::PointerMoved(a + Vec2::new(20.0, 0.0))]);
        frame_events(&ctx, &mut s, vec![egui::Event::PointerMoved(b)]);
        frame_events(&ctx, &mut s, vec![btn(b, false)]);
        let d = s.dev.as_mut().unwrap();
        match &d.edit.locals[0].shape {
            Shape::Brush { strokes } => assert!(strokes.len() == 1 && strokes[0].pts.len() >= 2, "stroke {:?}", strokes),
            _ => unreachable!(),
        }
        // Spot tool: a click adds a spot.
        d.local.tool = Tool::Spot;
        let c = r.left_top() + Vec2::new(r.width() * 0.2, r.height() * 0.2);
        frame_events(&ctx, &mut s, vec![egui::Event::PointerMoved(c)]);
        frame_events(&ctx, &mut s, vec![btn(c, true)]);
        frame_events(&ctx, &mut s, vec![btn(c, false)]);
        let d = s.dev.as_mut().unwrap();
        assert_eq!(d.edit.spots.len(), 1);
        assert!((d.edit.spots[0].at[0] - 0.2).abs() < 0.03);
        d.edit.locals[0].adj.exposure = 1.0;
        d.local.sel = Some(2);
        for _ in 0..3 {
            frame(&ctx, &mut s, 1280.0);
        }
        // Saved with the photo; copy and paste keeps the picture's own spots and brush.
        s.save_dev(true);
        let saved = s.catalog.photo(id).unwrap().edit.unwrap();
        assert_eq!(saved.locals.len(), 3);
        assert_eq!(saved.spots.len(), 1);
        let pasted = Edit { exposure: 0.4, locals: vec![Local::new(Shape::Brush { strokes: vec![] }, "other"), Local::new(Shape::Linear { a: [0.0; 2], b: [1.0; 2] }, "grad")], ..Default::default() };
        let merged = pasted.with_geometry_of(&saved);
        assert_eq!(merged.spots.len(), 1, "own spots stay");
        assert_eq!(merged.locals.iter().filter(|l| l.name == "other").count(), 0, "a pasted brush is left behind");
        assert!(merged.locals.iter().any(|l| l.name == "grad") && merged.locals.iter().any(|l| l.name == "Brush 1"));
        assert!(saved.geometry_only().locals.is_empty() && saved.geometry_only().spots.is_empty());
        s.apply_action(&ctx, Action::LeaveDevelop);
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_still() {
        let fit = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(800.0, 600.0));
        let q = Pos2::new(250.0, 120.0);
        // The spot of the picture under q, as a fraction of the picture, before and after.
        let before = zoomed_rect(fit, 1.0, Vec2::ZERO);
        let frac = ((q.x - before.left()) / before.width(), (q.y - before.top()) / before.height());
        let pan = pan_after_zoom(fit, 1.0, Vec2::ZERO, q, 3.0);
        let after = zoomed_rect(fit, 3.0, pan);
        let (ax, ay) = (after.left() + frac.0 * after.width(), after.top() + frac.1 * after.height());
        assert!((ax - q.x).abs() < 0.01 && (ay - q.y).abs() < 0.01, "{ax},{ay} vs {q:?}");
        // Zooming again from there still holds the point.
        let pan2 = pan_after_zoom(fit, 3.0, pan, q, 5.0);
        let again = zoomed_rect(fit, 5.0, pan2);
        let (bx, by) = (again.left() + frac.0 * again.width(), again.top() + frac.1 * again.height());
        assert!((bx - q.x).abs() < 0.01 && (by - q.y).abs() < 0.01);
    }

    #[test]
    fn a_zoomed_picture_cannot_be_dragged_away() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0));
        let fit = Rect::from_center_size(area.center(), Vec2::new(900.0, 600.0));
        let p = clamp_pan(area, fit, 2.0, Vec2::new(99999.0, -99999.0));
        let r = zoomed_rect(fit, 2.0, p);
        assert!(r.left() < area.right() - 70.0 && r.bottom() > area.top() + 70.0, "{r:?}");
        assert_eq!(clamp_pan(area, fit, 1.0, Vec2::ZERO), Vec2::ZERO);
    }
}

#[cfg(test)]
mod snapshots {
    use super::*;
    use glint_core::settings::Paths;
    use std::sync::atomic::AtomicBool;

    /// Draws the Develop screen the way the window lays it out, to a picture.
    fn shot(ctx: &egui::Context, s: &mut Studio, r: &mut crate::snapshot::Raster, name: &str, dir: &std::path::Path) {
        let mut last = None;
        for _ in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                let p = kit::palette(ui.ctx());
                if let Some(d) = s.dev.as_mut() {
                    d.pump(ui.ctx());
                }
                egui::Panel::top("header").exact_size(44.0).frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(12, 6)).stroke(Stroke::new(1.0, p.line))).show(ui, |ui| show_bar(ui, s));
                egui::Panel::left("dev_rail").exact_size(46.0).frame(egui::Frame::new().fill(p.sidebar_bg).inner_margin(Margin::symmetric(4, 6)).stroke(Stroke::new(1.0, p.line))).show(ui, |ui| show_rail(ui, s));
                egui::Panel::left("develop").exact_size(272.0).frame(egui::Frame::new().fill(p.sidebar_bg).inner_margin(Margin::symmetric(12, 10)).stroke(Stroke::new(1.0, p.line))).show(ui, |ui| show_panel(ui, s));
                egui::Panel::bottom("filmstrip").exact_size(82.0).frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(10, 6)).stroke(Stroke::new(1.0, p.line))).show(ui, |ui| show_filmstrip(ui, s));
                egui::CentralPanel::default().frame(egui::Frame::new().fill(p.view_bg)).show(ui, |ui| show_canvas(ui, s));
            });
            r.take_textures(&mut out.textures_delta);
            last = Some(out);
        }
        let img = r.draw(ctx, last.as_ref().unwrap(), (1280, 800));
        img.save(dir.join(format!("{name}.png"))).unwrap();
    }

    /// Gives the render worker time to answer.
    fn settle(ctx: &egui::Context, s: &mut Studio, r: &mut crate::snapshot::Raster) {
        let start = s.dev.as_ref().unwrap().mask_gen;
        for i in 0..800 {
            if i > 5 && s.dev.as_ref().unwrap().mask_gen > start + 1 && s.dev.as_ref().unwrap().mask_src.is_some() {
                break;
            }
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                if let Some(d) = s.dev.as_mut() {
                    d.pump(ui.ctx());
                }
            });
            r.take_textures(&mut out.textures_delta);
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }

    #[test]
    fn snapshot_develop_screens() {
        let Some(dir) = std::env::var_os("GLINT_SNAPSHOT_DIR").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let root = std::env::temp_dir().join(format!("glint-test-{}-snap", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        match std::env::var_os("GLINT_SNAPSHOT_PHOTO") {
            Some(p) => {
                std::fs::copy(&p, root.join("photos/a.jpg")).unwrap();
            }
            None => image::RgbImage::from_fn(900, 600, |x, y| image::Rgb([(x / 4) as u8, (y / 3) as u8, 120])).save(root.join("photos/a.png")).unwrap(),
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        sedge_kit::install_fonts(&ctx);
        let scheme = std::env::var("GLINT_SNAPSHOT_SCHEME").unwrap_or_else(|_| "light".into());
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", &scheme, "", scheme == "dark"));
        let id = s.photos[0].id;
        s.viewer = Some(id);
        s.apply_action(&ctx, Action::Develop(id));
        let mut r = crate::snapshot::Raster::default();
        for _ in 0..300 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                if let Some(d) = s.dev.as_mut() {
                    d.pump(ui.ctx());
                }
                let _ = ui;
            });
            r.take_textures(&mut out.textures_delta);
            if s.dev.as_ref().unwrap().after.is_some() && s.dev.as_ref().unwrap().sample.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        {
            let d = s.dev.as_mut().unwrap();
            d.edit.exposure = 0.4;
            d.edit.highlights = -30.0;
            d.edit.shadows = 28.0;
            d.edit.temp = -8.0;
            d.edit.clarity = 20.0;
            d.edit.grade[0] = [210.0, 40.0, 0.0];
            d.edit.curves[0] = vec![[0.25, 0.2], [0.75, 0.82]];
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        shot(&ctx, &mut s, &mut r, "01-edit-light", &dir);
        for (i, name) in ["02-curve", "03-color", "04-detail", "05-effects"].iter().enumerate() {
            s.dev.as_mut().unwrap().tab = i + 1;
            shot(&ctx, &mut s, &mut r, name, &dir);
        }
        s.dev.as_mut().unwrap().tab = 0;
        s.dev.as_mut().unwrap().pane = crate::dev::Pane::Presets;
        shot(&ctx, &mut s, &mut r, "06-presets", &dir);
        s.dev.as_mut().unwrap().pane = crate::dev::Pane::History;
        shot(&ctx, &mut s, &mut r, "07-history", &dir);
        let d = s.dev.as_mut().unwrap();
        d.pane = crate::dev::Pane::Edit;
        d.crop_mode = true;
        shot(&ctx, &mut s, &mut r, "08-crop", &dir);
        let d = s.dev.as_mut().unwrap();
        d.crop_mode = false;
        d.local_mode = true;
        d.edit.crop = Some([0.1, 0.1, 0.9, 0.9]);
        d.edit.angle = 2.5;
        d.local_mode = false;
        d.crop_mode = true;
        shot(&ctx, &mut s, &mut r, "08b-crop-set", &dir);
        let d = s.dev.as_mut().unwrap();
        d.crop_mode = false;
        d.local_mode = true;
        d.edit.locals.push(glint_core::local::Local::new(glint_core::local::Shape::Radial { c: [0.5, 0.5], r: [0.28, 0.2], angle: 0.0, feather: 0.5 }, "Radial 1"));
        d.edit.locals[0].adj.exposure = 0.6;
        d.local.sel = Some(0);
        shot(&ctx, &mut s, &mut r, "09-masks", &dir);
        let d = s.dev.as_mut().unwrap();
        d.edit.locals.clear();
        d.edit.crop = None;
        d.edit.angle = 0.0;
        let mut sky = glint_core::local::Local::new(glint_core::local::Shape::Sky { sensitivity: 0.5, feather: 0.2 }, "Sky 1");
        sky.adj.exposure = -0.8;
        sky.adj.temp = -20.0;
        d.edit.locals.push(sky);
        d.local.sel = Some(0);
        d.local.show_mask = true;
        settle(&ctx, &mut s, &mut r);
        shot(&ctx, &mut s, &mut r, "10-sky", &dir);
        let d = s.dev.as_mut().unwrap();
        d.edit.locals[0] = glint_core::local::Local::new(glint_core::local::Shape::Color { hue: 210.0, range: 30.0, sat_min: 0.25, feather: 0.4 }, "Color range 1");
        settle(&ctx, &mut s, &mut r);
        shot(&ctx, &mut s, &mut r, "11-color", &dir);
    }
}
