//! Glint: photo library and editor for Windows, Mac, and Linux.

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod assistant_ui;
mod check;
mod chrome;
mod compare;
mod dev;
mod export_ui;
mod develop_ui;
mod info;
mod library;
mod local_ui;
mod loader;
mod map;
mod state;
#[cfg(test)]
mod snapshot;
#[cfg(test)]
mod realpass;
mod viewer;
mod widgets;

use std::path::PathBuf;

use glint_core::settings::{Paths, Settings};

const HELP: &str = "Glint — photo library and editor

Usage: glint [FOLDER or PHOTO ...]

  --self-check   import, search, rate and make thumbnails in a throwaway library
  --help         show this help
  --version      show the version

Environment:
  GLINT_PROFILE_DIR   keep the catalog, thumbnails and settings in this folder";

fn main() -> eframe::Result {
    let mut import: Vec<PathBuf> = Vec::new();
    for a in std::env::args_os().skip(1) {
        match a.to_string_lossy().as_ref() {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            "--version" | "-V" => {
                println!("Glint {}", glint_core::VERSION);
                return Ok(());
            }
            "--self-check" => std::process::exit(check::run()),
            s if s.starts_with('-') => {}
            _ => import.push(PathBuf::from(a)),
        }
    }

    let settings = Settings::load(&Paths::get().config);
    #[allow(unused_mut)]
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Glint")
        .with_app_id(app::APP_ID)
        .with_inner_size([settings.width.max(900.0), settings.height.max(600.0)])
        .with_min_inner_size([860.0, 560.0])
        .with_drag_and_drop(true);
    #[cfg(not(target_os = "linux"))]
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/glint-256.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, ..Default::default() };
    eframe::run_native("Glint", options, Box::new(move |cc| Ok(Box::new(app::GlintApp::new(cc, import)))))
}
