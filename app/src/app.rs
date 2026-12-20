//! The eframe app: theme, drag-and-drop, keyboard shortcuts and the screen layout.

use std::path::PathBuf;

use egui::{Key, KeyboardShortcut, Margin, Modifiers, Stroke, Ui};
use sedge_kit::{self as kit};

use crate::state::{Action, Studio};
use crate::{chrome, develop_ui, info, library, viewer};

pub const APP_ID: &str = "io.github.webhookstudios.Glint";

pub struct GlintApp {
    studio: Studio,
    focus_search: bool,
}

impl GlintApp {
    pub fn new(cc: &eframe::CreationContext<'_>, import: Vec<PathBuf>) -> Self {
        let mut fonts = kit::font_definitions();
        egui_phosphor::add_font_bytes_as_family(&mut fonts, "phosphor-fill", egui_phosphor::Variant::Fill.font_bytes());
        cc.egui_ctx.set_fonts(fonts);
        let mut studio = Studio::new(&cc.egui_ctx);
        for p in import {
            studio.actions.push(Action::Import(p));
        }
        Self { studio, focus_search: false }
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let system_dark = ctx.system_theme().map(|t| t == egui::Theme::Dark).unwrap_or(true);
        let s = &self.studio.settings;
        let look = (s.theme.clone(), s.scheme.clone(), s.accent.clone(), system_dark);
        if look != self.studio.look {
            kit::apply(ctx, &kit::Palette::resolve(&look.0, &look.1, &look.2, look.3));
            self.studio.look = look;
        }
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let s = &mut self.studio;
        let cmd = Modifiers::COMMAND;
        let mut acts = Vec::new();
        ctx.input_mut(|i| {
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::I)) {
                acts.push(Action::PickFolder);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::J)) {
                s.settings.assistant_open = !s.settings.assistant_open;
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::F)) {
                self.focus_search = true;
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Q)) {
                acts.push(Action::Quit);
            }
            if typing {
                return;
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::C)) {
                acts.push(Action::CopyEdit);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::ALT, Key::V)) {
                acts.push(Action::OpenPaste);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::ALT | Modifiers::SHIFT, Key::Z)) {
                acts.push(Action::RedoBatch);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::ALT, Key::Z)) {
                acts.push(Action::UndoBatch);
            }
            if s.dev.is_none() {
                if i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::Z)) || i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Y)) {
                    acts.push(Action::RedoBatch);
                } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Z)) {
                    acts.push(Action::UndoBatch);
                }
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::G)) {
                acts.push(Action::Unstack);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::G)) {
                acts.push(Action::StackSelected);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Quote)) {
                acts.push(Action::MakeCopy);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::S)) {
                acts.push(Action::OpenSync);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::E)) {
                acts.push(Action::OpenExport);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::V)) {
                acts.push(Action::PasteEdit);
            }
            if let Some(d) = s.dev.as_mut() {
                if i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::SHIFT, Key::Z)) || i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Y)) {
                    d.redo();
                } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Z)) {
                    d.undo();
                }
                if i.key_pressed(Key::Y) && !i.modifiers.any() {
                    d.proof = if d.proof.is_some() { None } else { Some(glint_core::proof::Target::from_id(&s.settings.proof).unwrap_or(glint_core::proof::Target::Srgb)) };
                }
                if i.key_pressed(Key::J) && !i.modifiers.any() {
                    d.clip = !d.clip;
                }
                if i.key_pressed(Key::Z) && !i.modifiers.any() {
                    d.zoom_toggle = true;
                }
                if i.key_pressed(Key::Backslash) {
                    d.compare = if d.compare == crate::dev::Compare::Off { crate::dev::Compare::Before } else { crate::dev::Compare::Off };
                }
                if i.key_pressed(Key::C) && !i.modifiers.command {
                    d.crop_mode = !d.crop_mode;
                    if d.crop_mode {
                        d.local_mode = false;
                    }
                }
                if i.key_pressed(Key::M) && !i.modifiers.command {
                    d.local_mode = !d.local_mode;
                    if d.local_mode {
                        d.crop_mode = false;
                    }
                }
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::A)) {
                acts.push(Action::SelectAll);
            }
            if i.modifiers.command || i.modifiers.alt {
                return;
            }
            for (k, r) in [(Key::Num0, 0), (Key::Num1, 1), (Key::Num2, 2), (Key::Num3, 3), (Key::Num4, 4), (Key::Num5, 5)] {
                if i.key_pressed(k) {
                    acts.push(Action::Rate(r));
                }
            }
            for (k, l) in [(Key::Num6, 1), (Key::Num7, 2), (Key::Num8, 3), (Key::Num9, 4)] {
                if i.key_pressed(k) {
                    acts.push(Action::Label(l));
                }
            }
            if i.key_pressed(Key::C) && s.dev.is_none() && s.viewer.is_none() && s.compare.is_none() {
                acts.push(Action::OpenCompare);
            }
            if i.key_pressed(Key::M) && s.dev.is_none() && s.viewer.is_none() && s.compare.is_none() {
                acts.push(if s.map.is_some() { Action::CloseMap } else { Action::OpenMap });
            }
            if i.key_pressed(Key::N) && s.dev.is_none() && s.viewer.is_none() && s.compare.is_none() {
                acts.push(Action::OpenSurvey);
            }
            if i.key_pressed(Key::D) && s.dev.is_none() && s.compare.is_none() {
                if let Some(id) = s.viewer.or(s.active) {
                    acts.push(Action::Develop(id));
                }
            }
            if i.key_pressed(Key::P) {
                acts.push(Action::Flag(1));
            }
            if i.key_pressed(Key::X) {
                acts.push(Action::Flag(-1));
            }
            if i.key_pressed(Key::U) {
                acts.push(Action::Flag(0));
            }
            if i.key_pressed(Key::I) {
                s.settings.show_info = !s.settings.show_info;
            }
            if i.key_pressed(Key::Delete) {
                acts.push(Action::AskRemove);
            }
            if s.compare.is_some() || s.map.is_some() {
                // Arrow keys and Enter belong to the grid and the single view, not here.
            } else if s.viewer.is_some() {
                if i.key_pressed(Key::ArrowLeft) {
                    acts.push(Action::Step(-1));
                }
                if i.key_pressed(Key::ArrowRight) {
                    acts.push(Action::Step(1));
                }
                if i.key_pressed(Key::Home) {
                    acts.push(Action::Step(-1_000_000));
                }
                if i.key_pressed(Key::End) {
                    acts.push(Action::Step(1_000_000));
                }
            } else {
                let cur = s.active.and_then(|a| s.index_of(a));
                let cols = s.cols.max(1) as i32;
                let mut mv = None;
                for (k, d) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1), (Key::ArrowUp, -cols), (Key::ArrowDown, cols)] {
                    if i.key_pressed(k) {
                        mv = Some(d);
                    }
                }
                if let Some(d) = mv
                    && !s.photos.is_empty()
                {
                    let n = match cur {
                        Some(c) => (c as i32 + d).clamp(0, s.photos.len() as i32 - 1) as usize,
                        None => 0,
                    };
                    let id = s.photos[n].id;
                    if i.modifiers.shift {
                        s.click_select(id, Modifiers { shift: true, ..Default::default() });
                    } else {
                        s.select_only(id);
                    }
                    s.scroll_to = Some(id);
                }
                if (i.key_pressed(Key::Enter) || i.key_pressed(Key::Space))
                    && let Some(a) = s.active
                {
                    acts.push(Action::Open(a));
                }
            }
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) && !typing {
            if s.confirm_forget_faces {
                s.confirm_forget_faces = false;
            } else if s.confirm_remove.is_some() {
                s.confirm_remove = None;
            } else if s.dialog.is_some() {
                s.dialog = None;
            } else if s.dev.as_ref().is_some_and(|d| d.crop_mode) {
                if let Some(d) = s.dev.as_mut() {
                    d.crop_mode = false;
                }
            } else if s.dev.as_ref().is_some_and(|d| d.local_mode) {
                if let Some(d) = s.dev.as_mut() {
                    if d.local.tool != crate::local_ui::Tool::Move {
                        d.local.tool = crate::local_ui::Tool::Move;
                    } else {
                        d.local_mode = false;
                    }
                }
            } else if s.map.is_some() {
                acts.push(Action::CloseMap);
            } else if s.compare.is_some() {
                acts.push(Action::CloseCompare);
            } else if s.dev.is_some() {
                acts.push(Action::LeaveDevelop);
            } else if s.viewer.is_some() {
                acts.push(Action::CloseViewer);
            } else {
                s.selected.clear();
            }
        }
        s.actions.extend(acts);
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        for p in dropped {
            self.studio.actions.push(Action::Import(p));
        }
    }
}

