//! Window furniture: the top bar, the status bar, dialogs and the toast.

use std::time::Instant;

use egui::{CornerRadius, Margin, RichText, Stroke, Ui, Vec2};
use sedge_kit::{self as kit, icons};

use crate::state::{Action, Dialog, Studio};
use crate::widgets::plural;

pub fn show_header(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(kit::display("Glint", 22.0));
        ui.add_space(14.0);
        let mut changed = false;
        egui::Frame::new().fill(kit::mix(p.window_bg, p.fg, if p.dark { 0.07 } else { 0.05 })).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(8, 0)).show(ui, |ui| {
            ui.label(RichText::new(icons::MAGNIFYING_GLASS).color(p.muted));
            let r = ui.add(egui::TextEdit::singleline(&mut s.filter.text).hint_text("Search name, camera, folder").frame(egui::Frame::NONE).desired_width(260.0));
            changed = r.changed();
            if !s.filter.text.is_empty() && kit::icon_button_sized(ui, icons::X, "Clear search", 13.0, true, None).clicked() {
                s.filter.text.clear();
                changed = true;
            }
        });
        if changed {
            s.viewer = None;
            s.refresh();
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let menu = kit::icon_button(ui, icons::LIST, "Menu");
            // Stay open when a click lands on a fold or a checkbox; items that act close it themselves.
            egui::Popup::menu(&menu).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                // Themes take a lot of room, so they start folded away.
                egui::CollapsingHeader::new(RichText::new(format!("{}  Themes", icons::PALETTE)).strong()).default_open(false).show(ui, |ui| {
                    if kit::theme_picker(ui, &mut s.settings.theme, &mut s.settings.scheme, &mut s.settings.accent).changed {
                        s.settings.save(&s.paths.config);
                    }
                });
                if ui.checkbox(&mut s.settings.edit_copy, "Edit a copy, keep the original").on_hover_text("The first time you change a photo, Glint makes a virtual copy and edits that. Your file is never changed either way.").changed() {
                    s.settings.save(&s.paths.config);
                }
                ui.separator();
                if ui.button(format!("{}  Import a folder…", icons::FOLDER_PLUS)).clicked() {
                    s.actions.push(Action::PickFolder);
                    ui.close();
                }
                if ui.button(format!("{}  Import photos…", icons::IMAGE)).clicked() {
                    s.actions.push(Action::PickFiles);
                    ui.close();
                }
                ui.menu_button(format!("{}  Picture models", icons::SPARKLE), |ui| {
                    for (i, m) in glint_core::ai::ALL.iter().enumerate() {
                        let have = glint_core::ai::installed(m);
                        ui.label(RichText::new(format!("{} ({:.1} MB, {})", m.label, m.size as f32 / 1_000_000.0, m.license)).small().color(p.muted));
                        if let Some(j) = s.model_job.as_ref().filter(|j| j.index == i) {
                            ui.add(egui::ProgressBar::new(j.fraction()).desired_width(180.0));
                            if ui.button("Stop").clicked() {
                                s.actions.push(Action::CancelModel);
                            }
                        } else if have {
                            if ui.button("Remove").clicked() {
                                s.actions.push(Action::RemoveModel(i));
                                ui.close();
                            }
                        } else if ui.button(format!("{}  Download", icons::DOWNLOAD_SIMPLE)).clicked() {
                            s.actions.push(Action::GetModel(i));
                        }
                    }
                    ui.label(RichText::new("Small models that run on this computer: the subject finder for masks, and the face models for People. Nothing is sent anywhere.").small().color(p.muted));
                });
                if ui.button(format!("{}  Check for missing files", icons::WARNING)).on_hover_text("Find photos whose file was moved or deleted. They are only marked").clicked() {
                    s.actions.push(Action::CheckMissing);
                    ui.close();
                }
                if !s.missing.is_empty() && ui.button(format!("{}  Remove missing photos…", icons::TRASH)).clicked() {
                    s.actions.push(Action::AskRemoveMissing);
                    ui.close();
                }
                if ui.button(format!("{}  Watch a folder…", icons::EYE)).on_hover_text("Bring in new photos that appear in a folder while Glint is open").clicked() {
                    s.actions.push(Action::PickWatch);
                    ui.close();
                }
                if !s.settings.watched.is_empty() {
                    ui.menu_button(format!("{}  Watched folders", icons::FOLDER_OPEN), |ui| {
                        for w in s.settings.watched.clone() {
                            let name = std::path::Path::new(&w).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| w.clone());
                            if ui.button(format!("{}  Stop watching {name}", icons::EYE_SLASH)).on_hover_text(&w).clicked() {
                                s.actions.push(Action::UnwatchFolder(w));
                                ui.close();
                            }
                        }
                    });
                }
                if ui.button(format!("{}  Export…", icons::EXPORT)).clicked() {
                    s.actions.push(Action::OpenExport);
                    ui.close();
                }
                ui.separator();
                if ui.button(format!("{}  Keyboard shortcuts", icons::KEYBOARD)).clicked() {
                    s.dialog = Some(Dialog::Shortcuts);
                    ui.close();
                }
                if ui.button(format!("{}  About Glint", icons::INFO)).clicked() {
                    s.dialog = Some(Dialog::About);
                    ui.close();
                }
                ui.separator();
                if ui.button(format!("{}  Quit", icons::SIGN_OUT)).clicked() {
                    s.actions.push(Action::Quit);
                    ui.close();
                }
            });
            if kit::icon_button(ui, icons::SPARKLE, "Assistant (Ctrl+J)").clicked() {
                s.settings.assistant_open = !s.settings.assistant_open;
            }
            let on = s.settings.show_info;
            if kit::icon_button(ui, icons::SIDEBAR_SIMPLE, if on { "Hide details (I)" } else { "Show details (I)" }).clicked() {
                s.settings.show_info = !on;
            }
            if kit::icon_button(ui, icons::FOLDER_PLUS, "Import a folder (Ctrl+I)").clicked() {
                s.actions.push(Action::PickFolder);
            }
        });
    });
}

