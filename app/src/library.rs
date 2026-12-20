//! The library screen: sidebar, filter bar and the photo grid.

use std::collections::HashSet;

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use glint_core::{Photo, Scope, Sort};
use sedge_kit::{self as kit, icons};

use crate::state::{Action, Studio};
use crate::widgets::{self, GOLD, LABELS};

const GAP: f32 = 8.0;
const HEADER_H: f32 = 40.0;

// ---- sidebar -----------------------------------------------------------------------------------

fn nav_row(ui: &mut Ui, selected: bool, icon: &str, label: &str, count: Option<i64>) -> egui::Response {
    let p = kit::palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, CornerRadius::same(8), p.accent_bg);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), p.hover);
    }
    let fg = if selected { p.accent_fg } else { p.fg };
    ui.painter().text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, icon, FontId::proportional(16.0), fg);
    let text_right = rect.right() - if count.is_some() { 44.0 } else { 8.0 };
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(14.0), fg);
    let clip = Rect::from_min_max(rect.min, Pos2::new(text_right, rect.max.y));
    ui.painter().with_clip_rect(clip).galley(Pos2::new(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    if let Some(n) = count {
        let c = if selected { p.accent_fg } else { p.muted };
        ui.painter().text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, n.to_string(), FontId::proportional(12.0), c);
    }
    resp
}

fn heading(ui: &mut Ui, text: &str) {
    let p = kit::palette(ui.ctx());
    ui.add_space(10.0);
    ui.label(RichText::new(text.to_uppercase()).size(11.0).strong().color(p.muted));
    ui.add_space(2.0);
}

pub fn show_sidebar(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let scope = s.filter.scope.clone();
        if nav_row(ui, scope == Scope::All, icons::IMAGES, "All photos", Some(s.total)).clicked() {
            s.actions.push(Action::SetScope(Scope::All));
        }
        if !s.missing.is_empty() {
            let r = nav_row(ui, scope == Scope::Missing, icons::WARNING, "Missing files", Some(s.missing.len() as i64)).on_hover_text("Photos whose file Glint cannot find. Nothing is removed unless you ask");
            if r.clicked() {
                s.actions.push(Action::SetScope(Scope::Missing));
            }
            r.context_menu(|ui| {
                if ui.button(format!("{}  Remove these from Glint…", icons::TRASH)).clicked() {
                    s.actions.push(Action::AskRemoveMissing);
                    ui.close();
                }
            });
        }
        if s.total > 0 && nav_row(ui, scope == Scope::LastImport, icons::CLOCK_COUNTER_CLOCKWISE, "Last import", None).clicked() {
            s.actions.push(Action::SetScope(Scope::LastImport));
        }

        if !s.years.is_empty() {
            heading(ui, "Dates");
            for (y, n) in s.years.clone() {
                if nav_row(ui, scope == Scope::Year(y), icons::CALENDAR_BLANK, &y.to_string(), Some(n)).clicked() {
                    s.actions.push(Action::SetScope(Scope::Year(y)));
                }
            }
        }

        heading(ui, "Albums");
        let mut commit: Option<String> = None;
        let mut cancel = false;
        if let Some(name) = &mut s.new_album {
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(name).hint_text("Album name").desired_width(ui.available_width() - 4.0));
                // Ask for focus only while still editing: asking again after Enter would cancel the finish.
                let lost = r.lost_focus();
                if !lost {
                    r.request_focus();
                }
                if lost {
                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        commit = Some(name.clone());
                    } else {
                        cancel = true;
                    }
                }
            });
        }
        if let Some(n) = commit {
            s.new_album = None;
            s.actions.push(Action::NewAlbumWith(n));
        } else if cancel {
            s.new_album = None;
        }
        for (id, name, n) in s.albums.clone() {
            if s.rename_album.as_ref().is_some_and(|r| r.0 == id) {
                let mut done = None;
                if let Some((_, text)) = &mut s.rename_album {
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(ui.available_width() - 4.0));
                    // Ask for focus only while still editing: asking again after Enter would cancel the finish.
                    let lost = r.lost_focus();
                    if !lost {
                        r.request_focus();
                    }
                    if lost {
                        done = Some(ui.input(|i| i.key_pressed(egui::Key::Enter)).then(|| text.clone()));
                    }
                }
                if let Some(d) = done {
                    s.rename_album = None;
                    if let Some(t) = d {
                        s.actions.push(Action::RenameAlbum(id, t));
                    }
                }
                continue;
            }
            let resp = nav_row(ui, scope == Scope::Album(id), icons::STACK, &name, Some(n));
            if resp.clicked() {
                s.actions.push(Action::SetScope(Scope::Album(id)));
            }
            resp.context_menu(|ui| {
                if ui.button(format!("{}  Rename", icons::PENCIL_SIMPLE)).clicked() {
                    s.rename_album = Some((id, name.clone()));
                    ui.close();
                }
                if ui.button(format!("{}  Delete album", icons::TRASH)).clicked() {
                    s.actions.push(Action::DeleteAlbum(id));
                    ui.close();
                }
            });
        }
        if s.new_album.is_none() && ui.add(egui::Button::new(RichText::new(format!("{}  New album", icons::PLUS)).color(p.muted)).frame(false)).clicked() {
            s.new_album = Some(String::new());
        }

        people_section(ui, s);

        if !s.folders.is_empty() {
            heading(ui, "Folders");
            for (dir, n) in s.folders.clone() {
                let name = std::path::Path::new(&dir).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| dir.clone());
                let watched_here = s.settings.watched.contains(&dir);
                let watched = watched_here || s.settings.watched.iter().any(|w| dir.starts_with(&format!("{w}/")) || dir.starts_with(&format!("{w}\\")));
                let tip = if watched { format!("{dir}\nWatched for new photos") } else { dir.clone() };
                let resp = nav_row(ui, scope == Scope::Folder(dir.clone()), if watched { icons::EYE } else { icons::FOLDER_SIMPLE }, &name, Some(n)).on_hover_text(tip);
                if resp.clicked() {
                    s.actions.push(Action::SetScope(Scope::Folder(dir.clone())));
                }
                resp.context_menu(|ui| {
                    if watched_here {
                        if ui.button(format!("{}  Stop watching", icons::EYE_SLASH)).clicked() {
                            s.actions.push(Action::UnwatchFolder(dir.clone()));
                            ui.close();
                        }
                    } else if !watched && ui.button(format!("{}  Watch for new photos", icons::EYE)).on_hover_text("Bring in new photos that appear in this folder while Glint is open").clicked() {
                        s.actions.push(Action::WatchFolder(dir.clone()));
                        ui.close();
                    }
                });
            }
        }
    });
}

