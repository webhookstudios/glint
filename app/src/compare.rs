//! Compare view: two to four photos side by side, zoomed and moved together, for choosing the
//! best of a few similar shots.

use std::collections::HashSet;

use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2};
use sedge_kit::{self as kit, icons};

use crate::state::{Action, Studio};
use crate::widgets::{self, GOLD};

pub const MAX: usize = 4;
/// Most photos a survey shows at once.
pub const SURVEY_MAX: usize = 24;
const MAX_ZOOM: f32 = 8.0;

/// The photos being compared, and the zoom and position they share.
pub struct CompareView {
    pub ids: Vec<i64>,
    pub zoom: f32,
    /// Where the middle of the shared view is, as a fraction of each picture from its center.
    pub pan: Vec2,
    /// A survey: many photos at once, each whole, with no shared zoom.
    pub survey: bool,
}

impl CompareView {
    pub fn new(ids: Vec<i64>) -> Self {
        Self { ids, zoom: 1.0, pan: Vec2::ZERO, survey: false }
    }

    pub fn survey(ids: Vec<i64>) -> Self {
        Self { survey: true, ..Self::new(ids) }
    }

    /// Zooms by `factor`, keeping the view inside the pictures.
    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(1.0, MAX_ZOOM);
        self.keep_inside();
    }

    pub fn keep_inside(&mut self) {
        let room = (0.5 - 0.5 / self.zoom).max(0.0);
        self.pan = Vec2::new(self.pan.x.clamp(-room, room), self.pan.y.clamp(-room, room));
    }
}

/// Columns and rows for this many photos.
pub fn grid_for(n: usize) -> (usize, usize) {
    match n {
        0 | 1 => (1, 1),
        2 => (2, 1),
        3 => (3, 1),
        _ => (2, 2),
    }
}

/// Columns and rows that fit `n` equal cells into an area, with cells as square as it allows.
pub fn survey_grid(n: usize, w: f32, h: f32) -> (usize, usize) {
    let n = n.max(1);
    let mut best = (n, 1, f32::MAX);
    for cols in 1..=n {
        let rows = n.div_ceil(cols);
        let (cw, ch) = (w / cols as f32, h / rows as f32);
        // Prefer big cells that are close to 4:3.
        let score = -(cw.min(ch * 1.33)) + (cols * rows - n) as f32 * 0.01;
        if score < best.2 {
            best = (cols, rows, score);
        }
    }
    (best.0, best.1)
}

/// The part of a picture to show: x, y, width and height as fractions.
pub fn view_uv(zoom: f32, pan: Vec2) -> Rect {
    let half = 0.5 / zoom.max(1.0);
    let c = Pos2::new((0.5 + pan.x).clamp(half, 1.0 - half), (0.5 + pan.y).clamp(half, 1.0 - half));
    Rect::from_center_size(c, Vec2::splat(half * 2.0))
}

