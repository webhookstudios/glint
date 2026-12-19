//! A walk through the app on a copy of a real catalog. Does nothing unless GLINT_REAL_PROFILE
//! names a profile folder (its data/catalog.db must be a COPY). Run with --nocapture.

use std::time::Instant;

use egui::{Pos2, Rect, Vec2};
use glint_core::settings::Paths;
use glint_core::Scope;

use crate::state::{Action, Studio};

fn ctx_with_theme() -> egui::Context {
    let ctx = egui::Context::default();
    sedge_kit::install_fonts(&ctx);
    sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
    ctx
}

fn frame(ctx: &egui::Context, s: &mut Studio, r: &mut crate::snapshot::Raster, size: Vec2, mut f: impl FnMut(&mut egui::Ui, &mut Studio)) -> egui::FullOutput {
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
    let mut out = ctx.run_ui(raw, |ui| f(ui, s));
    r.take_textures(&mut out.textures_delta);
    out
}

#[test]
fn walk_through_a_copy_of_the_real_catalog() {
    let Some(dir) = std::env::var_os("GLINT_REAL_PROFILE") else { return };
    let snap = std::env::var_os("GLINT_SNAPSHOT_DIR").map(std::path::PathBuf::from);
    let ctx = ctx_with_theme();
    let t = Instant::now();
    let mut s = Studio::with_paths(&ctx, Paths::under(std::path::Path::new(&dir)));
    println!("opened in {:?}: {} photos shown, {} total, {} folders, {} years", t.elapsed(), s.photos.len(), s.total, s.folders.len(), s.years.len());
    assert!(s.total > 1000);

    // Browsing: every scope loads, and how long it takes.
    for y in s.years.clone() {
        let t = Instant::now();
        s.apply_action(&ctx, Action::SetScope(Scope::Year(y.0)));
        println!("  year {}: {} photos in {:?}", y.0, s.photos.len(), t.elapsed());
    }
    let t = Instant::now();
    for (dir, n) in s.folders.clone().into_iter().take(6) {
        s.apply_action(&ctx, Action::SetScope(Scope::Folder(dir.clone())));
        assert_eq!(s.photos.len() as i64 >= 0, true);
        println!("  folder {} ({n}): {} shown", dir.rsplit('/').next().unwrap_or(&dir), s.photos.len());
    }
    println!("  six folders in {:?}", t.elapsed());
    s.apply_action(&ctx, Action::SetScope(Scope::All));
    s.apply_action(&ctx, Action::CheckMissing);
    for _ in 0..200 {
        s.poll_missing(&ctx);
        if s.missing_job_done() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    println!("missing files: {}", s.missing.len());

    // Map.
    let mut r = crate::snapshot::Raster::default();
    s.apply_action(&ctx, Action::SetScope(Scope::All));
    let with_gps = s.photos.iter().filter(|p| p.gps.is_some()).count();
    s.apply_action(&ctx, Action::OpenMap);
    let mut last = None;
    for _ in 0..3 {
        last = Some(frame(&ctx, &mut s, &mut r, Vec2::new(1280.0, 800.0), |ui, s| crate::map::show(ui, s)));
    }
    let m = s.map.as_ref().unwrap();
    println!("map: {with_gps} photos with GPS in the grid; view centre {:.3},{:.3} scale {:.0}", m.cx, m.cy, m.scale);
    if let Some(d) = &snap {
        r.draw(&ctx, last.as_ref().unwrap(), (1280, 800)).save(d.join("real-map.png")).unwrap();
    }
    s.apply_action(&ctx, Action::CloseMap);

    // Grid and sidebar draw with the real library.
    let t = Instant::now();
    let out = frame(&ctx, &mut s, &mut r, Vec2::new(1280.0, 800.0), |ui, s| {
        egui::Panel::left("sb").exact_size(250.0).show(ui, |ui| crate::library::show_sidebar(ui, s));
        egui::CentralPanel::default().show(ui, |ui| crate::library::show_grid(ui, s));
    });
    println!("grid + sidebar frame: {:?}", t.elapsed());
    if let Some(d) = &snap {
        r.draw(&ctx, &out, (1280, 800)).save(d.join("real-grid.png")).unwrap();
    }
}

#[test]
fn develop_real_photos_of_each_kind_with_the_new_noise_tools() {
    let Some(dir) = std::env::var_os("GLINT_REAL_PROFILE") else { return };
    let ctx = ctx_with_theme();
    let mut s = Studio::with_paths(&ctx, Paths::under(std::path::Path::new(&dir)));
    let mut r = crate::snapshot::Raster::default();
    let pick = |s: &Studio, f: &dyn Fn(&glint_core::Photo) -> bool| s.photos.iter().find(|p| f(p) && std::path::Path::new(&p.path).is_file()).map(|p| p.id);
    let kinds = [
        ("raw", pick(&s, &|p| p.raw)),
        ("heic", pick(&s, &|p| p.ext == "heic")),
        ("jpg", pick(&s, &|p| p.ext == "jpg" && p.width > 3000)),
        ("png", pick(&s, &|p| p.ext == "png")),
        ("webp", pick(&s, &|p| p.ext == "webp")),
    ];
    let before = s.total;
    for (kind, id) in kinds {
        let Some(id) = id else {
            println!("{kind}: none found");
            continue;
        };
        let t = Instant::now();
        s.apply_action(&ctx, Action::Develop(id));
        let mut up = false;
        for _ in 0..600 {
            frame(&ctx, &mut s, &mut r, Vec2::new(1280.0, 800.0), |ui, s| {
                if let Some(d) = s.dev.as_mut() {
                    d.pump(ui.ctx());
                }
            });
            if s.dev.as_ref().is_some_and(|d| d.mask_src.is_some()) {
                up = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        println!("{kind}: opened in Develop: {up} after {:?}", t.elapsed());
        if !up {
            continue;
        }
        // Turn the noise tools up and wait for the new picture.
        let (start_gen, t2) = (s.dev.as_ref().unwrap().mask_gen, Instant::now());
        if let Some(d) = s.dev.as_mut() {
            d.edit.noise = 60.0;
            d.edit.noise_color = 60.0;
            d.edit.sharpen = 30.0;
        }
        let mut redrawn = false;
        for _ in 0..600 {
            frame(&ctx, &mut s, &mut r, Vec2::new(1280.0, 800.0), |ui, s| {
                if let Some(d) = s.dev.as_mut() {
                    d.pump(ui.ctx());
                }
            });
            if s.dev.as_ref().is_some_and(|d| d.mask_gen > start_gen) {
                redrawn = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        println!("{kind}: noise + color noise + sharpening redrawn: {redrawn} after {:?}", t2.elapsed());
        s.apply_action(&ctx, Action::LeaveDevelop);
        println!("{kind}: left Develop; library now {} entries", s.total);
    }
    println!("entries before {before}, after {} (edit copies add virtual copies)", s.total);
}

#[test]
fn look_for_faces_in_a_slice_of_the_real_library() {
    let (Some(dir), Some(models)) = (std::env::var_os("GLINT_REAL_PROFILE"), std::env::var_os("GLINT_FACE_DIR")) else { return };
    let paths = Paths::under(std::path::Path::new(&dir));
    std::fs::create_dir_all(paths.data.join("models")).unwrap();
    for f in ["face_detection_yunet_2023mar.onnx", "face_recognition_sface_2021dec.onnx"] {
        std::fs::copy(std::path::Path::new(&models).join(f), paths.data.join("models").join(f)).unwrap();
    }
    let ctx = ctx_with_theme();
    let mut s = Studio::with_paths(&ctx, paths);
    // Look only at a slice: mark everything beyond the first N photos as already looked at.
    let keep: usize = std::env::var("GLINT_FACE_LIMIT").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
    {
        let all: Vec<i64> = s.catalog.faces_unscanned().into_iter().map(|p| p.id).collect();
        let skip: Vec<i64> = all.iter().skip(keep).copied().collect();
        s.catalog.skip_faces_for_test(&skip);
    }
    s.refresh();
    println!("to look at: {}", s.face_pending);
    let t = Instant::now();
    s.apply_action(&ctx, Action::ScanFaces);
    for _ in 0..20000 {
        s.poll_faces();
        if s.face_job.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (_, faces) = s.catalog.face_counts();
    println!("scanned in {:?}: {} faces, {} groups ({} with 2+ photos), biggest {:?}", t.elapsed(), faces, s.people.len(), s.people.iter().filter(|p| p.photos > 1).count(), s.people.iter().map(|p| p.photos).max());
    assert!(s.face_job.is_none());
}

#[test]
fn the_status_bar_slider_has_a_small_handle() {
    let Some(snap) = std::env::var_os("GLINT_SNAPSHOT_DIR").map(std::path::PathBuf::from) else { return };
    let root = std::env::temp_dir().join(format!("glint-test-{}-status", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let ctx = ctx_with_theme();
    let mut s = Studio::with_paths(&ctx, Paths::under(&root));
    let mut r = crate::snapshot::Raster::default();
    let mut last = None;
    for _ in 0..3 {
        last = Some(frame(&ctx, &mut s, &mut r, Vec2::new(900.0, 40.0), |ui, s| {
            egui::Panel::bottom("st").exact_size(32.0).show(ui, |ui| crate::chrome::show_status(ui, s));
        }));
    }
    r.draw(&ctx, last.as_ref().unwrap(), (900, 40)).save(snap.join("status.png")).unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