/// The People part of the sidebar: set up, scan, and the groups found.
fn people_section(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    let ready = glint_core::faces::ready();
    ui.horizontal(|ui| {
        ui.label(RichText::new("PEOPLE").size(11.0).strong().color(p.muted));
        if ready || !s.people.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // A small icon button; the menu stays open while you tick options.
                let more = kit::icon_button_sized(ui, icons::DOTS_THREE, "Sort and filter people", 15.0, true, None);
                egui::Popup::menu(&more).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    ui.label(RichText::new("Sort people by").small().color(p.muted));
                    for (key, label) in [("photos", "Number of photos"), ("name", "Name")] {
                        if ui.radio(s.settings.people_sort == key, label).clicked() {
                            s.actions.push(Action::SetPeopleSort(key.into()));
                        }
                    }
                    ui.separator();
                    ui.label(RichText::new("Unnamed groups: show those in at least").small().color(p.muted));
                    for n in [1u32, 2, 3, 5, 10, 20, 50] {
                        let label = if n == 1 { "1 photo (all)".to_string() } else { format!("{n} photos") };
                        if ui.radio(s.settings.people_min == n, label).clicked() {
                            s.actions.push(Action::SetPeopleMin(n));
                        }
                    }
                    ui.separator();
                    let mut auto = s.settings.auto_faces;
                    if ui.checkbox(&mut auto, "Look for faces in new photos").on_hover_text("After the first scan, photos you add are looked at in the background.").changed() {
                        s.actions.push(Action::SetAutoFaces(auto));
                    }
                    ui.checkbox(&mut s.show_hidden_faces, "Show hidden groups");
                    ui.separator();
                    if ui.button("Forget all faces and names…").clicked() {
                        s.actions.push(Action::AskForgetFaces);
                        ui.close();
                    }
                });
            });
        }
    });
    ui.add_space(2.0);
    if let Some(j) = &s.face_job {
        let (d, t) = (j.done.load(std::sync::atomic::Ordering::Relaxed), j.total.load(std::sync::atomic::Ordering::Relaxed));
        ui.add(egui::ProgressBar::new((d as f32 / t.max(1) as f32).clamp(0.0, 1.0)).text(format!("{d} of {t} photos")));
        if ui.small_button("Stop").clicked() {
            s.actions.push(Action::CancelFaces);
        }
    } else if !ready {
        if let Some(j) = &s.model_job {
            ui.add(egui::ProgressBar::new(j.fraction()).text("Downloading"));
        } else {
            ui.label(RichText::new("Group your photos by who is in them. Two small models (39 MB) run on this computer; nothing is sent anywhere.").small().color(p.muted));
            if ui.button(format!("{}  Download the face models", icons::DOWNLOAD_SIMPLE)).clicked() {
                s.actions.push(Action::GetModels(vec![1, 2]));
            }
        }
    } else if s.face_pending > 0 {
        if ui.button(format!("{}  Look for faces ({} new)", icons::SMILEY, s.face_pending)).on_hover_text("Finds faces in photos not looked at yet and groups them by person. Runs in the background.").clicked() {
            s.actions.push(Action::ScanFaces);
        }
    } else if s.people.is_empty() {
        ui.label(RichText::new("No faces found yet.").small().color(p.muted));
    }

    suggestions_section(ui, s);

    let scope = s.filter.scope.clone();
    let shown: Vec<glint_core::faces::Person> = s
        .people
        .iter()
        .filter(|x| (!x.hidden || s.show_hidden_faces) && is_listed(x, s.settings.people_min))
        .cloned()
        .collect();
    let mut shown = shown;
    order_people(&mut shown, &s.settings.people_sort);
    let others_all: Vec<(i64, String, Option<egui::TextureHandle>)> = shown.iter().take(60).map(|x| (x.id, x.name.clone(), s.avatar(ui.ctx(), x.id))).collect();
    for person in shown {
        if s.rename_person.as_ref().is_some_and(|r| r.0 == person.id) {
            let mut done = None;
            if let Some((_, text)) = &mut s.rename_person {
                let r = ui.add(egui::TextEdit::singleline(text).hint_text("Name").desired_width(ui.available_width() - 4.0));
                // Ask for focus only while still editing: asking again after Enter would cancel the finish.
                let lost = r.lost_focus();
                if !lost {
                    r.request_focus();
                }
                if lost {
                    done = Some(ui.input(|i| i.key_pressed(egui::Key::Enter)).then(|| text.clone()));
                }
            }
            if let Some(d) = done {
                s.rename_person = None;
                if let Some(t) = d {
                    s.actions.push(Action::RenamePerson(person.id, t));
                }
            }
            continue;
        }
        let tex = s.avatar(ui.ctx(), person.id);
        let label = if person.name.is_empty() { "Unnamed".to_string() } else { person.name.clone() };
        let picked = s.people_pick.contains(&person.id);
        let resp = person_row(ui, scope == Scope::Person(person.id), picked, tex.as_ref(), &label, person.photos, person.hidden);
        if resp.clicked() {
            if ui.input(|i| i.modifiers.command || i.modifiers.shift) {
                // Ctrl or Shift+click ticks groups to join. The group already open counts too.
                if s.people_pick.is_empty() {
                    if let Scope::Person(open) = scope {
                        s.people_pick.insert(open);
                    }
                }
                if !s.people_pick.remove(&person.id) {
                    s.people_pick.insert(person.id);
                }
            } else {
                s.people_pick.clear();
                s.actions.push(Action::SetScope(Scope::Person(person.id)));
            }
        }
        resp.context_menu(|ui| {
            if ui.button(format!("{}  Name this person", icons::PENCIL_SIMPLE)).clicked() {
                s.rename_person = Some((person.id, person.name.clone()));
                ui.close();
            }
            if s.people_pick.len() > 1 && s.people_pick.contains(&person.id) && ui.button(format!("{}  Join the {} ticked groups", icons::ARROWS_MERGE, s.people_pick.len())).clicked() {
                s.actions.push(Action::JoinPeople(s.people_pick.iter().copied().collect()));
                ui.close();
            }
            if others_all.len() > 0 {
                ui.menu_button(format!("{}  Same person as…", icons::ARROWS_MERGE), |ui| {
                    ui.label(RichText::new("Join this group with another").small().color(p.muted));
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        for (id, name, tex) in &others_all {
                            if *id == person.id {
                                continue;
                            }
                            let text = if name.is_empty() { "Unnamed".to_string() } else { name.clone() };
                            let btn = match tex {
                                Some(t) => egui::Button::image_and_text(egui::Image::from_texture(egui::load::SizedTexture::new(t.id(), Vec2::splat(28.0))).corner_radius(14), text),
                                None => egui::Button::new(text),
                            };
                            if ui.add(btn).clicked() {
                                s.actions.push(Action::MergePeople(person.id, *id));
                                ui.close();
                            }
                        }
                    });
                });
            }
            ui.label(RichText::new("Tip: Ctrl+click several groups, then right-click to join them").small().color(p.muted));
            if ui.button(format!("{}  {}", if person.hidden { icons::EYE } else { icons::EYE_SLASH }, if person.hidden { "Show again" } else { "Hide this person" })).clicked() {
                s.actions.push(Action::HidePerson(person.id, !person.hidden));
                ui.close();
            }
        });
    }
}