/// The survey: every selected photo whole on one screen, to see the whole set at once.
fn show_survey(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    let Some(view) = s.compare.as_ref() else { return };
    let ids = view.ids.clone();
    egui::Panel::top("survey-bar")
        .exact_size(44.0)
        .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(10, 4)).stroke(Stroke::new(1.0, p.line)))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if kit::icon_button(ui, icons::ARROW_LEFT, "Back to the grid (Esc)").clicked() {
                    s.actions.push(Action::CloseCompare);
                }
                ui.label(RichText::new(format!("Survey of {} photos", ids.len())).strong());
                ui.label(RichText::new("Click one, then rate, pick or reject it. The cross takes it out of the survey.").small().color(p.muted));
            });
        });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(p.view_bg).inner_margin(Margin::same(8))).show(ui, |ui| {
        let area = ui.max_rect();
        let (cols, rows) = survey_grid(ids.len(), area.width(), area.height());
        let gap = 6.0;
        let cw = (area.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = (area.height() - gap * (rows as f32 - 1.0)) / rows as f32;
        let mut wanted: HashSet<i64> = HashSet::new();
        let mut drop: Option<i64> = None;
        for (n, id) in ids.iter().enumerate() {
            let Some(photo) = s.photo(*id).cloned() else { continue };
            wanted.insert(photo.id);
            let (c, r) = (n % cols, n / cols);
            let cell = Rect::from_min_size(Pos2::new(area.left() + c as f32 * (cw + gap), area.top() + r as f32 * (ch + gap)), Vec2::new(cw, ch));
            let focused = s.active == Some(photo.id);
            ui.painter().rect_filled(cell, CornerRadius::same(8), p.card_bg);
            let resp = ui.interact(cell, ui.scope_id().with(("srv", photo.id)), Sense::click());
            let tex = match s.loader.preview(&photo).map(|o| o.cloned()) {
                Some(Some(t)) => Some(t),
                _ => s.loader.thumb(&photo).and_then(|o| o.cloned()),
            };
            let strip_h = 22.0;
            let fit = Rect::from_min_max(cell.min, Pos2::new(cell.right(), cell.bottom() - strip_h)).shrink(4.0);
            if let Some(t) = tex {
                let ta = t.resolution()[0] as f32 / t.resolution()[1].max(1) as f32;
                let size = if fit.width() / fit.height().max(1.0) > ta { Vec2::new(fit.height() * ta, fit.height()) } else { Vec2::new(fit.width(), fit.width() / ta) };
                let tint = if photo.flag < 0 { Color32::from_white_alpha(90) } else { Color32::WHITE };
                ui.painter().image(t.id(), Rect::from_center_size(fit.center(), size), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
            }
            if resp.clicked() {
                s.select_only(photo.id);
            }
            if focused {
                ui.painter().rect_stroke(cell, CornerRadius::same(8), Stroke::new(2.5, p.accent), egui::StrokeKind::Inside);
            }
            let strip = Rect::from_min_max(Pos2::new(cell.left() + 6.0, cell.bottom() - strip_h), Pos2::new(cell.right() - 6.0, cell.bottom() - 1.0));
            ui.scope_builder(UiBuilder::new().max_rect(strip), |ui| {
                ui.horizontal_centered(|ui| {
                    if let Some(r) = widgets::rating_stars(ui, &format!("srv-stars-{}", photo.id), photo.rating, 10.0) {
                        s.select_only(photo.id);
                        s.actions.push(Action::Rate(r));
                    }
                    if photo.flag > 0 {
                        ui.label(RichText::new(icons::FLAG).color(GOLD));
                    }
                    if let Some(col) = widgets::label_color(photo.label) {
                        ui.label(RichText::new("●").color(col));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::icon_button_sized(ui, icons::X, "Take out of the survey", 12.0, true, None).clicked() {
                            drop = Some(photo.id);
                        }
                    });
                });
            });
        }
        if let Some(d) = drop
            && let Some(v) = s.compare.as_mut()
        {
            v.ids.retain(|i| *i != d);
            if v.ids.len() < 2 {
                s.actions.push(Action::CloseCompare);
            }
        }
        s.loader.tidy(&HashSet::new(), &wanted);
    });
}

