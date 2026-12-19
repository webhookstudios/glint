//! Map view: photos that carry a place, shown as pins on a built-in world map. No internet is
//! used: the land and borders are drawn from outlines stored in Glint.

use egui::{Align2, Color32, CornerRadius, FontId, Margin, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use glint_core::geo;
use sedge_kit::{self as kit, icons};

use crate::state::{Action, Studio};

/// Pixels across the whole world when fully zoomed out; the most it can grow to.
const MAX_SCALE: f64 = 4_000_000.0;
/// Pins closer than this (in screen pixels) are drawn as one.
const PIN_CELL: f64 = 46.0;

pub struct MapView {
    /// The middle of the screen, in map units.
    pub cx: f64,
    pub cy: f64,
    /// Pixels per map unit (the world is `scale` pixels wide).
    pub scale: f64,
    fitted: bool,
    /// Photos of the pin that was clicked.
    pub picked: Vec<i64>,
}

impl MapView {
    pub fn new() -> Self {
        Self { cx: 0.5, cy: 0.5, scale: 800.0, fitted: false, picked: Vec::new() }
    }

    /// Zooms so all the given points show, with some room around them.
    fn fit(&mut self, pts: &[(i64, f64, f64)], area: Rect) {
        self.fitted = true;
        if pts.is_empty() {
            self.cx = 0.5;
            self.cy = 0.45;
            self.scale = min_scale(area);
            return;
        }
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(_, x, y) in pts {
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        self.cx = (x0 + x1) / 2.0;
        self.cy = (y0 + y1) / 2.0;
        let (dx, dy) = ((x1 - x0) * 1.35 + 0.0005, (y1 - y0) * 1.35 + 0.0005);
        let want = (area.width() as f64 / dx).min(area.height() as f64 / dy);
        self.scale = want.clamp(min_scale(area), 3000.0);
    }

    fn clamp(&mut self, area: Rect) {
        self.scale = self.scale.clamp(min_scale(area), MAX_SCALE);
        self.cx = self.cx.rem_euclid(1.0);
        let half = (area.height() as f64 / self.scale / 2.0).min(0.5);
        self.cy = self.cy.clamp(half, 1.0 - half);
    }

    fn to_screen(&self, area: Rect, x: f64, y: f64) -> Pos2 {
        Pos2::new(area.center().x + ((x - self.cx) * self.scale) as f32, area.center().y + ((y - self.cy) * self.scale) as f32)
    }
}

fn min_scale(area: Rect) -> f64 {
    area.height().max(200.0) as f64
}

/// Photos with a usable place: (id, map x, map y).
fn located(s: &Studio) -> (Vec<(i64, f64, f64)>, usize) {
    let mut pts = Vec::new();
    let mut without = 0;
    for p in &s.photos {
        match p.gps {
            Some((la, lo)) if la.abs() <= 90.0 && lo.abs() <= 180.0 && !(la == 0.0 && lo == 0.0) => {
                let (x, y) = geo::project(lo, la);
                pts.push((p.id, x, y));
            }
            _ => without += 1,
        }
    }
    (pts, without)
}

pub fn show(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    let (pts, without) = located(s);
    egui::Panel::top("map-bar")
        .exact_size(44.0)
        .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(10, 4)).stroke(Stroke::new(1.0, p.line)))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if kit::icon_button(ui, icons::ARROW_LEFT, "Back to the grid (Esc)").clicked() {
                    s.actions.push(Action::CloseMap);
                }
                ui.label(RichText::new(format!("{} on the map", crate::widgets::plural(pts.len(), "photo", "photos"))).strong());
                if without > 0 {
                    ui.label(RichText::new(format!("{without} shown photos have no place")).small().color(p.muted));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Show all").on_hover_text("Zoom to where all the photos are").clicked() {
                        if let Some(m) = s.map.as_mut() {
                            m.fitted = false;
                        }
                    }
                    ui.label(RichText::new("Scroll to zoom, drag to move, click a pin to see its photos").small().color(p.muted));
                });
            });
        });

    let have_strip = s.map.as_ref().is_some_and(|m| !m.picked.is_empty());
    if have_strip {
        egui::Panel::bottom("map-strip")
            .exact_size(132.0)
            .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(10, 8)).stroke(Stroke::new(1.0, p.line)))
            .show(ui, |ui| strip(ui, s));
    }

    egui::CentralPanel::default().frame(egui::Frame::new().fill(p.view_bg)).show(ui, |ui| {
        let area = ui.max_rect();
        let Some(mut view) = s.map.take() else { return };
        view.picked.retain(|id| s.index_of(*id).is_some());
        if !view.fitted {
            view.fit(&pts, area);
        }
        let resp = ui.interact(area, ui.scope_id().with("map-canvas"), Sense::click_and_drag());

        // Moving and zooming.
        if resp.dragged() {
            let d = resp.drag_delta();
            view.cx -= d.x as f64 / view.scale;
            view.cy -= d.y as f64 / view.scale;
        }
        if resp.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = (scroll as f64 * 0.0025).exp() * pinch as f64;
            zoom_at(&mut view, area, resp.hover_pos().unwrap_or(area.center()), factor);
        }
        if resp.double_clicked() {
            zoom_at(&mut view, area, resp.interact_pointer_pos().unwrap_or(area.center()), 2.0);
        }
        view.clamp(area);

        let painter = ui.painter_at(area);
        painter.rect_filled(area, CornerRadius::ZERO, kit::mix(p.view_bg, p.accent, 0.06));
        draw_land(&painter, &view, area, &p);
        draw_grid(&painter, &view, area, &p);

        // Pins.
        let groups = geo::cluster(&pts, PIN_CELL / view.scale);
        let hover = resp.hover_pos();
        let mut hit: Option<(f32, usize)> = None;
        let mut spots: Vec<(Pos2, f32, usize)> = Vec::new();
        for (gi, g) in groups.iter().enumerate() {
            let r = pin_radius(g.ids.len());
            for k in -2..=2 {
                let at = view.to_screen(area, g.x + k as f64, g.y);
                if !area.expand(r + 4.0).contains(at) {
                    continue;
                }
                spots.push((at, r, gi));
                if let Some(h) = hover {
                    let d = at.distance(h);
                    if d <= r + 3.0 && hit.is_none_or(|(b, _)| d < b) {
                        hit = Some((d, gi));
                    }
                }
            }
        }
        for (at, r, gi) in &spots {
            let g = &groups[*gi];
            let picked = !view.picked.is_empty() && g.ids.iter().any(|i| view.picked.contains(i));
            let hot = hit.is_some_and(|(_, h)| h == *gi);
            painter.circle_filled(*at + Vec2::new(0.0, 1.5), *r + 1.0, Color32::from_black_alpha(70));
            painter.circle_filled(*at, *r, if hot { kit::mix(p.accent, Color32::WHITE, 0.25) } else { p.accent });
            painter.circle_stroke(*at, *r, Stroke::new(if picked { 3.0 } else { 1.5 }, if picked { p.fg } else { Color32::WHITE }));
            if g.ids.len() > 1 {
                painter.text(*at, Align2::CENTER_CENTER, compact(g.ids.len()), FontId::proportional(if *r > 13.0 { 12.0 } else { 11.0 }), Color32::WHITE);
            }
        }
        if let Some((_, gi)) = hit {
            let g = &groups[gi];
            if let Some((at, r, _)) = spots.iter().find(|(_, _, i)| *i == gi) {
                let text = if g.ids.len() == 1 { s.photo(g.ids[0]).map(|p| p.name.clone()).unwrap_or_default() } else { crate::widgets::plural(g.ids.len(), "photo", "photos") };
                let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), p.fg);
                let rect = Rect::from_min_size(Pos2::new(at.x - galley.size().x / 2.0 - 7.0, at.y - r - galley.size().y - 14.0), galley.size() + Vec2::new(14.0, 8.0)).translate(Vec2::ZERO);
                painter.rect_filled(rect, CornerRadius::same(6), p.popover_bg);
                painter.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
                painter.galley(rect.min + Vec2::new(7.0, 4.0), galley, p.fg);
            }
            ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::PointingHand);
        }

        if pts.is_empty() {
            let msg = if s.photos.is_empty() { "No photos shown" } else { "None of the shown photos has a place" };
            painter.text(area.center(), Align2::CENTER_CENTER, msg, FontId::proportional(16.0), p.muted);
            painter.text(area.center() + Vec2::new(0.0, 24.0), Align2::CENTER_CENTER, "Photos from phones and cameras with GPS show up here", FontId::proportional(12.0), p.muted);
        }
        painter.text(area.right_bottom() - Vec2::new(8.0, 6.0), Align2::RIGHT_BOTTOM, "Outlines: Natural Earth", FontId::proportional(10.0), kit::mix(p.view_bg, p.fg, 0.4));

        if resp.clicked() {
            if let Some((_, gi)) = hit {
                let ids = groups[gi].ids.clone();
                s.selected = ids.iter().copied().collect();
                s.active = ids.first().copied();
                s.anchor = s.active;
                view.picked = ids;
            } else {
                view.picked.clear();
            }
        }
        s.map = Some(view);
    });
}