/// Puts people in the order chosen: "name" lists the named A to Z and then the unnamed, anything
/// else lists the most photos first.
/// Whether a group belongs in the list: named people and hidden ones (when those are being shown)
/// always do; unnamed groups need at least `min` photos.
fn is_listed(p: &glint_core::faces::Person, min: u32) -> bool {
    !p.name.is_empty() || p.hidden || p.photos >= min as i64
}

fn order_people(list: &mut [glint_core::faces::Person], how: &str) {
    if how == "name" {
        list.sort_by(|a, b| a.name.is_empty().cmp(&b.name.is_empty()).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())).then(b.photos.cmp(&a.photos)));
    } else {
        list.sort_by(|a, b| b.photos.cmp(&a.photos).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    }
}

/// New faces that might be someone you named: one fold per person, every face ticked, so you only
/// untick the wrong ones and press Add.
fn suggestions_section(ui: &mut Ui, s: &mut Studio) {
    if s.suggestions.is_empty() {
        return;
    }
    let p = kit::palette(ui.ctx());
    let list = s.suggestions.clone();
    let open_first = list.len() == 1;
    ui.add_space(4.0);
    ui.label(RichText::new("MAYBE").size(11.0).strong().color(p.muted));
    for sg in &list {
        let kept = sg.faces.iter().filter(|f| !s.suggest_off.contains(&f.face)).count();
        let title = format!("{} · {} new", sg.name, sg.faces.len());
        egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt(("maybe", sg.person)).default_open(open_first).show(ui, |ui| {
            ui.label(RichText::new("These look like them. Untick any that are not.").small().color(p.muted));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                for f in &sg.faces {
                    let tex = s.face_texture(ui.ctx(), f.face, &f.crop);
                    let on = !s.suggest_off.contains(&f.face);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::click());
                    if let Some(t) = &tex {
                        let img = egui::Image::from_texture(egui::load::SizedTexture::new(t.id(), rect.size())).corner_radius(6);
                        img.tint(if on { Color32::WHITE } else { Color32::from_white_alpha(70) }).paint_at(ui, rect);
                    }
                    let tick = Rect::from_min_size(rect.min + Vec2::splat(3.0), Vec2::splat(16.0));
                    ui.painter().rect_filled(tick, CornerRadius::same(4), if on { p.accent } else { p.window_bg });
                    ui.painter().rect_stroke(tick, CornerRadius::same(4), Stroke::new(1.0, if on { p.accent } else { p.muted }), egui::StrokeKind::Inside);
                    if on {
                        ui.painter().text(tick.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(12.0), p.accent_fg);
                    }
                    if resp.on_hover_text(if on { "Untick: not them" } else { "Tick: it is them" }).clicked() {
                        if on {
                            s.suggest_off.insert(f.face);
                        } else {
                            s.suggest_off.remove(&f.face);
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                let label = if kept == 0 { "Add none".to_string() } else { format!("Add {kept} to {}", sg.name) };
                if ui.button(label).clicked() {
                    s.actions.push(Action::AnswerSuggestions(sg.person));
                }
                if ui.button("None of them").on_hover_text("They go to the groups they fit best.").clicked() {
                    s.actions.push(Action::RejectSuggestions(sg.person));
                }
            });
        });
    }
    ui.add_space(4.0);
    ui.separator();
}

fn person_row(ui: &mut Ui, selected: bool, picked: bool, tex: Option<&egui::TextureHandle>, label: &str, count: i64, dim: bool) -> egui::Response {
    let p = kit::palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, CornerRadius::same(8), p.accent_bg);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), p.hover);
    }
    if picked {
        ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(2.0, p.accent), egui::StrokeKind::Inside);
    }
    let fg = if selected { p.accent_fg } else if dim { p.muted } else { p.fg };
    let face = Rect::from_center_size(rect.left_center() + Vec2::new(20.0, 0.0), Vec2::splat(26.0));
    match tex {
        Some(t) => egui::Image::from_texture(egui::load::SizedTexture::new(t.id(), face.size())).corner_radius(13).paint_at(ui, face),
        None => {
            ui.painter().circle_filled(face.center(), 13.0, p.card_bg);
        }
    }
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(14.0), fg);
    let clip = Rect::from_min_max(rect.min, Pos2::new(rect.right() - 44.0, rect.max.y));
    ui.painter().with_clip_rect(clip).galley(Pos2::new(rect.left() + 42.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    ui.painter().text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, count.to_string(), FontId::proportional(12.0), if selected { p.accent_fg } else { p.muted });
    resp
}

// ---- filter bar --------------------------------------------------------------------------------