pub fn show(ui: &mut Ui, s: &mut Studio) {
    if s.compare.as_ref().is_some_and(|c| c.survey) {
        return show_survey(ui, s);
    }
    let p = kit::palette(ui.ctx());
    let Some(view) = s.compare.as_ref() else { return };
    let ids = view.ids.clone();
    let (mut zoom, mut pan) = (view.zoom, view.pan);

    egui::Panel::top("compare-bar")
        .exact_size(44.0)
        .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(10, 4)).stroke(Stroke::new(1.0, p.line)))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if kit::icon_button(ui, icons::ARROW_LEFT, "Back to the grid (Esc)").clicked() {
                    s.actions.push(Action::CloseCompare);
                }
                ui.label(RichText::new(format!("Comparing {} photos", ids.len())).strong());
                ui.label(RichText::new("Scroll to zoom, drag to move all of them together. Click one, then rate or pick it.").small().color(p.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(zoom > 1.0, egui::Button::new("Fit")).on_hover_text("Show whole pictures (double-click a picture to toggle)").clicked() {
                        zoom = 1.0;
                        pan = Vec2::ZERO;
                    }
                    ui.label(RichText::new(format!("{:.0}%", zoom * 100.0)).small().color(p.muted));
                });
            });
        });

    egui::CentralPanel::default().frame(egui::Frame::new().fill(p.view_bg).inner_margin(Margin::same(8))).show(ui, |ui| {
        let area = ui.max_rect();
        let (cols, rows) = grid_for(ids.len());
        let gap = 8.0;
        let cw = (area.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = (area.height() - gap * (rows as f32 - 1.0)) / rows as f32;
        let mut wanted: HashSet<i64> = HashSet::new();
        let mut drag = Vec2::ZERO;
        let mut scroll = 0.0f32;
        let mut toggle_zoom = false;
        let pointer = ui.input(|i| i.pointer.hover_pos());
        for (n, id) in ids.iter().enumerate() {
            let Some(photo) = s.photo(*id).cloned() else { continue };
            wanted.insert(photo.id);
            let (c, r) = (n % cols, n / cols);
            let cell = Rect::from_min_size(Pos2::new(area.left() + c as f32 * (cw + gap), area.top() + r as f32 * (ch + gap)), Vec2::new(cw, ch));
            let strip_h = 34.0;
            let img_area = Rect::from_min_max(cell.min, Pos2::new(cell.right(), cell.bottom() - strip_h)).shrink(2.0);
            let focused = s.active == Some(photo.id);
            ui.painter().rect_filled(cell, CornerRadius::same(10), p.card_bg);
            let resp = ui.interact(img_area, ui.scope_id().with(("cmp", photo.id)), Sense::click_and_drag());
            let preview = s.loader.preview(&photo).map(|o| o.cloned());
            let tex = match preview {
                Some(Some(t)) => Some((t, false)),
                _ => s.loader.thumb(&photo).and_then(|o| o.cloned()).map(|t| (t, true)),
            };
            match tex {
                Some((t, placeholder)) => {
                    let ta = t.resolution()[0] as f32 / t.resolution()[1].max(1) as f32;
                    let fit = img_area.shrink(4.0);
                    let size = if fit.width() / fit.height().max(1.0) > ta { Vec2::new(fit.height() * ta, fit.height()) } else { Vec2::new(fit.width(), fit.width() / ta) };
                    let rect = Rect::from_center_size(fit.center(), size);
                    let tint = if photo.flag < 0 { Color32::from_white_alpha(90) } else if placeholder { Color32::from_white_alpha(170) } else { Color32::WHITE };
                    ui.painter().image(t.id(), rect, view_uv(zoom, pan), tint);
                    if resp.dragged() {
                        // Moving the picture one way moves the view the other way.
                        drag = Vec2::new(-resp.drag_delta().x / (rect.width() * zoom), -resp.drag_delta().y / (rect.height() * zoom));
                    }
                }
                None => {
                    ui.painter().text(img_area.center(), Align2::CENTER_CENTER, "Loading…", FontId::proportional(14.0), p.muted);
                }
            }
            if resp.hovered() && pointer.is_some_and(|h| img_area.contains(h)) {
                scroll += ui.input(|i| i.smooth_scroll_delta.y);
            }
            if resp.double_clicked() {
                toggle_zoom = true;
            } else if resp.clicked() {
                s.select_only(photo.id);
            }
            if resp.dragged() || resp.drag_started() {
                s.select_only(photo.id);
            }
            if focused {
                ui.painter().rect_stroke(cell, CornerRadius::same(10), Stroke::new(2.5, p.accent), egui::StrokeKind::Inside);
            }
            // Marks over the picture.
            if photo.flag > 0 {
                ui.painter().text(Pos2::new(cell.left() + 12.0, cell.top() + 10.0), Align2::LEFT_TOP, icons::FLAG, FontId::new(17.0, widgets::fill_family()), GOLD);
            }
            if let Some(col) = widgets::label_color(photo.label) {
                ui.painter().circle_filled(Pos2::new(cell.right() - 16.0, cell.top() + 16.0), 6.0, col);
            }
            // The row under the picture: name, stars, pick, reject, keep only this.
            let strip = Rect::from_min_max(Pos2::new(cell.left() + 8.0, cell.bottom() - strip_h), Pos2::new(cell.right() - 8.0, cell.bottom() - 2.0));
            ui.scope_builder(UiBuilder::new().max_rect(strip), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new(&photo.name).small().color(if focused { p.fg } else { p.muted }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Keep only this").on_hover_text("Pick this photo and reject the others. Rejected photos are hidden; the Rejected filter brings them back").clicked() {
                            s.actions.push(Action::KeepOnly(photo.id));
                        }
                        if kit::icon_button_sized(ui, icons::PROHIBIT, if photo.flag < 0 { "Rejected (click to clear)" } else { "Reject" }, 15.0, true, None).clicked() {
                            s.select_only(photo.id);
                            s.actions.push(Action::Flag(if photo.flag < 0 { 0 } else { -1 }));
                        }
                        if kit::icon_button_sized(ui, icons::FLAG, if photo.flag > 0 { "Picked (click to clear)" } else { "Pick" }, 15.0, true, None).clicked() {
                            s.select_only(photo.id);
                            s.actions.push(Action::Flag(if photo.flag > 0 { 0 } else { 1 }));
                        }
                        if let Some(r) = widgets::rating_stars(ui, &format!("cmp-stars-{}", photo.id), photo.rating, 13.0) {
                            s.select_only(photo.id);
                            s.actions.push(Action::Rate(r));
                        }
                    });
                });
            });
        }
        if scroll != 0.0 {
            zoom = (zoom * (scroll * 0.004).exp()).clamp(1.0, MAX_ZOOM);
        }
        if toggle_zoom {
            zoom = if zoom > 1.01 { 1.0 } else { 3.0 };
        }
        pan += drag;
        s.loader.tidy(&HashSet::new(), &wanted);
    });
    if let Some(v) = s.compare.as_mut() {
        v.zoom = zoom;
        v.pan = pan;
        v.keep_inside();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survey_cells_fill_a_wide_screen_without_much_waste() {
        for n in [5usize, 9, 12, 24] {
            let (c, r) = survey_grid(n, 1600.0, 900.0);
            assert!(c * r >= n && c * r < n + c.max(r), "{n}: {c}x{r}");
            assert!(c >= r, "a wide screen gets more columns than rows: {n}: {c}x{r}");
        }
        assert_eq!(survey_grid(1, 800.0, 600.0), (1, 1));
    }

    #[test]
    fn layouts_and_zoom_views() {
        assert_eq!([2, 3, 4].map(grid_for), [(2, 1), (3, 1), (2, 2)]);
        let full = view_uv(1.0, Vec2::ZERO);
        assert_eq!((full.min, full.max), (Pos2::ZERO, Pos2::new(1.0, 1.0)));
        let z = view_uv(4.0, Vec2::ZERO);
        assert!((z.width() - 0.25).abs() < 1e-6 && (z.center().x - 0.5).abs() < 1e-6);
        // Pushed past the edge, the view stops at the edge instead of showing outside the picture.
        let edge = view_uv(2.0, Vec2::new(5.0, -5.0));
        assert!((edge.max.x - 1.0).abs() < 1e-6 && edge.min.y.abs() < 1e-6);
        let mut v = CompareView::new(vec![1, 2]);
        v.zoom_by(100.0);
        assert_eq!(v.zoom, MAX_ZOOM);
        v.pan = Vec2::new(9.0, 9.0);
        v.keep_inside();
        assert!(v.pan.x <= 0.5 - 0.5 / MAX_ZOOM + 1e-6);
        v.zoom_by(0.001);
        assert_eq!((v.zoom, v.pan), (1.0, Vec2::ZERO), "zoomed back out, centered");
    }
}
