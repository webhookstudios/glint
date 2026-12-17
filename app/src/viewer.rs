//! The single-photo view: one big picture with the rating controls underneath.

use std::collections::HashSet;

use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Ui, Vec2};
use sedge_kit::{self as kit, icons};

use crate::state::{Action, Studio};
use crate::widgets::{self, GOLD};

pub fn show(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    let Some(id) = s.viewer else { return };
    let Some(idx) = s.index_of(id) else {
        s.viewer = None;
        return;
    };
    let photo = s.photos[idx].clone();
    let total = s.photos.len();

    if s.dev.is_some() {
        egui::Panel::top("develop-bar")
            .exact_size(44.0)
            .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(10, 4)).stroke(egui::Stroke::new(1.0, p.line)))
            .show(ui, |ui| crate::develop_ui::show_bar(ui, s));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.view_bg)).show(ui, |ui| crate::develop_ui::show_canvas(ui, s));
        return;
    }

    egui::Panel::top("viewer-bar")
        .exact_size(44.0)
        .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(10, 4)).stroke(egui::Stroke::new(1.0, p.line)))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if kit::icon_button(ui, icons::ARROW_LEFT, "Back to the grid (Esc)").clicked() {
                    s.actions.push(Action::CloseViewer);
                }
                ui.label(RichText::new(&photo.name).strong());
                ui.label(RichText::new(format!("{} of {}", idx + 1, total)).small().color(p.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::icon_button(ui, icons::SLIDERS_HORIZONTAL, "Edit this photo (D)").clicked() {
                        s.actions.push(Action::Develop(photo.id));
                    }
                    let on = s.settings.show_info;
                    if kit::icon_button(ui, icons::SIDEBAR_SIMPLE, if on { "Hide details (I)" } else { "Show details (I)" }).clicked() {
                        s.settings.show_info = !on;
                    }
                });
            });
        });

    egui::Panel::bottom("viewer-tools")
        .exact_size(54.0)
        .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(14, 6)).stroke(egui::Stroke::new(1.0, p.line)))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if let Some(r) = widgets::rating_stars(ui, "viewer-stars", photo.rating, 20.0) {
                    s.actions.push(Action::Rate(r));
                }
                ui.add_space(14.0);
                let picked = photo.flag > 0;
                if kit::icon_button_sized(ui, icons::FLAG, if picked { "Picked (P to clear)" } else { "Pick (P)" }, 19.0, true, None).clicked() {
                    s.actions.push(Action::Flag(if picked { 0 } else { 1 }));
                }
                let rejected = photo.flag < 0;
                if kit::icon_button_sized(ui, icons::PROHIBIT, if rejected { "Rejected (X to clear)" } else { "Reject (X)" }, 19.0, true, None).clicked() {
                    s.actions.push(Action::Flag(if rejected { 0 } else { -1 }));
                }
                ui.add_space(14.0);
                if let Some(l) = widgets::label_dots(ui, photo.label) {
                    s.actions.push(Action::Label(l));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if photo.flag > 0 {
                        ui.label(RichText::new("Picked").small().color(GOLD));
                    } else if photo.flag < 0 {
                        ui.label(RichText::new("Rejected").small().color(Color32::from_rgb(0xD9, 0x5A, 0x52)));
                    }
                });
            });
        });

    egui::CentralPanel::default().frame(egui::Frame::new().fill(p.view_bg)).show(ui, |ui| {
        let area = ui.max_rect();
        let preview = s.loader.preview(&photo).map(|o| o.cloned());
        let mut wanted: HashSet<i64> = HashSet::from([photo.id]);
        // Quietly get the neighbors ready so stepping through is instant.
        for n in [idx.wrapping_sub(1), idx + 1] {
            if let Some(np) = s.photos.get(n).cloned() {
                s.loader.preview(&np);
                wanted.insert(np.id);
            }
        }
        let tex = match preview {
            Some(Some(t)) => Some((t, false)),
            _ => s.loader.thumb(&photo).and_then(|o| o.cloned()).map(|t| (t, true)),
        };
        let fit = area.shrink(18.0);
        match tex {
            Some((t, placeholder)) => {
                let ta = t.resolution()[0] as f32 / t.resolution()[1].max(1) as f32;
                let size = if fit.width() / fit.height().max(1.0) > ta { Vec2::new(fit.height() * ta, fit.height()) } else { Vec2::new(fit.width(), fit.width() / ta) };
                let r = Rect::from_center_size(fit.center(), size);
                ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), if placeholder { Color32::from_white_alpha(170) } else { Color32::WHITE });
                if placeholder {
                    ui.painter().text(area.center(), Align2::CENTER_CENTER, "Loading…", FontId::proportional(14.0), Color32::WHITE);
                }
            }
            None => {
                ui.painter().text(area.center(), Align2::CENTER_CENTER, if photo.raw { "No preview for this RAW file yet" } else { "Loading…" }, FontId::proportional(15.0), p.muted);
            }
        }
        // Edge buttons.
        for (side, icon, tip, d, enabled) in [(0, icons::CARET_LEFT, "Previous (←)", -1, idx > 0), (1, icons::CARET_RIGHT, "Next (→)", 1, idx + 1 < total)] {
            if !enabled {
                continue;
            }
            let c = if side == 0 { Pos2::new(area.left() + 28.0, area.center().y) } else { Pos2::new(area.right() - 28.0, area.center().y) };
            let r = Rect::from_center_size(c, Vec2::splat(40.0));
            let resp = ui.interact(r, ui.scope_id().with(("step", side)), Sense::click());
            let near = ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| (h.x - c.x).abs() < 90.0 && (h.y - c.y).abs() < 160.0);
            if near || resp.hovered() {
                ui.painter().circle_filled(c, 20.0, Color32::from_black_alpha(if resp.hovered() { 170 } else { 110 }));
                ui.painter().text(c, Align2::CENTER_CENTER, icon, FontId::proportional(22.0), Color32::WHITE);
            }
            if resp.on_hover_text(tip).clicked() {
                s.actions.push(Action::Step(d));
            }
        }
        s.loader.tidy(&HashSet::new(), &wanted);
    });
    let _ = CornerRadius::ZERO;
}