pub fn show_filter_bar(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    let mut changed = false;
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for n in 1..=5u8 {
            let on = s.filter.min_rating >= n;
            let (fam, c) = if on { (widgets::fill_family(), GOLD) } else { (egui::FontFamily::Proportional, kit::mix(p.fg, p.window_bg, 0.5)) };
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, icons::STAR, FontId::new(17.0, fam), c);
            if resp.on_hover_text(format!("Show {n} star{} and up", if n == 1 { "" } else { "s" })).clicked() {
                s.filter.min_rating = if s.filter.min_rating == n { 0 } else { n };
                changed = true;
            }
        }
        ui.add_space(8.0);
        let picked = s.filter.picked_only;
        if toggle(ui, icons::FLAG, "Picked photos only", picked).clicked() {
            s.filter.picked_only = !picked;
            s.filter.rejected_only = false;
            changed = true;
        }
        let rej = s.filter.rejected_only;
        if toggle(ui, icons::PROHIBIT, "Rejected photos", rej).clicked() {
            s.filter.rejected_only = !rej;
            s.filter.picked_only = false;
            changed = true;
        }
        ui.add_space(8.0);
        for (i, (name, c)) in LABELS.iter().enumerate() {
            let n = i as u8 + 1;
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
            ui.painter().circle_filled(rect.center(), 7.0, *c);
            if s.filter.label == Some(n) {
                ui.painter().circle_stroke(rect.center(), 10.0, Stroke::new(2.0, p.fg));
            }
            if resp.on_hover_text(format!("{name} label")).clicked() {
                s.filter.label = if s.filter.label == Some(n) { None } else { Some(n) };
                changed = true;
            }
        }
        if filtering(s) && kit::icon_button_sized(ui, icons::X, "Clear filters", 15.0, true, None).clicked() {
            s.filter.min_rating = 0;
            s.filter.picked_only = false;
            s.filter.rejected_only = false;
            s.filter.label = None;
            s.filter.text.clear();
            changed = true;
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let resp = kit::icon_button(ui, icons::ARROWS_DOWN_UP, "Sort");
            if kit::icon_button(ui, icons::MAP_PIN_AREA, "Show the photos on a map (M)").clicked() {
                s.actions.push(Action::OpenMap);
            }
            egui::Popup::menu(&resp).show(|ui| {
                for (sort, label) in [(Sort::Newest, "Newest first"), (Sort::Oldest, "Oldest first"), (Sort::Name, "Name"), (Sort::Rating, "Rating")] {
                    if ui.selectable_label(s.filter.sort == sort, label).clicked() {
                        s.set_sort(sort);
                        ui.close();
                    }
                }
            });
            ui.label(RichText::new(widgets::plural(s.photos.len(), "photo", "photos")).small().color(p.muted));
        });
    });
    if changed {
        s.refresh();
    }
}

fn filtering(s: &Studio) -> bool {
    s.filter.min_rating > 0 || s.filter.picked_only || s.filter.rejected_only || s.filter.label.is_some() || !s.filter.text.is_empty()
}

fn toggle(ui: &mut Ui, icon: &str, tip: &str, on: bool) -> egui::Response {
    let p = kit::palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    if on {
        ui.painter().rect_filled(rect, CornerRadius::same(8), p.accent_bg);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), p.hover);
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(17.0), if on { p.accent_fg } else { p.fg });
    resp.on_hover_text(tip)
}

// ---- grid --------------------------------------------------------------------------------------

enum Row {
    Heading(String),
    Cells(usize, usize),
}

fn month_key(p: &Photo) -> i64 {
    if p.taken <= 0 {
        return -1;
    }
    let (y, m, _) = glint_core::meta::civil_from_secs(p.taken);
    y * 12 + m as i64
}

fn build_rows(photos: &[Photo], cols: usize, grouped: bool) -> Vec<(Row, f32)> {
    let mut rows = Vec::new();
    let mut i = 0;
    while i < photos.len() {
        let mut end = (i + cols).min(photos.len());
        if grouped {
            let key = month_key(&photos[i]);
            if i == 0 || month_key(&photos[i - 1]) != key {
                rows.push((Row::Heading(widgets::month_heading(photos[i].taken)), HEADER_H));
            }
            // A row never crosses into the next month.
            if let Some(off) = photos[i..end].iter().position(|p| month_key(p) != key) {
                end = i + off;
            }
        }
        rows.push((Row::Cells(i, end), 0.0));
        i = end;
    }
    rows
}

pub fn show_grid(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    if s.photos.is_empty() {
        empty(ui, s);
        return;
    }
    let width = ui.available_width() - 14.0;
    let target = s.settings.thumb.clamp(96.0, 360.0);
    let cols = (((width + GAP) / (target + GAP)).floor() as usize).max(1);
    let cell = ((width - GAP * (cols as f32 - 1.0)) / cols as f32).floor();
    s.cols = cols;
    let grouped = matches!(s.filter.sort, Sort::Newest | Sort::Oldest);
    let rows = build_rows(&s.photos, cols, grouped);
    let mut offsets = Vec::with_capacity(rows.len());
    let mut y = 0.0;
    for (_, h) in &rows {
        offsets.push(y);
        y += if *h > 0.0 { *h } else { cell + GAP };
    }
    let total_h = y + 12.0;

    // Where to scroll to (a photo's row).
    let mut want_rect: Option<(f32, f32)> = None;
    if let Some(id) = s.scroll_to.take()
        && let Some(idx) = s.index_of(id)
        && let Some(r) = rows.iter().position(|(r, _)| matches!(r, Row::Cells(a, b) if (*a..*b).contains(&idx)))
    {
        want_rect = Some((offsets[r], cell));
    }

    let mut visible: HashSet<i64> = HashSet::new();
    let mods = ui.input(|i| i.modifiers);
    let area = egui::ScrollArea::vertical().auto_shrink([false, false]).scroll_source(egui::containers::scroll_area::ScrollSource::ALL);
    area.show_viewport(ui, |ui, viewport| {
        let (full, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), total_h), Sense::hover());
        let top = full.min;
        if let Some((y, h)) = want_rect {
            ui.scroll_to_rect(Rect::from_min_size(Pos2::new(full.left(), top.y + y), Vec2::new(10.0, h)), None);
        }
        let from = offsets.partition_point(|o| *o < viewport.min.y - cell - GAP).saturating_sub(1);
        for (ri, (row, h)) in rows.iter().enumerate().skip(from) {
            let ry = offsets[ri];
            if ry > viewport.max.y {
                break;
            }
            match row {
                Row::Heading(text) => {
                    let pos = Pos2::new(full.left() + 4.0, top.y + ry + HEADER_H - 10.0);
                    ui.painter().text(pos, Align2::LEFT_BOTTOM, text, FontId::new(18.0, kit::display_family()), p.fg);
                    let _ = h;
                }
                Row::Cells(a, b) => {
                    for (k, idx) in (*a..*b).enumerate() {
                        let rect = Rect::from_min_size(Pos2::new(full.left() + k as f32 * (cell + GAP), top.y + ry), Vec2::splat(cell));
                        let photo = s.photos[idx].clone();
                        visible.insert(photo.id);
                        cell_ui(ui, s, &photo, rect, mods);
                    }
                }
            }
        }
    });
    s.loader.tidy(&visible, &HashSet::new());
}

