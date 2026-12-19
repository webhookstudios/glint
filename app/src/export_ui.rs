//! The Export window: where the finished files go, their format and size, and contact sheets.

use egui::{Margin, RichText, Stroke, Vec2};
use glint_core::export::{Format, Page, Resize, Sharpen, Watermark};
use sedge_kit as kit;

use crate::state::{Action, Dialog, Studio};
use crate::widgets::plural;

pub fn window(ctx: &egui::Context, s: &mut Studio) {
    let Some(Dialog::Export { ids, sheet }) = &s.dialog else { return };
    let (n, mut sheet_now) = (ids.len(), *sheet);
    let p = kit::palette(ctx);
    let frame = egui::Frame::window(&ctx.global_style()).fill(p.popover_bg).stroke(Stroke::new(1.0, p.line)).corner_radius(egui::CornerRadius::same(16)).inner_margin(Margin::same(20));
    let mut open = true;
    let mut start = false;
    egui::Window::new("Export").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).default_width(440.0).frame(frame).show(ctx, |ui| {
        ui.label(RichText::new(format!("{} · your originals are not changed", plural(n, "photo", "photos"))).small().color(p.muted));
        ui.add_space(6.0);
        kit::segmented(ui, "export-kind", &mut sheet_now, &[(false, "Pictures"), (true, "Contact sheet")]);
        ui.add_space(8.0);
        let over = s.export_over && !sheet_now;
        if !sheet_now {
            ui.horizontal(|ui| {
                ui.label("Save as");
                if kit::pill_small(ui, !s.export_over, "A new copy").clicked() {
                    s.export_over = false;
                }
                if kit::pill_small(ui, s.export_over, "Over the original").clicked() {
                    s.export_over = true;
                }
            });
            ui.add_space(6.0);
        }
        if over {
            ui.label("Each photo's file is replaced with the edited picture, at full size and in its own format (JPEG, PNG, WebP or TIFF). Camera RAW and HEIC photos cannot be replaced and are skipped.");
            ui.add_space(4.0);
            ui.label(RichText::new("Glint keeps the old file in its own \"replaced originals\" folder first. Once saved, the changes are part of the picture, so the photo's settings are cleared.").small().color(p.muted));
        }
        egui::Grid::new("export-grid").num_columns(2).spacing([14.0, 9.0]).show(ui, |ui| {
          if !over {
            ui.label("Save to");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut s.settings.export.dir).desired_width(250.0));
                if ui.add_enabled(s.picker.is_none(), egui::Button::new("Choose…")).clicked() {
                    s.pick(ctx, crate::state::Pick::ExportDir);
                }
            });
            ui.end_row();
            if sheet_now {
                let o = &mut s.settings.sheet;
                ui.label("Page");
                ui.horizontal(|ui| {
                    for pg in Page::ALL {
                        if kit::pill_small(ui, o.page == pg, pg.label()).clicked() {
                            o.page = pg;
                        }
                    }
                });
                ui.end_row();
                ui.label("Columns");
                ui.add(egui::Slider::new(&mut o.columns, 2..=8));
                ui.end_row();
                ui.label("File names");
                ui.checkbox(&mut o.names, "Print under each picture");
                ui.end_row();
                ui.label("");
                let per = glint_core::export::sheet_capacity(o);
                ui.label(RichText::new(format!("{} per page · {}", per, plural(n.div_ceil(per), "page", "pages"))).small().color(p.muted));
                ui.end_row();
            } else {
                let e = &mut s.settings.export;
                ui.label("Format");
                ui.horizontal(|ui| {
                    for f in Format::ALL {
                        if kit::pill_small(ui, e.format == f, f.label()).clicked() {
                            e.format = f;
                        }
                    }
                });
                ui.end_row();
                if e.format == Format::Jpeg {
                    ui.label("Quality");
                    ui.add(egui::Slider::new(&mut e.quality, 50..=100));
                    ui.end_row();
                }
                ui.label("Size");
                ui.vertical(|ui| {
                    let kind = match e.resize {
                        Resize::Original => 0,
                        Resize::LongEdge(_) => 1,
                        Resize::Percent(_) => 2,
                    };
                    ui.horizontal(|ui| {
                        if kit::pill_small(ui, kind == 0, "Original").clicked() {
                            e.resize = Resize::Original;
                        }
                        if kit::pill_small(ui, kind == 1, "Long edge").clicked() && kind != 1 {
                            e.resize = Resize::LongEdge(2048);
                        }
                        if kit::pill_small(ui, kind == 2, "Percent").clicked() && kind != 2 {
                            e.resize = Resize::Percent(50);
                        }
                    });
                    match &mut e.resize {
                        Resize::LongEdge(v) => {
                            ui.add(egui::DragValue::new(v).range(64..=20000).suffix(" px"));
                        }
                        Resize::Percent(v) => {
                            ui.add(egui::DragValue::new(v).range(5..=400).suffix(" %"));
                        }
                        Resize::Original => {}
                    }
                    if e.resize != Resize::Original {
                        ui.checkbox(&mut e.enlarge, "Allow making pictures bigger");
                    }
                });
                ui.end_row();
                ui.label("Color space");
                ui.vertical(|ui| {
                    let carries = matches!(e.format, Format::Jpeg | Format::Png);
                    ui.horizontal(|ui| {
                        for t in glint_core::proof::Target::BUILT_IN {
                            let on = if carries { e.space == t.id() } else { t == glint_core::proof::Target::Srgb };
                            if ui.add_enabled(carries || t == glint_core::proof::Target::Srgb, egui::Button::selectable(on, t.label())).clicked() {
                                e.space = t.id();
                            }
                        }
                    });
                    let note = if !carries { "WebP and TIFF are saved as sRGB".to_string() } else if e.space == "srgb" { "Works everywhere".to_string() } else { "Wider colors; the profile is saved in the file".to_string() };
                    ui.label(RichText::new(note).small().color(p.muted));
                });
                ui.end_row();
                ui.label("Sharpen");
                ui.horizontal(|ui| {
                    for sh in Sharpen::ALL {
                        if kit::pill_small(ui, e.sharpen == sh, sh.label()).clicked() {
                            e.sharpen = sh;
                        }
                    }
                });
                ui.end_row();
                ui.label("Watermark");
                ui.vertical(|ui| {
                    let mut on = e.watermark.is_some();
                    if ui.checkbox(&mut on, "Write text on each picture").changed() {
                        e.watermark = on.then(|| Watermark { text: "© ".into(), ..Default::default() });
                    }
                    if let Some(w) = &mut e.watermark {
                        ui.add(egui::TextEdit::singleline(&mut w.text).hint_text("Your name").desired_width(220.0));
                        ui.horizontal(|ui| {
                            for (c, t) in [(0u8, "Top left"), (1, "Top right"), (2, "Bottom left"), (3, "Bottom right")] {
                                if kit::pill_small(ui, w.corner == c, t).clicked() {
                                    w.corner = c;
                                }
                            }
                        });
                        ui.add(egui::Slider::new(&mut w.size, 1.0..=10.0).text("Size"));
                        ui.add(egui::Slider::new(&mut w.opacity, 10.0..=100.0).text("Opacity"));
                    }
                });
                ui.end_row();
                if e.format == glint_core::export::Format::Jpeg {
                    ui.label("Details");
                    ui.vertical(|ui| {
                        ui.checkbox(&mut e.keep_details, "Keep camera, lens, settings and date");
                        ui.add_enabled(e.keep_details, egui::Checkbox::new(&mut e.keep_location, "Keep where it was taken"));
                    });
                    ui.end_row();
                }
                ui.label("Add to name");
                ui.add(egui::TextEdit::singleline(&mut e.suffix).hint_text("for example -web").desired_width(160.0));
                ui.end_row();
            }
          }
        });
        ui.add_space(6.0);
        if !over {
            ui.label(RichText::new("Files are never overwritten: a name that is taken gets a number. Camera details can be kept in JPEG files; your original is never changed.").small().color(p.muted));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let ok = over || !s.settings.export.dir.trim().is_empty();
            let label = if sheet_now { "Make contact sheet" } else if over { "Save over originals…" } else { "Export" };
            if ui.add_enabled(ok, egui::Button::new(RichText::new(label).strong())).clicked() {
                if over {
                    s.actions.push(Action::AskReplace);
                } else {
                    start = true;
                }
            }
            if ui.button("Cancel").clicked() {
                s.dialog = None;
            }
        });
    });
    if let Some(Dialog::Export { sheet, .. }) = &mut s.dialog {
        *sheet = sheet_now;
    }
    if !open {
        s.dialog = None;
    }
    if start {
        s.actions.push(Action::StartExport);
    }
}

