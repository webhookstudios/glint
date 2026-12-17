//! Small shared pieces: star ratings, color labels, date and size text.

use egui::{Color32, FontFamily, FontId, Pos2, Rect, Sense, Ui, Vec2};
use glint_core::meta;
use sedge_kit::{self as kit, icons};

pub fn fill_family() -> FontFamily {
    FontFamily::Name("phosphor-fill".into())
}

/// Red, yellow, green, blue, purple.
pub const LABELS: [(&str, Color32); 5] = [
    ("Red", Color32::from_rgb(0xD9, 0x5A, 0x52)),
    ("Yellow", Color32::from_rgb(0xE0, 0xB8, 0x6A)),
    ("Green", Color32::from_rgb(0x6B, 0xAA, 0x75)),
    ("Blue", Color32::from_rgb(0x4A, 0x8F, 0xD9)),
    ("Purple", Color32::from_rgb(0x9B, 0x7E, 0xD9)),
];

pub fn label_color(label: u8) -> Option<Color32> {
    (1..=5).contains(&label).then(|| LABELS[label as usize - 1].1)
}

pub const GOLD: Color32 = Color32::from_rgb(0xE0, 0xB8, 0x6A);

/// Paints `n` of 5 stars filled. Used for the small display in grid cells.
pub fn paint_stars(ui: &Ui, origin: Pos2, rating: u8, size: f32, color: Color32, empty: Color32) {
    for i in 0..5 {
        let pos = origin + Vec2::new(i as f32 * size * 1.05, 0.0);
        let (fam, c) = if (i as u8) < rating { (fill_family(), color) } else { (FontFamily::Proportional, empty) };
        ui.painter().text(pos, egui::Align2::LEFT_CENTER, icons::STAR, FontId::new(size, fam), c);
    }
}

/// Five clickable stars. Returns the new rating when one is clicked (clicking the current
/// rating clears it).
pub fn rating_stars(ui: &mut Ui, id: &str, rating: u8, size: f32) -> Option<u8> {
    let p = kit::palette(ui.ctx());
    let step = size * 1.3;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(step * 5.0, size + 8.0), Sense::hover());
    let mut out = None;
    let hover = ui.input(|i| i.pointer.hover_pos()).filter(|h| rect.contains(*h));
    let hover_n = hover.map(|h| (((h.x - rect.left()) / step).floor() as i32 + 1).clamp(1, 5) as u8);
    for i in 0..5u8 {
        let r = Rect::from_min_size(rect.min + Vec2::new(i as f32 * step, 0.0), Vec2::new(step, rect.height()));
        let resp = ui.interact(r, ui.make_persistent_id((id, i)), Sense::click());
        let lit = hover_n.map(|h| i < h).unwrap_or(i < rating);
        let (fam, c) = if lit { (fill_family(), GOLD) } else { (FontFamily::Proportional, kit::mix(p.fg, p.window_bg, 0.55)) };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, icons::STAR, FontId::new(size, fam), c);
        if resp.clicked() {
            out = Some(if rating == i + 1 { 0 } else { i + 1 });
        }
    }
    out
}

/// Colored dots for the five labels plus a clear button. Returns the new label when clicked.
pub fn label_dots(ui: &mut Ui, label: u8) -> Option<u8> {
    let p = kit::palette(ui.ctx());
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        for (i, (name, c)) in LABELS.iter().enumerate() {
            let n = i as u8 + 1;
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
            ui.painter().circle_filled(rect.center(), 7.5, *c);
            if label == n {
                ui.painter().circle_stroke(rect.center(), 10.0, egui::Stroke::new(2.0, p.fg));
            }
            if resp.on_hover_text(*name).clicked() {
                out = Some(if label == n { 0 } else { n });
            }
        }
    });
    out
}

pub fn format_date(secs: i64) -> String {
    if secs <= 0 {
        return "Unknown".into();
    }
    let (y, m, d) = meta::civil_from_secs(secs);
    let t = secs.rem_euclid(86400);
    format!("{d} {} {y}, {:02}:{:02}", &meta::month_name(m)[..3.min(meta::month_name(m).len())], t / 3600, (t % 3600) / 60)
}

pub fn format_bytes(n: i64) -> String {
    let n = n as f64;
    if n >= 1e9 {
        format!("{:.1} GB", n / 1e9)
    } else if n >= 1e6 {
        format!("{:.1} MB", n / 1e6)
    } else {
        format!("{:.0} KB", (n / 1e3).max(1.0))
    }
}

/// "March 2024", for the grid's section headings.
pub fn month_heading(secs: i64) -> String {
    if secs <= 0 {
        return "No date".into();
    }
    let (y, m, _) = meta::civil_from_secs(secs);
    format!("{} {y}", meta::month_name(m))
}

pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_helpers() {
        assert_eq!(format_bytes(4_200_000), "4.2 MB");
        assert_eq!(format_bytes(10), "1 KB");
        assert_eq!(month_heading(1_709_990_000), "March 2024");
        assert_eq!(format_date(0), "Unknown");
        assert_eq!(format_date(1_709_990_000), "9 Mar 2024, 13:13");
        assert_eq!(plural(1, "photo", "photos"), "1 photo");
    }
}