fn cell_ui(ui: &mut Ui, s: &mut Studio, photo: &Photo, rect: Rect, mods: egui::Modifiers) {
    let p = kit::palette(ui.ctx());
    let selected = s.selected.contains(&photo.id);
    let resp = ui.interact(rect, ui.scope_id().with(("cell", photo.id)), Sense::click());
    let painter = ui.painter();
    let bg = if selected { kit::mix(p.card_bg, p.accent_bg, 0.35) } else { p.card_bg };
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    let inner = rect.shrink(5.0);
    let (w, h) = photo.shown_size();
    let aspect = if w > 0 && h > 0 { w as f32 / h as f32 } else { 1.5 };
    let gone = s.missing.contains(&photo.id);
    let tint = if photo.flag < 0 || gone { Color32::from_white_alpha(if gone { 70 } else { 90 }) } else { Color32::WHITE };
    match s.loader.thumb(photo) {
        Some(Some(tex)) => {
            let ta = tex.resolution()[0] as f32 / tex.resolution()[1].max(1) as f32;
            let size = if ta >= 1.0 { Vec2::new(inner.width(), inner.width() / ta) } else { Vec2::new(inner.height() * ta, inner.height()) };
            let size = Vec2::new(size.x.min(inner.width()), size.y.min(inner.height()));
            let r = Rect::from_center_size(inner.center(), size);
            painter.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
        }
        Some(None) => {
            painter.text(inner.center(), Align2::CENTER_CENTER, icons::IMAGE_BROKEN, FontId::proportional(28.0), p.muted);
        }
        None => {
            let size = if aspect >= 1.0 { Vec2::new(inner.width(), inner.width() / aspect) } else { Vec2::new(inner.height() * aspect, inner.height()) };
            painter.rect_filled(Rect::from_center_size(inner.center(), size), CornerRadius::same(4), kit::mix(p.card_bg, p.fg, 0.06));
        }
    }
    if selected {
        painter.rect_stroke(rect, CornerRadius::same(8), Stroke::new(2.5, p.accent), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        painter.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.5, p.muted), egui::StrokeKind::Inside);
    }
    // Small marks over the picture.
    if photo.rating > 0 || resp.hovered() {
        let scrim = Rect::from_min_max(Pos2::new(rect.left() + 4.0, rect.bottom() - 24.0), Pos2::new(rect.right() - 4.0, rect.bottom() - 4.0));
        painter.rect_filled(scrim, CornerRadius::same(6), Color32::from_black_alpha(120));
        widgets::paint_stars(ui, Pos2::new(scrim.left() + 6.0, scrim.center().y), photo.rating, 11.0, GOLD, Color32::from_white_alpha(110));
    }
    let painter = ui.painter();
    if photo.flag > 0 {
        painter.text(Pos2::new(rect.left() + 8.0, rect.top() + 8.0), Align2::LEFT_TOP, icons::FLAG, FontId::new(15.0, widgets::fill_family()), GOLD);
    } else if photo.flag < 0 {
        painter.text(Pos2::new(rect.left() + 8.0, rect.top() + 8.0), Align2::LEFT_TOP, icons::PROHIBIT, FontId::proportional(15.0), Color32::from_rgb(0xD9, 0x5A, 0x52));
    }
    if let Some(c) = widgets::label_color(photo.label) {
        painter.circle_filled(Pos2::new(rect.right() - 13.0, rect.top() + 13.0), 5.5, c);
        painter.circle_stroke(Pos2::new(rect.right() - 13.0, rect.top() + 13.0), 5.5, Stroke::new(1.0, Color32::from_black_alpha(100)));
    }
    if photo.edit.is_some() {
        painter.text(Pos2::new(rect.right() - 34.0, rect.top() + 13.0), Align2::CENTER_CENTER, icons::SLIDERS_HORIZONTAL, FontId::proportional(14.0), p.accent);
    }
    if gone {
        let r = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 26.0), Vec2::new(78.0, 20.0));
        painter.rect_filled(r, CornerRadius::same(6), Color32::from_rgb(0xB0, 0x46, 0x3E));
        painter.text(r.center(), Align2::CENTER_CENTER, format!("{}  Missing", icons::WARNING), FontId::proportional(11.0), Color32::WHITE);
    }
    let mut toggle: Option<i64> = None;
    if let Some(top) = photo.stack {
        let is_top = top == photo.id;
        let open = s.open_stacks.contains(&top);
        let label = if is_top { format!("{}  {}", icons::STACK_SIMPLE, s.stack_sizes.get(&top).copied().unwrap_or(0)) } else { icons::STACK_SIMPLE.to_string() };
        let w = if is_top { 40.0 } else { 22.0 };
        let r = Rect::from_min_size(Pos2::new(rect.left() + 6.0, rect.bottom() - 46.0), Vec2::new(w, 16.0));
        let br = ui.interact(r, ui.scope_id().with(("stack", photo.id)), Sense::click());
        let fill = if open { p.accent } else { Color32::from_black_alpha(140) };
        let painter = ui.painter();
        painter.rect_filled(r, CornerRadius::same(5), fill);
        painter.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(11.0), if open { p.accent_fg } else { Color32::WHITE });
        br.clone().on_hover_text(if open { "Close this stack" } else { "Open this stack" });
        if br.clicked() {
            toggle = Some(top);
        }
    }
    let painter = ui.painter();
    if photo.copy_of.is_some() {
        let x = if photo.stack.is_some() { if photo.stack == Some(photo.id) { 50.0 } else { 34.0 } } else { 6.0 };
        let r = Rect::from_min_size(Pos2::new(rect.left() + x, rect.bottom() - 46.0), Vec2::new(22.0, 16.0));
        painter.rect_filled(r, CornerRadius::same(5), Color32::from_black_alpha(140));
        painter.text(r.center(), Align2::CENTER_CENTER, icons::COPY_SIMPLE, FontId::proportional(11.0), Color32::WHITE);
    }
    if photo.raw {
        let r = Rect::from_min_size(Pos2::new(rect.right() - 38.0, rect.bottom() - 46.0), Vec2::new(32.0, 16.0));
        painter.rect_filled(r, CornerRadius::same(5), Color32::from_black_alpha(140));
        painter.text(r.center(), Align2::CENTER_CENTER, "RAW", FontId::proportional(10.0), Color32::WHITE);
    }

    if let Some(top) = toggle {
        s.actions.push(Action::ToggleStack(top));
    } else if resp.clicked() {
        s.click_select(photo.id, mods);
    }
    if resp.secondary_clicked() && !s.selected.contains(&photo.id) {
        s.select_only(photo.id);
    }
    if resp.double_clicked() {
        s.actions.push(Action::Open(photo.id));
    }
    resp.context_menu(|ui| context_menu(ui, s, photo));
}