/// The window that picks which groups of the copied settings to paste.
pub fn paste_window(ctx: &egui::Context, s: &mut Studio) {
    if !matches!(s.dialog, Some(Dialog::Paste)) {
        return;
    }
    let p = kit::palette(ctx);
    let frame = egui::Frame::window(&ctx.global_style()).fill(p.popover_bg).stroke(Stroke::new(1.0, p.line)).corner_radius(egui::CornerRadius::same(16)).inner_margin(Margin::same(20));
    let n = s.targets().len();
    let mut open = true;
    let mut go = false;
    egui::Window::new("Paste settings").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).default_width(340.0).frame(frame).show(ctx, |ui| {
        ui.label(RichText::new(format!("Onto {}. Tick what to bring over.", plural(n, "photo", "photos"))).small().color(p.muted));
        ui.add_space(6.0);
        let q = &mut s.settings.paste;
        parts_boxes(ui, q);
        ui.label(RichText::new("Brush masks and spot removal belong to one picture and are never copied.").small().color(p.muted));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.small_button("All").clicked() {
                *q = glint_core::develop::PasteParts::all();
            }
            if ui.small_button("None").clicked() {
                *q = glint_core::develop::PasteParts::none();
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(q.any(), egui::Button::new(RichText::new("Paste").strong())).clicked() {
                go = true;
            }
            if ui.button("Cancel").clicked() {
                s.dialog = None;
            }
        });
    });
    if go {
        s.actions.push(Action::PasteChosen);
    }
    if !open {
        s.dialog = None;
    }
}