pub fn show_status(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    ui.horizontal_centered(|ui| {
        if let Some(job) = &s.export {
            let pr = &job.progress;
            let frac = if pr.total > 0 { pr.done as f32 / pr.total as f32 } else { 0.0 };
            ui.add(egui::ProgressBar::new(frac).desired_width(180.0).desired_height(8.0).corner_radius(4));
            ui.label(RichText::new(format!("Exporting {} · {} of {}", job.what, pr.done, pr.total)).small().color(p.muted));
            if kit::icon_button_sized(ui, icons::X, "Stop exporting", 13.0, true, None).clicked() {
                s.actions.push(Action::CancelExport);
            }
        } else if let Some(job) = &s.import {
            let pr = &job.progress;
            let frac = if pr.total > 0 { pr.done as f32 / pr.total as f32 } else { 0.0 };
            ui.add(egui::ProgressBar::new(frac).desired_width(180.0).desired_height(8.0).corner_radius(4));
            ui.label(RichText::new(format!("Importing {} · {} of {}", job.name, pr.done, pr.total)).small().color(p.muted));
            if kit::icon_button_sized(ui, icons::X, "Stop importing", 13.0, true, None).clicked() {
                s.actions.push(Action::CancelImport);
            }
        } else {
            let sel = s.selected.len();
            let text = if sel > 0 { format!("{} selected", sel) } else { plural(s.photos.len(), "photo", "photos") };
            ui.label(RichText::new(text).small().color(p.muted));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().slider_width = 110.0;
            // The circle on a slider grows with the row height; keep this one small.
            ui.spacing_mut().interact_size.y = 16.0;
            let r = ui.add(egui::Slider::new(&mut s.settings.thumb, 110.0..=320.0).show_value(false));
            r.on_hover_text("Thumbnail size");
            ui.label(RichText::new(icons::SQUARES_FOUR).color(p.muted));
        });
    });
}

pub fn show_dialogs(ctx: &egui::Context, s: &mut Studio) {
    let p = kit::palette(ctx);
    let frame = || {
        egui::Frame::window(&ctx.global_style()).fill(p.popover_bg).stroke(Stroke::new(1.0, p.line)).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(20))
    };
    crate::export_ui::window(ctx, s);
    crate::export_ui::paste_window(ctx, s);
    crate::export_ui::sync_window(ctx, s);
    if let Some(d) = &s.dialog {
        let (title, about) = match d {
            Dialog::Export { .. } => return,
            Dialog::Paste | Dialog::Sync { .. } => return,
            Dialog::About => ("About Glint", true),
            Dialog::Shortcuts => ("Keyboard shortcuts", false),
        };
        let mut open = true;
        egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).default_width(400.0).frame(frame()).show(ctx, |ui| {
            if about {
                ui.vertical_centered(|ui| {
                    ui.label(kit::display("Glint", 30.0));
                    ui.label(RichText::new(format!("Version {}", glint_core::VERSION)).color(p.muted));
                    ui.add_space(8.0);
                    ui.label("Sort, fix and finish your photos.");
                    ui.add_space(4.0);
                    ui.label(RichText::new("Your originals are never changed. Glint keeps its list of photos, ratings and albums in its own file.").small().color(p.muted));
                    ui.add_space(8.0);
                    ui.label(RichText::new("Part of the Sedge family of webhookstudios apps. MIT license. Fonts: Young Serif and Public Sans (OFL). Icons: Phosphor (MIT). Camera RAW: craft-raw and LightCraft colour tables (MIT or Apache-2.0). HEIC reading: heic-decoder (MIT or Apache-2.0).").small().color(p.muted));
                });
            } else {
                shortcuts(ui);
            }
        });
        if !open {
            s.dialog = None;
        }
    }
    if let Some(ids) = &s.confirm_replace {
        let n = ids.len();
        egui::Window::new("Save over the originals?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).default_width(400.0).frame(frame()).show(ctx, |ui| {
            ui.label(format!("Replace the files of {} with the edited pictures?", plural(n, "photo", "photos")));
            ui.label(RichText::new("This changes the files on your computer. Glint keeps each old file in its \"replaced originals\" folder, but other programs will see the new pictures.").small().color(p.muted));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if kit::suggested_button(ui, "Save over originals").clicked() {
                    s.actions.push(Action::StartReplace);
                }
                if ui.button("Cancel").clicked() {
                    s.confirm_replace = None;
                }
            });
        });
    }
    if s.confirm_forget_faces {
        egui::Window::new("Forget all faces?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).default_width(380.0).frame(frame()).show(ctx, |ui| {
            ui.label("Forget every face Glint found, and every name you gave?");
            ui.label(RichText::new("Your photos are not touched. You can look for faces again, but you will need to name people again.").small().color(p.muted));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if kit::suggested_button(ui, "Forget").clicked() {
                    s.actions.push(Action::ForgetFaces);
                }
                if ui.button("Cancel").clicked() {
                    s.confirm_forget_faces = false;
                }
            });
        });
    }
    let has_copies = s.confirm_remove.as_ref().is_some_and(|ids| ids.iter().any(|i| s.catalog.copies_of(*i) > 0));
    if let Some(ids) = &s.confirm_remove {
        let n = ids.len();
        egui::Window::new("Remove from Glint?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).default_width(380.0).frame(frame()).show(ctx, |ui| {
            ui.label(format!("Remove {} from your library?", plural(n, "photo", "photos")));
            ui.label(RichText::new("The files stay on your computer. Ratings and album places for them are forgotten.").small().color(p.muted));
            if has_copies {
                ui.label(RichText::new("Virtual copies of these photos go with them.").small().color(p.muted));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if kit::suggested_button(ui, "Remove").clicked() {
                    s.actions.push(Action::ConfirmRemove);
                }
                if ui.button("Cancel").clicked() {
                    s.confirm_remove = None;
                }
            });
        });
    }
}