fn context_menu(ui: &mut Ui, s: &mut Studio, photo: &Photo) {
    let n = s.targets().len();
    if ui.button(format!("{}  Open", icons::ARROWS_OUT_SIMPLE)).clicked() {
        s.actions.push(Action::Open(photo.id));
        ui.close();
    }
    if ui.button(format!("{}  Edit", icons::SLIDERS_HORIZONTAL)).clicked() {
        s.actions.push(Action::Develop(photo.id));
        ui.close();
    }
    if ui.button(format!("{}  Export…", icons::EXPORT)).clicked() {
        s.actions.push(Action::OpenExport);
        ui.close();
    }
    if ui.button(format!("{}  Copy settings", icons::COPY)).clicked() {
        s.actions.push(Action::CopyEdit);
        ui.close();
    }
    if s.clip.is_some() && ui.button(format!("{}  Paste settings", icons::CLIPBOARD_TEXT)).clicked() {
        s.actions.push(Action::PasteEdit);
        ui.close();
    }
    if s.clip.is_some() && ui.button(format!("{}  Paste settings…", icons::CLIPBOARD_TEXT)).on_hover_text("Choose which settings to paste").clicked() {
        s.actions.push(Action::OpenPaste);
        ui.close();
    }
    if n > 1 && ui.button(format!("{}  Compare", icons::COLUMNS)).on_hover_text("Look at two to four selected photos side by side (C)").clicked() {
        s.actions.push(Action::OpenCompare);
        ui.close();
    }
    if n > 1 && ui.button(format!("{}  Survey", icons::SQUARES_FOUR)).on_hover_text("See all the selected photos at once, up to 24 (N)").clicked() {
        s.actions.push(Action::OpenSurvey);
        ui.close();
    }
    if n > 1 && ui.button(format!("{}  Stack photos", icons::STACK_SIMPLE)).on_hover_text("Group the selected photos under the first (Ctrl+G)").clicked() {
        s.actions.push(Action::StackSelected);
        ui.close();
    }
    if let Some(top) = photo.stack {
        let open = s.open_stacks.contains(&top);
        if ui.button(format!("{}  {} stack", icons::STACK_SIMPLE, if open { "Close" } else { "Open" })).clicked() {
            s.actions.push(Action::ToggleStack(top));
            ui.close();
        }
        if top != photo.id && ui.button(format!("{}  Make top of stack", icons::STACK_SIMPLE)).on_hover_text("Show this photo when the stack is closed").clicked() {
            s.actions.push(Action::MakeStackTop(photo.id));
            ui.close();
        }
        if ui.button(format!("{}  Unstack", icons::STACK_SIMPLE)).on_hover_text("Ungroup the whole stack (Ctrl+Shift+G)").clicked() {
            s.actions.push(Action::Unstack);
            ui.close();
        }
    }
    if ui.button(format!("{}  Stack bursts", icons::STACK_SIMPLE)).on_hover_text("Group shots taken within 2 seconds of each other. Uses the selection, or everything shown when fewer than two are selected").clicked() {
        s.actions.push(Action::AutoStack);
        ui.close();
    }
    if s.missing.contains(&photo.id) && ui.button(format!("{}  Locate…", icons::MAGNIFYING_GLASS)).on_hover_text("Point this photo at its file in the new place. Other missing photos from the same folder are found too").clicked() {
        s.actions.push(Action::Locate(photo.id));
        ui.close();
    }
    if ui.button(format!("{}  Make virtual copy", icons::COPY_SIMPLE)).on_hover_text("Another version of the same file with its own settings (Ctrl+')").clicked() {
        s.actions.push(Action::MakeCopy);
        ui.close();
    }
    if n > 1 && ui.button(format!("{}  Sync settings…", icons::ARROWS_CLOCKWISE)).on_hover_text("Put this photo's settings on the other selected photos (Ctrl+Shift+S)").clicked() {
        s.actions.push(Action::OpenSync);
        ui.close();
    }
    if photo.edit.is_some() && ui.button(format!("{}  Reset edits", icons::ARROW_U_UP_LEFT)).clicked() {
        s.actions.push(Action::ResetEdits);
        ui.close();
    }
    ui.menu_button(format!("{}  Add to album", icons::STACK), |ui| {
        for (id, name, _) in s.albums.clone() {
            if ui.button(&name).clicked() {
                s.actions.push(Action::AddToAlbum(id));
                ui.close();
            }
        }
        if !s.albums.is_empty() {
            ui.separator();
        }
        if ui.button(format!("{}  New album…", icons::PLUS)).clicked() {
            s.new_album = Some(String::new());
            ui.close();
        }
    });
    if let Scope::Album(a) = s.filter.scope
        && ui.button(format!("{}  Remove from this album", icons::MINUS_CIRCLE)).clicked()
    {
        s.actions.push(Action::RemoveFromAlbum(a));
        ui.close();
    }
    ui.menu_button(format!("{}  Rating", icons::STAR), |ui| {
        for r in 0..=5u8 {
            let text = if r == 0 { "No stars".to_string() } else { "★".repeat(r as usize) };
            if ui.button(text).clicked() {
                s.actions.push(Action::Rate(r));
                ui.close();
            }
        }
    });
    if ui.button(format!("{}  Show in folder", icons::FOLDER_OPEN)).clicked() {
        s.actions.push(Action::Reveal(photo.id));
        ui.close();
    }
    ui.separator();
    if ui.button(format!("{}  Remove {} from Glint…", icons::TRASH, widgets::plural(n, "photo", "photos"))).clicked() {
        s.actions.push(Action::AskRemove);
        ui.close();
    }
}