impl eframe::App for GlintApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let s = &mut self.studio;
        if s.follower.poll(&ctx, &mut s.settings.theme, &mut s.settings.scheme, &mut s.settings.accent) {
            s.settings.save(&s.paths.config);
        }
        self.apply_theme(&ctx);
        self.studio.loader.pump(&ctx);
        self.studio.poll_import();
        self.studio.poll_watch(&ctx);
        self.studio.poll_models();
        self.studio.poll_faces();
        self.studio.auto_scan_faces();
        self.studio.poll_missing(&ctx);
        self.studio.poll_picker(&ctx);
        self.studio.poll_export();
        self.studio.poll_sync();
        crate::assistant_ui::tick(&mut self.studio, &ctx);
        if self.studio.viewer.is_none() {
            self.studio.dev = None;
        }
        if let Some(d) = self.studio.dev.as_mut() {
            d.pump(&ctx);
        }
        let dev_before = self.studio.dev.as_ref().map(|d| d.edit.clone());
        self.handle_drops(&ctx);
        self.handle_keys(&ctx);
        let p = kit::palette(&ctx);

        egui::Panel::top("header")
            .exact_size(48.0)
            .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(12, 6)).stroke(Stroke::new(1.0, p.line)))
            .show(ui, |ui| chrome::show_header(ui, &mut self.studio));
        egui::Panel::bottom("status")
            .exact_size(30.0)
            .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(12, 2)).stroke(Stroke::new(1.0, p.line)))
            .show(ui, |ui| chrome::show_status(ui, &mut self.studio));
        let developing = self.studio.dev.is_some();
        if developing {
            egui::Panel::bottom("filmstrip")
                .exact_size(82.0)
                .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(10, 6)).stroke(Stroke::new(1.0, p.line)))
                .show(ui, |ui| develop_ui::show_filmstrip(ui, &mut self.studio));
        }
        if !developing {
            egui::Panel::left("sidebar")
                .exact_size(236.0)
                .frame(egui::Frame::new().fill(p.sidebar_bg).inner_margin(Margin::symmetric(10, 8)).stroke(Stroke::new(1.0, p.line)))
                .show(ui, |ui| library::show_sidebar(ui, &mut self.studio));
        }
        if developing {
            egui::Panel::left("dev_rail")
                .exact_size(46.0)
                .frame(egui::Frame::new().fill(p.sidebar_bg).inner_margin(Margin::symmetric(4, 6)).stroke(Stroke::new(1.0, p.line)))
                .show(ui, |ui| develop_ui::show_rail(ui, &mut self.studio));
            egui::Panel::left("develop")
                .exact_size(272.0)
                .frame(egui::Frame::new().fill(p.sidebar_bg).inner_margin(Margin::symmetric(12, 10)).stroke(Stroke::new(1.0, p.line)))
                .show(ui, |ui| develop_ui::show_panel(ui, &mut self.studio));
        } else if self.studio.settings.show_info {
            egui::Panel::right("info")
                .exact_size(304.0)
                .frame(egui::Frame::new().fill(p.sidebar_bg).inner_margin(Margin::symmetric(12, 10)).stroke(Stroke::new(1.0, p.line)))
                .show(ui, |ui| info::show(ui, &mut self.studio));
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.view_bg)).show(ui, |ui| {
            if self.studio.map.is_some() {
                crate::map::show(ui, &mut self.studio);
            } else if self.studio.compare.is_some() {
                crate::compare::show(ui, &mut self.studio);
            } else if self.studio.viewer.is_some() {
                viewer::show(ui, &mut self.studio);
            } else {
                egui::Panel::top("filters")
                    .exact_size(40.0)
                    .frame(egui::Frame::new().fill(p.header_bg).inner_margin(Margin::symmetric(12, 4)).stroke(Stroke::new(1.0, p.line)))
                    .show(ui, |ui| library::show_filter_bar(ui, &mut self.studio));
                egui::CentralPanel::default().frame(egui::Frame::new().fill(p.view_bg).inner_margin(Margin::symmetric(10, 8))).show(ui, |ui| {
                    library::show_grid(ui, &mut self.studio);
                    if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                        ui.painter().rect_stroke(ui.max_rect().shrink(6.0), egui::CornerRadius::same(14), Stroke::new(3.0, p.accent), egui::StrokeKind::Inside);
                    }
                });
            }
        });

        chrome::show_dialogs(&ctx, &mut self.studio);
        crate::assistant_ui::window(&ctx, &mut self.studio);
        chrome::toast(&ctx, &mut self.studio);
        let s = &mut self.studio;
        if sedge_kit::shared::overlays(&ctx, &mut s.follower, &mut s.settings.theme, &mut s.settings.scheme, &mut s.settings.accent).changed {
            s.settings.save(&s.paths.config);
        }
        if let (Some(before), Some(d)) = (dev_before, self.studio.dev.as_mut()) {
            let down = ctx.input(|i| i.pointer.any_down());
            d.after_ui(&before, down);
        }
        for a in std::mem::take(&mut self.studio.actions) {
            self.studio.apply_action(&ctx, a);
        }
        self.studio.save_dev(false);
        if self.studio.dev.as_ref().is_some_and(|d| d.dirty()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(520));
        }
        let _ = self.focus_search;
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.studio.save_dev(true);
        self.studio.settings.save(&self.studio.paths.config);
    }
}