fn pin_radius(n: usize) -> f32 {
    if n <= 1 { 8.0 } else { 11.0 + (n as f32).log2().min(6.0) * 1.2 }
}

fn compact(n: usize) -> String {
    if n >= 10_000 { format!("{}k", n / 1000) } else if n >= 1000 { format!("{:.1}k", n as f32 / 1000.0) } else { n.to_string() }
}

/// Zooms by `factor`, keeping the place under `at` where it is.
fn zoom_at(v: &mut MapView, area: Rect, at: Pos2, factor: f64) {
    if (factor - 1.0).abs() < 1e-6 {
        return;
    }
    let off = ((at.x - area.center().x) as f64, (at.y - area.center().y) as f64);
    let (wx, wy) = (v.cx + off.0 / v.scale, v.cy + off.1 / v.scale);
    v.scale = (v.scale * factor).clamp(min_scale(area), MAX_SCALE);
    v.cx = wx - off.0 / v.scale;
    v.cy = wy - off.1 / v.scale;
}

fn draw_land(painter: &egui::Painter, v: &MapView, area: Rect, p: &kit::Palette) {
    let w = geo::world();
    let land = kit::mix(p.view_bg, p.fg, 0.10);
    let edge = kit::mix(p.view_bg, p.fg, 0.30);
    for k in -2..=2 {
        let off = k as f64;
        let left = v.to_screen(area, off, 0.0).x;
        let right = left + v.scale as f32;
        if right < area.left() || left > area.right() {
            continue;
        }
        let mut mesh = Mesh::default();
        let sp = |q: [f32; 2]| v.to_screen(area, q[0] as f64 + off, q[1] as f64);
        for t in &w.tris {
            let (a, b, c) = (sp(t[0]), sp(t[1]), sp(t[2]));
            let bb = Rect::from_min_max(Pos2::new(a.x.min(b.x).min(c.x), a.y.min(b.y).min(c.y)), Pos2::new(a.x.max(b.x).max(c.x), a.y.max(b.y).max(c.y)));
            if !bb.intersects(area) {
                continue;
            }
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(a, land);
            mesh.colored_vertex(b, land);
            mesh.colored_vertex(c, land);
            mesh.add_triangle(i, i + 1, i + 2);
        }
        painter.add(Shape::mesh(mesh));
        for r in &w.rings {
            let pts: Vec<Pos2> = r.iter().map(|q| v.to_screen(area, geo::project(q[0] as f64, q[1] as f64).0 + off, geo::project(q[0] as f64, q[1] as f64).1)).collect();
            // Cut the line at needle-sharp corners: a joined stroke would draw a long spike there.
            for part in split_sharp(&pts) {
                painter.add(Shape::line(part, Stroke::new(0.8, edge)));
            }
        }
    }
}