fn empty(ui: &mut Ui, s: &mut Studio) {
    let p = kit::palette(ui.ctx());
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.28).max(30.0));
        if s.total == 0 {
            ui.label(RichText::new(icons::IMAGES).size(54.0).color(p.accent));
            ui.add_space(6.0);
            ui.label(kit::display("Bring in your photos", 26.0));
            ui.add_space(4.0);
            ui.label(RichText::new("Choose a folder, or drop one here. Glint reads your photos but never changes the originals.").color(p.muted));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() / 2.0 - 120.0).max(0.0));
                if kit::suggested_button(ui, &format!("{}  Import a folder", icons::FOLDER_PLUS)).clicked() {
                    s.actions.push(Action::PickFolder);
                }
                if ui.button(format!("{}  Pick photos", icons::IMAGE)).clicked() {
                    s.actions.push(Action::PickFiles);
                }
            });
        } else {
            ui.label(RichText::new(icons::FUNNEL).size(40.0).color(p.muted));
            ui.add_space(4.0);
            ui.label(kit::display("Nothing here", 22.0));
            ui.label(RichText::new("No photos match. Try clearing the filters or the search.").color(p.muted));
        }
    });
}

#[cfg(test)]
mod people_tests {
    use super::*;

    #[test]
    fn small_unnamed_groups_can_be_left_out_but_named_ones_stay() {
        let p = |name: &str, photos| glint_core::faces::Person { id: 1, name: name.into(), hidden: false, photos, avatar: Vec::new() };
        assert!(is_listed(&p("", 1), 1) && !is_listed(&p("", 1), 2));
        assert!(is_listed(&p("", 5), 5) && !is_listed(&p("", 4), 5));
        assert!(is_listed(&p("Sam", 1), 50), "someone you named is never filtered out");
    }

    #[test]
    fn people_can_be_listed_by_photos_or_by_name() {
        let p = |id, name: &str, photos| glint_core::faces::Person { id, name: name.into(), hidden: false, photos, avatar: Vec::new() };
        let mut list = vec![p(1, "", 9), p(2, "bea", 3), p(3, "Al", 5), p(4, "", 20)];
        order_people(&mut list, "photos");
        assert_eq!(list.iter().map(|x| x.id).collect::<Vec<_>>(), vec![4, 1, 3, 2]);
        order_people(&mut list, "name");
        assert_eq!(list.iter().map(|x| x.id).collect::<Vec<_>>(), vec![3, 2, 4, 1], "named A to Z, then unnamed by size");
    }

    use glint_core::settings::Paths;
    use std::sync::atomic::AtomicBool;

