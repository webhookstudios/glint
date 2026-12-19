//! The details panel: what the selected photo is, and its rating, flag and label.

use egui::{Color32, RichText, ScrollArea, Ui};
use glint_core::Photo;
use sedge_kit::{self as kit, icons};

use crate::state::{Action, Studio};
use crate::widgets::{self, GOLD};

fn row(ui: &mut Ui, name: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    let p = kit::palette(ui.ctx());
    ui.horizontal_top(|ui| {
        ui.add_sized([74.0, 16.0], egui::Label::new(RichText::new(name).small().color(p.muted)));
        ui.add(egui::Label::new(RichText::new(value).size(13.0)).wrap());
    });
}

pub fn show(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    let n = s.selected.len();
    let Some(photo) = s.active.and_then(|id| s.photo(id)).cloned() else {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(icons::INFO).size(30.0).color(p.muted));
            ui.label(RichText::new("Select a photo to see its details").color(p.muted));
        });
        return;
    };
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // Picture
        if let Some(Some(tex)) = s.loader.thumb(&photo) {
            let tex = tex.clone();
            let w = ui.available_width();
            let ta = tex.resolution()[0] as f32 / tex.resolution()[1].max(1) as f32;
            ui.vertical_centered(|ui| ui.add(egui::Image::new(&tex).fit_to_exact_size(egui::vec2(w, (w / ta).min(240.0))).corner_radius(8)));
            ui.add_space(8.0);
        }
        if n > 1 {
            ui.label(kit::display(widgets::plural(n, "photo", "photos") + " selected", 17.0));
            ui.label(RichText::new(format!("Showing details for {}", photo.name)).small().color(p.muted));
        } else {
            ui.label(kit::display(&photo.name, 17.0));
        }
        if s.missing.contains(&photo.id) {
            ui.label(RichText::new(format!("{}  The file is missing: {}", icons::WARNING, photo.path)).small().color(egui::Color32::from_rgb(0xD9, 0x5A, 0x52)));
            if ui.button(format!("{}  Locate…", icons::MAGNIFYING_GLASS)).on_hover_text("Point this photo at its file in the new place").clicked() {
                s.actions.push(Action::Locate(photo.id));
            }
        }
        if let Some(top) = photo.stack {
            let n = s.stack_sizes.get(&top).copied().unwrap_or(0);
            ui.label(RichText::new(format!("{}  In a stack of {}{}", icons::STACK_SIMPLE, n, if top == photo.id { ", on top" } else { "" })).small().color(p.muted));
        }
        if photo.copy_of.is_some() {
            ui.label(RichText::new(format!("{}  Virtual copy: the same file, with its own settings", icons::COPY_SIMPLE)).small().color(p.muted));
        } else if s.catalog.copies_of(photo.id) > 0 {
            ui.label(RichText::new(format!("{}  Has {}", icons::COPY_SIMPLE, widgets::plural(s.catalog.copies_of(photo.id) as usize, "virtual copy", "virtual copies"))).small().color(p.muted));
        }
        ui.add_space(6.0);
        controls(ui, s, &photo);
        ui.add_space(8.0);
        kit::section_card(ui, "Details", |ui| details(ui, &photo));
        people(ui, s, &photo);
        ui.add_space(6.0);
        if ui.button(format!("{}  Make virtual copy", icons::COPY_SIMPLE)).on_hover_text("Another version of the same file with its own settings (Ctrl+')").clicked() {
            s.actions.push(Action::MakeCopy);
        }
        if ui.button(format!("{}  Show in folder", icons::FOLDER_OPEN)).clicked() {
            s.actions.push(Action::Reveal(photo.id));
        }
    });
}

fn controls(ui: &mut Ui, s: &mut Studio, photo: &Photo) {
    if let Some(r) = widgets::rating_stars(ui, "info-stars", photo.rating, 19.0) {
        s.actions.push(Action::Rate(r));
    }
    ui.horizontal(|ui| {
        let picked = photo.flag > 0;
        let rejected = photo.flag < 0;
        if ui.selectable_label(picked, format!("{}  Pick", icons::FLAG)).on_hover_text("Mark as a keeper (P)").clicked() {
            s.actions.push(Action::Flag(if picked { 0 } else { 1 }));
        }
        if ui.selectable_label(rejected, format!("{}  Reject", icons::PROHIBIT)).on_hover_text("Hide from the library view (X)").clicked() {
            s.actions.push(Action::Flag(if rejected { 0 } else { -1 }));
        }
    });
    if let Some(l) = widgets::label_dots(ui, photo.label) {
        s.actions.push(Action::Label(l));
    }
    let _ = (GOLD, Color32::WHITE);
}

/// Who is in the photo, when faces have been grouped.
fn people(ui: &mut Ui, s: &mut Studio, p: &Photo) {
    let pal = kit::palette(ui.ctx());
    let orig = p.copy_of.unwrap_or(p.id);
    let here = if s.people.is_empty() { Vec::new() } else { s.catalog.people_in(orig) };
    if here.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("People").small().color(pal.muted));
        for (pid, name) in here {
            let label = if name.is_empty() { "Unnamed".to_string() } else { name };
            if ui.small_button(&label).on_hover_text("Show their photos").clicked() {
                s.actions.push(Action::SetScope(glint_core::Scope::Person(pid)));
            }
            if ui.small_button(icons::X).on_hover_text(format!("Not {label} (takes this photo out of their group)")).clicked() {
                s.actions.push(Action::NotThisPerson(orig, pid));
            }
        }
    });
}

fn details(ui: &mut Ui, p: &Photo) {
    row(ui, "Taken", &widgets::format_date(p.taken));
    let (w, h) = p.shown_size();
    if w > 0 {
        row(ui, "Size", &format!("{w} × {h}  ({:.1} MP)", (w as f64 * h as f64) / 1e6));
    }
    row(ui, "File", &format!("{}  ·  {}", p.ext.to_uppercase(), widgets::format_bytes(p.size)));
    row(ui, "Camera", &p.camera);
    row(ui, "Lens", &p.lens);
    let mut shot = Vec::new();
    if p.focal > 0.0 {
        shot.push(format!("{:.0} mm", p.focal));
    }
    if p.aperture > 0.0 {
        shot.push(format!("ƒ/{:.1}", p.aperture));
    }
    if !p.shutter.is_empty() {
        shot.push(p.shutter.clone());
    }
    if p.iso > 0 {
        shot.push(format!("ISO {}", p.iso));
    }
    row(ui, "Exposure", &shot.join("  ·  "));
    if let Some((la, lo)) = p.gps {
        row(ui, "Place", &format!("{la:.4}, {lo:.4}"));
    }
    row(ui, "Folder", &p.folder);
}