/// Splits a closed outline into pieces wherever it turns back on itself sharply.
fn split_sharp(pts: &[Pos2]) -> Vec<Vec<Pos2>> {
    let n = pts.len();
    if n < 3 {
        return vec![pts.to_vec()];
    }
    let mut parts: Vec<Vec<Pos2>> = vec![Vec::new()];
    for i in 0..=n {
        let cur = pts[i % n];
        let (prev, next) = (pts[(i + n - 1) % n], pts[(i + 1) % n]);
        parts.last_mut().unwrap().push(cur);
        let (a, b) = (cur - prev, next - cur);
        let (la, lb) = (a.length(), b.length());
        if la > 0.01 && lb > 0.01 && (a.x * b.x + a.y * b.y) / (la * lb) < -0.5 {
            parts.push(vec![cur]);
        }
    }
    parts.retain(|p| p.len() > 1);
    parts
}

/// Faint lines of latitude and longitude, with their numbers, so there is a sense of where you
/// are without street names.
fn draw_grid(painter: &egui::Painter, v: &MapView, area: Rect, p: &kit::Palette) {
    let deg_px = v.scale / 360.0;
    let step = [30.0, 10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01].into_iter().find(|s| s * deg_px >= 90.0).unwrap_or(0.005);
    let line = Stroke::new(1.0, kit::mix(p.view_bg, p.fg, 0.07));
    let text = kit::mix(p.view_bg, p.fg, 0.45);
    let (l0, _) = geo::unproject(v.cx + (area.left() - area.center().x) as f64 / v.scale, v.cy);
    let (l1, _) = geo::unproject(v.cx + (area.right() - area.center().x) as f64 / v.scale, v.cy);
    let mut lon = (l0 / step).floor() * step;
    let mut n = 0;
    while lon <= l1 && n < 400 {
        let x = v.to_screen(area, (lon + 180.0) / 360.0, 0.0).x;
        painter.line_segment([Pos2::new(x, area.top()), Pos2::new(x, area.bottom())], line);
        let shown = ((lon + 180.0).rem_euclid(360.0)) - 180.0;
        painter.text(Pos2::new(x + 3.0, area.top() + 2.0), Align2::LEFT_TOP, degrees(shown, 'E', 'W', step), FontId::proportional(10.0), text);
        lon += step;
        n += 1;
    }
    let (_, top) = geo::unproject(v.cx, v.cy + (area.top() - area.center().y) as f64 / v.scale);
    let (_, bottom) = geo::unproject(v.cx, v.cy + (area.bottom() - area.center().y) as f64 / v.scale);
    let mut lat = (bottom.max(-geo::MAX_LAT) / step).floor() * step;
    let mut n = 0;
    while lat <= top.min(geo::MAX_LAT) && n < 400 {
        let y = v.to_screen(area, 0.0, geo::project(0.0, lat).1).y;
        painter.line_segment([Pos2::new(area.left(), y), Pos2::new(area.right(), y)], line);
        painter.text(Pos2::new(area.left() + 4.0, y - 2.0), Align2::LEFT_BOTTOM, degrees(lat, 'N', 'S', step), FontId::proportional(10.0), text);
        lat += step;
        n += 1;
    }
}