    /// Needs GLINT_FACE_DIR (the two face models) and GLINT_FACE_PHOTOS (a folder of photos with
    /// people in them); otherwise it does nothing.
    #[test]
    fn faces_are_found_grouped_named_and_shown_in_the_sidebar() {
        let (Some(models), Some(photos)) = (std::env::var_os("GLINT_FACE_DIR"), std::env::var_os("GLINT_FACE_PHOTOS")) else { return };
        let root = std::env::temp_dir().join(format!("glint-test-{}-people", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        let mut n = 0;
        for e in std::fs::read_dir(&photos).unwrap().flatten().take(60) {
            if e.path().extension().is_some_and(|x| x == "jpg") {
                std::fs::copy(e.path(), root.join("photos").join(e.file_name())).unwrap();
                n += 1;
            }
        }
        assert!(n > 10);
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        std::fs::create_dir_all(paths.data.join("models")).unwrap();
        for f in ["face_detection_yunet_2023mar.onnx", "face_recognition_sface_2021dec.onnx"] {
            std::fs::copy(std::path::Path::new(&models).join(f), paths.data.join("models").join(f)).unwrap();
        }
        let ctx = egui::Context::default();
        sedge_kit::install_fonts(&ctx);
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let mut s = Studio::with_paths(&ctx, paths);
        assert!(glint_core::faces::ready() && s.face_pending as usize == s.photos.len());
        s.apply_action(&ctx, Action::ScanFaces);
        for _ in 0..600 {
            s.poll_faces();
            if s.face_job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(s.face_job.is_none(), "the scan finished");
        assert_eq!(s.face_pending, 0);
        let shown: Vec<_> = s.people.iter().filter(|p| p.photos > 1).collect();
        assert!(!s.people.is_empty() && !shown.is_empty(), "people found: {}", s.people.len());
        let biggest = shown.iter().max_by_key(|p| p.photos).map(|p| p.id).unwrap();

        // Name them, look at their photos, take one photo out, hide, merge.
        s.apply_action(&ctx, Action::RenamePerson(biggest, "Alex".into()));
        s.apply_action(&ctx, Action::SetScope(Scope::Person(biggest)));
        let count = s.photos.len();
        assert!(count > 1);
        let out = s.photos[0].id;
        s.apply_action(&ctx, Action::NotThisPerson(out, biggest));
        assert_eq!(s.photos.len(), count - 1);
        s.apply_action(&ctx, Action::SetScope(Scope::All));

        // Join the named group with two unnamed ones (an older and a younger look, say): one group
        // is left, keeping the name.
        let extra: Vec<i64> = s.people.iter().filter(|p| p.id != biggest).take(2).map(|p| p.id).collect();
        let before = s.people.len();
        s.apply_action(&ctx, Action::JoinPeople([vec![biggest], extra].concat()));
        assert_eq!(s.people.len(), before - 2);
        assert!(s.people.iter().any(|p| p.id == biggest && p.name == "Alex"), "the named group is the one kept");

        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 800.0))), ..Default::default() };
        let mut r = crate::snapshot::Raster::default();
        let mut last = None;
        for _ in 0..3 {
            let mut out = ctx.run_ui(raw.clone(), |ui| show_sidebar(ui, &mut s));
            r.take_textures(&mut out.textures_delta);
            last = Some(out);
        }
        if let Some(dir) = std::env::var_os("GLINT_SNAPSHOT_DIR") {
            r.draw(&ctx, last.as_ref().unwrap(), (300, 800)).save(std::path::Path::new(&dir).join("people.png")).unwrap();
        }
        assert!(s.avatars.contains_key(&biggest), "the face picture was made into a texture");
        s.apply_action(&ctx, Action::ForgetFaces);
        assert!(s.people.is_empty() && s.face_pending > 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn typing_a_name_and_pressing_enter_names_the_person() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-rename", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        for n in 0..3 {
            image::RgbImage::from_fn(60, 40, |x, y| image::Rgb([x as u8, y as u8, 80 + n])).save(root.join(format!("photos/p{n}.png"))).unwrap();
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        sedge_kit::install_fonts(&ctx);
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let mut s = Studio::with_paths(&ctx, paths);
        // A group of two photos, with a face picture.
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpg).encode_image(&image::RgbImage::from_pixel(8, 8, image::Rgb([200, 150, 120]))).unwrap();
        let person = s.catalog.new_person().unwrap();
        let ids: Vec<i64> = s.photos.iter().map(|p| p.id).collect();
        for id in &ids[..2] {
            s.catalog.add_faces(*id, &[glint_core::faces::NewFace { x: 0.1, y: 0.1, w: 0.3, h: 0.3, score: 0.9, emb: vec![0.1; 128], crop: jpg.clone() }], &[Some(person)]);
        }
        s.refresh();
        assert_eq!(s.people.len(), 1);
        s.rename_person = Some((person, String::new()));
        let size = Vec2::new(300.0, 800.0);
        let run = |s: &mut Studio, events: Vec<egui::Event>| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| show_sidebar(ui, s));
            out.textures_delta.clear();
        };
        for _ in 0..3 {
            run(&mut s, vec![]);
        }
        run(&mut s, vec![egui::Event::Text("Alex".into())]);
        let key = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: Some(egui::Key::Enter), pressed, repeat: false, modifiers: Default::default() };
        run(&mut s, vec![key(true)]);
        run(&mut s, vec![key(false)]);
        let named = s.actions.iter().any(|a| matches!(a, Action::RenamePerson(id, t) if *id == person && t == "Alex"));
        assert!(named, "Enter turns what was typed into the name; actions: {}", s.actions.len());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn suggested_faces_are_shown_ticked_and_only_the_ticked_join_the_named_person() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-maybe", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        for n in 0..4 {
            image::RgbImage::from_fn(60, 40, |x, y| image::Rgb([x as u8, y as u8, 80 + n])).save(root.join(format!("photos/p{n}.png"))).unwrap();
        }
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        sedge_kit::install_fonts(&ctx);
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let mut s = Studio::with_paths(&ctx, paths);
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpg).encode_image(&image::RgbImage::from_pixel(8, 8, image::Rgb([200, 150, 120]))).unwrap();
        let ids: Vec<i64> = s.photos.iter().map(|p| p.id).collect();
        let alex = s.catalog.new_person().unwrap();
        s.catalog.rename_person(alex, "Alex");
        let face = |v: f32| glint_core::faces::NewFace { x: 0.1, y: 0.1, w: 0.3, h: 0.3, score: 0.9, emb: vec![v; 128], crop: jpg.clone() };
        s.catalog.add_faces(ids[0], &[face(0.1)], &[Some(alex)]);
        for id in &ids[1..] {
            s.catalog.add_faces_with(*id, &[face(0.1)], &[None], &[Some(alex)]);
        }
        s.refresh();
        assert_eq!(s.suggestions.len(), 1);
        assert_eq!(s.suggestions[0].faces.len(), 3);
        assert!(s.suggest_off.is_empty(), "every face starts ticked");
        let size = Vec2::new(300.0, 900.0);
        let run = |s: &mut Studio| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| show_sidebar(ui, s));
            out.textures_delta.clear();
        };
        for _ in 0..3 {
            run(&mut s);
        }
        assert_eq!(s.face_tex.len(), 3, "the face pictures were drawn");
        let off = s.suggestions[0].faces[2].face;
        s.suggest_off.insert(off);
        s.apply_action(&ctx, Action::AnswerSuggestions(alex));
        assert!(s.suggestions.is_empty());
        let alex_photos = s.catalog.people().iter().find(|p| p.id == alex).unwrap().photos;
        assert_eq!(alex_photos, 3, "the original and the two ticked faces; the unticked one went elsewhere");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn picking_a_camera_for_a_raw_photo_is_remembered_and_can_go_back_to_automatic() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-cam", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        image::RgbImage::from_pixel(60, 40, image::Rgb([90, 80, 70])).save(root.join("photos/p.png")).unwrap();
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        let mut s = Studio::with_paths(&ctx, paths);
        let id = s.photos[0].id;
        s.dev = Some(crate::dev::Dev::open(&ctx, &s.photos[0].clone()));
        let label = glint_core::camera::label(glint_core::camera::cameras().next().unwrap());
        s.apply_action(&ctx, Action::SetCameraProfile(Some((label.clone(), None))));
        assert_eq!(s.photo(id).unwrap().profile.as_deref(), Some(label.as_str()));
        assert_eq!(s.dev.as_ref().unwrap().profile.as_deref(), Some(label.as_str()), "the editor reopened with it");
        // A camera made from a DNG file keeps its own colors with the photo.
        let colors = glint_core::camera::cameras().next().unwrap().colors();
        let json = serde_json::to_string(&colors).unwrap();
        s.catalog.save_custom_camera("Custom: Tiny T1", &json);
        s.apply_action(&ctx, Action::SetCameraProfile(Some(("Custom: Tiny T1".into(), Some(json.clone())))));
        assert_eq!(s.photo(id).unwrap().profile.as_deref(), Some("Custom: Tiny T1"));
        assert_eq!(glint_core::camera::resolve(s.photo(id).unwrap().profile.as_deref(), s.photo(id).unwrap().profile_colors.as_deref()), Some(colors));
        assert_eq!(s.custom_cameras.len(), 1, "it is listed for other photos");
        s.apply_action(&ctx, Action::ForgetCustomCamera("Custom: Tiny T1".into()));
        assert!(s.custom_cameras.is_empty());
        s.apply_action(&ctx, Action::SetCameraProfile(None));
        assert_eq!(s.photo(id).unwrap().profile, None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