/// The tick boxes for the groups of settings to bring over.
fn parts_boxes(ui: &mut egui::Ui, q: &mut glint_core::develop::PasteParts) {
    ui.checkbox(&mut q.white_balance, "White balance");
    ui.checkbox(&mut q.tone, "Exposure and tone (exposure, contrast, highlights, shadows, whites, blacks)");
    ui.checkbox(&mut q.curve, "Tone curve");
    ui.checkbox(&mut q.color, "Color (vibrance, saturation, black and white)");
    ui.checkbox(&mut q.mixer, "Color mixer");
    ui.checkbox(&mut q.grading, "Color grading");
    ui.checkbox(&mut q.detail, "Detail (clarity, sharpening, noise reduction)");
    ui.checkbox(&mut q.effects, "Effects (vignette)");
    ui.checkbox(&mut q.masks, "Gradient and radial masks");
    ui.checkbox(&mut q.geometry, "Crop, straighten and turn");
}

/// The window that syncs one photo's settings onto the others selected.
pub fn sync_window(ctx: &egui::Context, s: &mut Studio) {
    let Some(Dialog::Sync { from, to }) = &s.dialog else { return };
    let (from, n) = (*from, to.len());
    let name = s.photo(from).map(|p| p.name.clone()).unwrap_or_default();
    let p = kit::palette(ctx);
    let frame = egui::Frame::window(&ctx.global_style()).fill(p.popover_bg).stroke(Stroke::new(1.0, p.line)).corner_radius(egui::CornerRadius::same(16)).inner_margin(Margin::same(20));
    let mut open = true;
    let mut go = false;
    egui::Window::new("Sync settings").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).default_width(360.0).frame(frame).show(ctx, |ui| {
        ui.label(RichText::new(format!("From {name} onto {}. Tick what to bring over.", plural(n, "other photo", "other photos"))).small().color(p.muted));
        ui.add_space(6.0);
        let q = &mut s.settings.sync;
        parts_boxes(ui, q);
        ui.label(RichText::new("Brush masks and spot removal belong to one picture and are never copied.").small().color(p.muted));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.small_button("All").clicked() {
                *q = glint_core::develop::PasteParts::all();
            }
            if ui.small_button("None").clicked() {
                *q = glint_core::develop::PasteParts::none();
            }
        });
        ui.add_space(4.0);
        ui.checkbox(&mut s.settings.sync_match, "Even out brightness (set each photo's exposure to look as bright as this one)");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let ok = s.settings.sync.any() || s.settings.sync_match;
            if ui.add_enabled(ok, egui::Button::new(RichText::new("Sync").strong())).clicked() {
                go = true;
            }
            if ui.button("Cancel").clicked() {
                s.dialog = None;
            }
        });
    });
    if go {
        s.actions.push(Action::SyncChosen);
    }
    if !open {
        s.dialog = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glint_core::settings::Paths;
    use std::sync::atomic::AtomicBool;

    fn draw(ctx: &egui::Context, s: &mut Studio) {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1280.0, 800.0))), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            let _ = ui;
            window(ui.ctx(), s);
        });
        out.textures_delta.clear();
    }

    #[test]
    fn export_window_makes_pictures_and_a_contact_sheet_and_shows_progress_then_a_toast() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-exportui", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        for (i, n) in ["a", "b", "c"].iter().enumerate() {
            image::RgbImage::from_fn(300, 200, |x, y| image::Rgb([(x as usize + i * 40) as u8, y as u8, 90])).save(root.join(format!("photos/{n}.png"))).unwrap();
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        sedge_kit::install_fonts(&ctx);
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let mut s = Studio::with_paths(&ctx, paths);
        s.apply_action(&ctx, Action::SelectAll);
        s.apply_action(&ctx, Action::OpenExport);
        assert!(matches!(s.dialog, Some(Dialog::Export { .. })));
        s.settings.export.dir = root.join("out").to_string_lossy().into();
        s.settings.export.resize = Resize::LongEdge(100);
        draw(&ctx, &mut s);
        for sheet in [false, true] {
            if let Some(Dialog::Export { sheet: sh, .. }) = &mut s.dialog {
                *sh = sheet;
            }
            draw(&ctx, &mut s);
            s.apply_action(&ctx, Action::StartExport);
            assert!(s.export.is_some() && s.dialog.is_none());
            for _ in 0..400 {
                s.poll_export();
                if s.export.is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            assert!(s.export.is_none(), "export never finished");
            assert!(s.toast.as_ref().is_some_and(|t| t.text.starts_with("Exported")), "{:?}", s.toast.as_ref().map(|t| &t.text));
            s.apply_action(&ctx, Action::OpenExport);
        }
        let names: Vec<String> = std::fs::read_dir(root.join("out")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.iter().filter(|n| n.ends_with(".jpg") && !n.starts_with("Contact")).count(), 3, "{names:?}");
        assert!(names.iter().any(|n| n.starts_with("Contact sheet")), "{names:?}");
        let one = names.iter().find(|n| n.starts_with('a')).unwrap();
        assert_eq!(image::open(root.join("out").join(one)).unwrap().width(), 100);
    }
    #[test]
    fn saving_over_the_original_asks_first_and_then_updates_the_photo() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-overexport", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        image::RgbImage::from_fn(300, 200, |x, y| image::Rgb([x as u8, y as u8, 90])).save(root.join("photos/a.png")).unwrap();
        let file = root.join("photos/a.png");
        let before = std::fs::read(&file).unwrap();
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        sedge_kit::install_fonts(&ctx);
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let mut s = Studio::with_paths(&ctx, paths);
        let id = s.photos[0].id;
        s.store_edit(&[id], &glint_core::develop::Edit { exposure: 1.0, ..Default::default() });
        s.select_only(id);
        s.apply_action(&ctx, Action::OpenExport);
        assert!(!s.export_over, "a new copy is the default");
        s.export_over = true;
        draw(&ctx, &mut s);
        s.apply_action(&ctx, Action::AskReplace);
        assert!(s.confirm_replace.is_some());
        assert_eq!(std::fs::read(&file).unwrap(), before, "nothing changes until the yes");
        s.apply_action(&ctx, Action::StartReplace);
        for _ in 0..400 {
            s.poll_export();
            if s.export.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(s.export.is_none());
        assert_ne!(std::fs::read(&file).unwrap(), before);
        assert!(s.catalog.photo(id).unwrap().edit.is_none(), "the edit is now part of the file");
        assert!(root.join("profile/data/replaced originals").read_dir().unwrap().next().is_some());
        let _ = std::fs::remove_dir_all(&root);
    }
}