fn degrees(v: f64, pos: char, neg: char, step: f64) -> String {
    let places = if step >= 1.0 { 0 } else if step >= 0.1 { 1 } else { 2 };
    format!("{:.places$}°{}", v.abs(), if v < 0.0 { neg } else if v > 0.0 { pos } else { ' ' }).trim().to_string()
}

/// The photos of the clicked pin, as a row of thumbnails.
fn strip(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    let ids: Vec<i64> = s.map.as_ref().map(|m| m.picked.clone()).unwrap_or_default();
    let total = ids.len();
    ui.label(RichText::new(format!("{} here. Double-click one to open it.", crate::widgets::plural(total, "photo", "photos"))).small().color(p.muted));
    egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            for id in ids.iter().take(300) {
                let Some(photo) = s.photo(*id).cloned() else { continue };
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(88.0), Sense::click());
                ui.painter().rect_filled(rect, CornerRadius::same(6), p.card_bg);
                if let Some(t) = s.loader.thumb(&photo).and_then(|o| o.cloned()) {
                    let ta = t.resolution()[0] as f32 / t.resolution()[1].max(1) as f32;
                    let fit = rect.shrink(3.0);
                    let size = if fit.width() / fit.height() > ta { Vec2::new(fit.height() * ta, fit.height()) } else { Vec2::new(fit.width(), fit.width() / ta) };
                    ui.painter().image(t.id(), Rect::from_center_size(fit.center(), size), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
                if s.active == Some(*id) {
                    ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(2.5, p.accent), egui::StrokeKind::Inside);
                }
                let resp = resp.on_hover_text(photo.name.clone());
                if resp.double_clicked() {
                    s.actions.push(Action::CloseMap);
                    s.actions.push(Action::Open(*id));
                } else if resp.clicked() {
                    s.active = Some(*id);
                    s.anchor = Some(*id);
                    s.selected = std::iter::once(*id).collect();
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_keeps_the_place_under_the_pointer_still() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0));
        let mut v = MapView::new();
        v.scale = 2000.0;
        v.cx = 0.3;
        v.cy = 0.4;
        let at = Pos2::new(250.0, 200.0);
        let before = geo::unproject(v.cx + (at.x - area.center().x) as f64 / v.scale, v.cy + (at.y - area.center().y) as f64 / v.scale);
        zoom_at(&mut v, area, at, 3.0);
        let after = geo::unproject(v.cx + (at.x - area.center().x) as f64 / v.scale, v.cy + (at.y - area.center().y) as f64 / v.scale);
        assert!((before.0 - after.0).abs() < 1e-6 && (before.1 - after.1).abs() < 1e-6);
        assert!((v.scale - 6000.0).abs() < 1e-6);
    }

    #[test]
    fn the_view_stays_on_the_map_and_wraps_sideways() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0));
        let mut v = MapView::new();
        v.scale = 50.0;
        v.cx = 1.7;
        v.cy = -3.0;
        v.clamp(area);
        assert!(v.scale >= 700.0, "cannot zoom out past the whole world");
        assert!((v.cx - 0.7).abs() < 1e-9);
        assert!(v.cy >= 0.0 && v.cy <= 1.0);
    }

    #[test]
    fn fitting_centres_on_the_photos_and_never_zooms_past_a_city() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0));
        let (x, y) = geo::project(-95.0, 40.0);
        let mut v = MapView::new();
        v.fit(&[(1, x, y)], area);
        assert!((v.cx - x).abs() < 1e-9 && (v.cy - y).abs() < 1e-9);
        assert!(v.scale <= 3000.0);
        let (x2, y2) = geo::project(10.0, 50.0);
        v.fit(&[(1, x, y), (2, x2, y2)], area);
        assert!(v.scale < 3000.0 && v.scale >= 700.0, "{}", v.scale);
    }

    #[test]
    fn outlines_are_cut_at_needle_sharp_corners_only() {
        let square = [Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0), Pos2::new(0.0, 10.0)];
        assert_eq!(split_sharp(&square).len(), 1, "right angles are drawn as one line");
        let spike = [Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(1.0, 0.5), Pos2::new(10.0, 8.0)];
        assert!(split_sharp(&spike).len() >= 2);
    }

    #[test]
    fn degrees_read_naturally() {
        assert_eq!(degrees(-33.0, 'N', 'S', 1.0), "33°S");
        assert_eq!(degrees(10.5, 'E', 'W', 0.5), "10.5°E");
        assert_eq!(degrees(0.0, 'N', 'S', 10.0), "0°");
    }

    fn frame(ctx: &egui::Context, s: &mut Studio, r: &mut crate::snapshot::Raster, events: Vec<egui::Event>) -> egui::FullOutput {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| show(ui, s));
        r.take_textures(&mut out.textures_delta);
        out
    }

    #[test]
    fn the_map_shows_photos_with_places_groups_close_ones_and_a_click_picks_a_pin() {
        use glint_core::settings::Paths;
        use std::sync::atomic::AtomicBool;
        let root = std::env::temp_dir().join(format!("glint-test-{}-map", std::process::id()));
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
        // Three close together in Nebraska, one in Paris, one in Sydney, one on the null island
        // mistake, one with nothing.
        let spots = [Some((40.70, -99.08)), Some((40.71, -99.07)), Some((40.69, -99.09)), Some((48.86, 2.35)), Some((-33.87, 151.21)), Some((0.0, 0.0)), None];
        for (p, g) in s.photos.iter_mut().zip(spots) {
            p.gps = g;
        }
        let ids: Vec<i64> = s.photos.iter().map(|p| p.id).collect();
        s.apply_action(&ctx, Action::OpenMap);
        assert!(s.map.is_some());
        let mut r = crate::snapshot::Raster::default();
        for _ in 0..3 {
            frame(&ctx, &mut s, &mut r, vec![]);
        }
        let (pts, without) = located(&s);
        assert_eq!((pts.len(), without), (5, 2), "the 0,0 guess and the missing place are left out");
        // Fitted to all five, which spans the world.
        assert!(s.map.as_ref().unwrap().scale < 1500.0);

        // Zoom in on Nebraska: the three photos stay one pin at world scale and click picks them.
        let area = Rect::from_min_max(Pos2::new(0.0, 44.0), Pos2::new(1200.0, 800.0));
        let (x, y) = geo::project(-99.08, 40.70);
        {
            let m = s.map.as_mut().unwrap();
            m.cx = x;
            m.cy = y;
            m.scale = 3000.0;
        }
        // (The view keeps itself on the map, so let it settle before aiming.)
        frame(&ctx, &mut s, &mut r, vec![]);
        let at = s.map.as_ref().unwrap().to_screen(area, x, y);
        let click = |pos: Pos2, down: bool| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() };
        frame(&ctx, &mut s, &mut r, vec![egui::Event::PointerMoved(at)]);
        frame(&ctx, &mut s, &mut r, vec![click(at, true)]);
        frame(&ctx, &mut s, &mut r, vec![click(at, false)]);
        let m = s.map.as_ref().unwrap();
        let mut got = m.picked.clone();
        got.sort();
        assert_eq!(got, ids[..3].to_vec(), "one click picks the whole group");
        assert_eq!(s.selected.len(), 3);
        // The strip of thumbnails draws.
        frame(&ctx, &mut s, &mut r, vec![]);

        if let Some(dir) = std::env::var_os("GLINT_SNAPSHOT_DIR") {
            let dir = std::path::PathBuf::from(dir);
            let out = frame(&ctx, &mut s, &mut r, vec![]);
            r.draw(&ctx, &out, (1200, 800)).save(dir.join("map-nebraska.png")).unwrap();
            s.map.as_mut().unwrap().fitted = false;
            s.map.as_mut().unwrap().picked.clear();
            frame(&ctx, &mut s, &mut r, vec![egui::Event::PointerGone]);
            frame(&ctx, &mut s, &mut r, vec![]);
            let out = frame(&ctx, &mut s, &mut r, vec![]);
            r.draw(&ctx, &out, (1200, 800)).save(dir.join("map-world.png")).unwrap();
        }

        s.apply_action(&ctx, Action::CloseMap);
        assert!(s.map.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