fn shortcuts(ui: &mut Ui) {
    let p = kit::palette(ui.ctx());
    let rows: &[(&str, &str)] = &[
        ("Import a folder", "Ctrl+I"),
        ("Open the selected photo", "Enter or double-click"),
        ("Back to the grid", "Esc"),
        ("Move between photos", "Arrow keys"),
        ("Rate", "1 – 5, and 0 to clear"),
        ("Pick, reject, clear", "P, X, U"),
        ("Color label", "6 red · 7 yellow · 8 green · 9 blue"),
        ("Export the selected photos", "Ctrl+Shift+E"),
        ("Assistant", "Ctrl+J"),
        ("Select all", "Ctrl+A"),
        ("Remove from Glint", "Delete"),
        ("Edit the photo", "D"),
        ("Crop and straighten", "C (while editing)"),
        ("Local edits: masks and spots", "M (while editing)"),
        ("Before and after", "\\ (while editing)"),
        ("Undo and redo", "Ctrl+Z, Ctrl+Shift+Z"),
        ("Copy and paste settings", "Ctrl+Shift+C, Ctrl+Shift+V"),
        ("Choose what to paste", "Ctrl+Alt+V"),
        ("Sync settings onto the other selected photos", "Ctrl+Shift+S"),
        ("Soft proof (see it as a printer would)", "Y (while editing)"),
        ("Compare two to four selected photos", "C"),
        ("Survey: see up to 24 selected photos at once", "N"),
        ("Show the photos on a map", "M"),
        ("Make a virtual copy", "Ctrl+'"),
        ("Stack the selected photos, or unstack", "Ctrl+G, Ctrl+Shift+G"),
        ("Undo or redo a paste, sync or reset on several photos", "Ctrl+Alt+Z, Ctrl+Alt+Shift+Z"),
        ("Show or hide details", "I"),
        ("Focus the search", "Ctrl+F"),
    ];
    egui::Grid::new("shortcuts").num_columns(2).spacing([20.0, 7.0]).show(ui, |ui| {
        for (a, b) in rows {
            ui.label(*a);
            ui.label(RichText::new(*b).color(p.muted));
            ui.end_row();
        }
    });
}

pub fn toast(ctx: &egui::Context, s: &mut Studio) {
    if s.toast.as_ref().is_some_and(|t| Instant::now() > t.until) {
        s.toast = None;
    }
    let Some(t) = &s.toast else { return };
    ctx.request_repaint_after(t.until.saturating_duration_since(Instant::now()));
    let p = kit::palette(ctx);
    let (text, undo) = (t.text.clone(), t.undo && !s.undo_steps.is_empty());
    egui::Area::new(egui::Id::unique("glint-toast")).anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -44.0)).show(ctx, |ui| {
        egui::Frame::new().fill(p.popover_bg).stroke(Stroke::new(1.0, p.accent)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(text).strong());
                if undo && ui.button("Undo").clicked() {
                    s.actions.push(Action::UndoBatch);
                }
            });
        });
    });
}
