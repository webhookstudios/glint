//! The Assistant window: ask in plain words, review what it proposes, apply or not.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use egui::{Margin, RichText, Stroke, Vec2};
use glint_core::assistant::{self, Event, Job, Proposal, Service, Usage};
use sedge_kit::{self as kit, icons};
use serde_json::{Value, json};

use crate::state::Studio;

pub enum Entry {
    User(String),
    Reply(String),
    Proposal { p: Proposal, state: State },
    Note(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Applied,
    Declined,
}

struct Pull {
    rx: Receiver<Result<(String, u64, u64), String>>,
    cancel: Arc<AtomicBool>,
    status: String,
    done: u64,
    total: u64,
}

#[derive(Default)]
pub struct Ai {
    pub log: Vec<Entry>,
    messages: Vec<Value>,
    base_len: usize,
    job: Option<Job>,
    draft: String,
    key_draft: String,
    setup: bool,
    models: Vec<String>,
    models_of: Option<Service>,
    models_rx: Option<Receiver<Result<Vec<String>, String>>>,
    models_err: Option<String>,
    pull: Option<Pull>,
    pull_name: String,
    usage: Usage,
    served: Option<Service>,
}

pub fn service(s: &Studio) -> Service {
    Service::new(&s.settings.assistant_provider, &s.settings.assistant_address, &s.settings.assistant_model)
}

/// Takes news from the running question, model list and download. Call once per frame.
pub fn tick(s: &mut Studio, ctx: &egui::Context) {
    let mut events = vec![];
    if let Some(j) = &s.ai.job {
        while let Ok(e) = j.events.try_recv() {
            events.push(e);
        }
        ctx.request_repaint_after(Duration::from_millis(120));
    }
    for e in events {
        match e {
            Event::Reply(t) => s.ai.log.push(Entry::Reply(t)),
            Event::Proposal(p) => s.ai.log.push(Entry::Proposal { p, state: State::Waiting }),
            Event::Note(n) => s.ai.log.push(Entry::Note(n)),
            Event::Usage(u) => {
                s.ai.usage.input += u.input;
                s.ai.usage.output += u.output;
            }
            Event::Done(m) => {
                s.ai.messages = m;
                s.ai.job = None;
            }
            Event::Failed(e) => {
                s.ai.messages.truncate(s.ai.base_len);
                s.ai.log.push(Entry::Note(e));
                s.ai.job = None;
            }
        }
    }
    if let Some(rx) = &s.ai.models_rx
        && let Ok(r) = rx.try_recv()
    {
        s.ai.models_rx = None;
        match r {
            Ok(m) => {
                s.ai.models = m;
                s.ai.models_err = None;
            }
            Err(e) => {
                s.ai.models.clear();
                s.ai.models_err = Some(e);
            }
        }
    }
    let mut finished = None;
    if let Some(p) = &mut s.ai.pull {
        ctx.request_repaint_after(Duration::from_millis(200));
        while let Ok(m) = p.rx.try_recv() {
            match m {
                Ok((st, d, t)) => {
                    p.status = st;
                    if t > 0 {
                        p.done = d;
                        p.total = t;
                    }
                }
                Err(e) => finished = Some(Err(e)),
            }
        }
        if finished.is_none() && matches!(p.rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected)) {
            finished = Some(Ok(()));
        }
    }
    if let Some(r) = finished {
        let name = s.ai.pull_name.clone();
        s.ai.pull = None;
        match r {
            Ok(()) => {
                s.settings.assistant_provider = "local".into();
                s.settings.assistant_model = name.clone();
                s.settings.save(&s.paths.config);
                s.ai.models_of = None;
                s.say(format!("{name} is ready"));
            }
            Err(e) => s.say(e),
        }
    }
}

fn load_models(s: &mut Studio, svc: &Service) {
    if s.ai.models_of.as_ref() == Some(svc) {
        return;
    }
    s.ai.models_of = Some(svc.clone());
    s.ai.models.clear();
    s.ai.models_err = None;
    if svc.is_claude() || (!svc.is_local() && assistant::read_key(&s.paths.config, svc).is_none()) {
        return;
    }
    let (svc2, key) = (svc.clone(), assistant::read_key(&s.paths.config, svc));
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(assistant::list_models(&svc2, key.as_deref()));
    });
    s.ai.models_rx = Some(rx);
}

fn ask(s: &mut Studio, ctx: &egui::Context, text: String) {
    let svc = service(s);
    if s.ai.job.is_some() || !svc.ready(&s.paths.config) {
        return;
    }
    if s.ai.served.as_ref().is_some_and(|x| *x != svc) {
        s.ai.messages.clear();
    }
    s.ai.served = Some(svc.clone());
    s.ai.base_len = s.ai.messages.len();
    s.ai.messages.push(json!({ "role": "user", "content": text }));
    s.ai.log.push(Entry::User(text));
    let key = assistant::read_key(&s.paths.config, &svc);
    let sel = s.targets();
    s.ai.job = Some(assistant::start(svc, key, s.ai.messages.clone(), s.photos.clone(), sel));
    ctx.request_repaint();
}

fn decide(s: &mut Studio, idx: usize, apply: bool) {
    let Some(Entry::Proposal { p, state }) = s.ai.log.get(idx) else { return };
    let p = p.clone();
    if *state != State::Waiting {
        return;
    }
    if apply {
        let (edits, n) = assistant::apply_proposal(&s.catalog, &s.photos, &p);
        let ids: Vec<i64> = edits.iter().map(|(id, _)| *id).collect();
        s.remember("Assistant change", &ids);
        for (id, e) in &edits {
            s.store_edit(&[*id], e);
            if let Some(d) = s.dev.as_mut()
                && d.id == *id
            {
                d.edit = e.clone();
                d.saved = e.clone();
            }
        }
        s.refresh();
        s.say(format!("Applied to {}", crate::widgets::plural(n, "photo", "photos")));
    }
    if let Some(Entry::Proposal { state, .. }) = s.ai.log.get_mut(idx) {
        *state = if apply { State::Applied } else { State::Declined };
    }
    if let Some(j) = &s.ai.job {
        let _ = j.decide.send(apply);
    }
}

pub fn window(ctx: &egui::Context, s: &mut Studio) {
    if !s.settings.assistant_open {
        return;
    }
    let p = kit::palette(ctx);
    let svc = service(s);
    let ready = svc.ready(&s.paths.config);
    if !ready {
        s.ai.setup = true;
    }
    if s.ai.setup {
        load_models(s, &svc);
    }
    let frame = egui::Frame::window(&ctx.global_style()).fill(p.popover_bg).stroke(Stroke::new(1.0, p.line)).corner_radius(egui::CornerRadius::same(16)).inner_margin(Margin::same(14));
    let mut open = true;
    let mut to_decide: Option<(usize, bool)> = None;
    let mut send: Option<String> = None;
    egui::Window::new("Assistant").open(&mut open).collapsible(false).default_size(Vec2::new(380.0, 560.0)).min_width(320.0).anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-14.0, -40.0)).frame(frame).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(kit::display("Assistant", 18.0));
            if svc.is_local() {
                kit::badge(ui, "Local");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button(ui, icons::GEAR, "Service and model").clicked() {
                    s.ai.setup = !s.ai.setup;
                }
                if !s.ai.log.is_empty() && kit::icon_button(ui, icons::BROOM, "Start a new chat").clicked() && s.ai.job.is_none() {
                    s.ai.log.clear();
                    s.ai.messages.clear();
                }
            });
        });
        ui.label(RichText::new(format!("{}{} · it proposes, you decide", svc.name(), if svc.model.is_empty() { String::new() } else { format!(" · {}", svc.model) })).small().color(p.muted));
        if s.ai.setup {
            ui.separator();
            setup(ui, s, &svc, ready);
        }
        ui.separator();
        let log_h = (ui.available_height() - 92.0).max(120.0);
        egui::ScrollArea::vertical().max_height(log_h).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            if s.ai.log.is_empty() {
                ui.label(RichText::new("Ask in plain words. It can sort your photos (stars, picks, labels, albums) and suggest edits. Select some photos first to point it at them.").color(p.muted));
                ui.add_space(6.0);
                if ready {
                    for t in ["Pick the best photo from my selection", "Rate my selected photos from 1 to 5", "Suggest an edit for this photo", "Put my selected photos in an album"] {
                        if ui.button(t).clicked() {
                            send = Some(t.into());
                        }
                    }
                }
            }
            for (i, e) in s.ai.log.iter().enumerate() {
                match e {
                    Entry::User(t) => {
                        ui.add_space(4.0);
                        ui.label(RichText::new(t).strong());
                    }
                    Entry::Reply(t) => {
                        ui.add_space(2.0);
                        ui.label(t);
                    }
                    Entry::Note(t) => {
                        ui.label(RichText::new(t).small().color(p.muted));
                    }
                    Entry::Proposal { p: pr, state } => {
                        kit::card(ui).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(&pr.summary).strong());
                            for st in &pr.steps {
                                ui.label(RichText::new(format!("• {}", st.describe())).small());
                                if !st.why.is_empty() {
                                    ui.label(RichText::new(&st.why).small().color(p.muted));
                                }
                            }
                            ui.add_space(4.0);
                            match state {
                                State::Waiting => {
                                    ui.horizontal(|ui| {
                                        if kit::suggested_button(ui, "Apply").clicked() {
                                            to_decide = Some((i, true));
                                        }
                                        if ui.button("Not now").clicked() {
                                            to_decide = Some((i, false));
                                        }
                                    });
                                }
                                State::Applied => {
                                    ui.label(RichText::new("Applied").small().color(p.accent));
                                }
                                State::Declined => {
                                    ui.label(RichText::new("Not applied").small().color(p.muted));
                                }
                            }
                        });
                    }
                }
            }
            if s.ai.job.is_some() && !s.ai.log.iter().any(|e| matches!(e, Entry::Proposal { state: State::Waiting, .. })) {
                ui.label(RichText::new("Thinking…").small().color(p.muted));
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let busy = s.ai.job.is_some();
            let r = ui.add_enabled(ready && !busy, egui::TextEdit::multiline(&mut s.ai.draft).desired_rows(2).desired_width(ui.available_width() - 40.0).hint_text("Ask the assistant…"));
            let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
            if busy {
                if kit::icon_button(ui, icons::STOP, "Stop").clicked()
                    && let Some(j) = &s.ai.job
                {
                    j.cancel.store(true, Ordering::Relaxed);
                }
            } else if (kit::icon_button_sized(ui, icons::PAPER_PLANE_TILT, "Send", 18.0, ready && !s.ai.draft.trim().is_empty(), None).clicked() || enter) && ready && !s.ai.draft.trim().is_empty() {
                send = Some(std::mem::take(&mut s.ai.draft).trim().to_owned());
            }
        });
        if s.ai.usage.input + s.ai.usage.output > 0 {
            let u = s.ai.usage;
            ui.label(RichText::new(format!("{} tokens this session", u.input + u.output)).small().color(p.muted));
        }
    });
    if let Some((i, a)) = to_decide {
        decide(s, i, a);
    }
    if let Some(t) = send {
        s.ai.draft.clear();
        ask(s, ctx, t);
    }
    if !open {
        s.settings.assistant_open = false;
        s.settings.save(&s.paths.config);
    }
}

fn setup(ui: &mut egui::Ui, s: &mut Studio, svc: &Service, ready: bool) {
    let p = kit::palette(ui.ctx());
    ui.label(RichText::new("Service").small().color(p.muted));
    ui.horizontal_wrapped(|ui| {
        let pick = |s: &mut Studio, id: &str| {
            s.settings.assistant_provider = id.into();
            s.settings.assistant_model.clear();
            s.settings.save(&s.paths.config);
            s.ai.key_draft.clear();
        };
        if kit::pill_small(ui, svc.is_claude(), "Claude").clicked() {
            pick(s, "claude");
        }
        for pr in assistant::PRESETS.iter() {
            if kit::pill_small(ui, svc.id == pr.id, pr.name).clicked() {
                pick(s, pr.id);
                if !pr.model.is_empty() {
                    s.settings.assistant_model = pr.model.into();
                }
            }
        }
    });
    let svc = service(s);
    if svc.is_claude() {
        ui.horizontal_wrapped(|ui| {
            for (id, name) in assistant::CLAUDE_MODELS {
                if kit::pill_small(ui, svc.model == id, name).clicked() {
                    s.settings.assistant_model = id.into();
                    s.settings.save(&s.paths.config);
                }
            }
        });
    } else {
        if svc.id == "other" || svc.id == "local" {
            let mut a = s.settings.assistant_address.clone();
            ui.horizontal(|ui| {
                ui.label("Address");
                if ui.add(egui::TextEdit::singleline(&mut a).hint_text(if svc.id == "local" { assistant::LOCAL_ADDRESS } else { "https://…/v1" }).desired_width(240.0)).changed() {
                    s.settings.assistant_address = a;
                    s.ai.models_of = None;
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label("Model");
            ui.add(egui::TextEdit::singleline(&mut s.settings.assistant_model).desired_width(200.0));
        });
        if !s.ai.models.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for m in s.ai.models.clone().iter().take(14) {
                    if kit::pill_small(ui, s.settings.assistant_model == *m, m).clicked() {
                        s.settings.assistant_model = m.clone();
                        s.settings.save(&s.paths.config);
                    }
                }
            });
        } else if let Some(e) = &s.ai.models_err {
            ui.label(RichText::new(if svc.is_local() { "No local model runner answered. Install Ollama, then pick a model below." } else { e.as_str() }).small().color(p.muted));
        }
    }
    let dir = s.paths.config.clone();
    if svc.id != "local" {
        let have = assistant::read_key(&dir, &svc).is_some();
        ui.horizontal(|ui| {
            ui.label("Key");
            ui.add(egui::TextEdit::singleline(&mut s.ai.key_draft).password(true).hint_text(if have { "saved — type to replace" } else { "paste your API key" }).desired_width(200.0));
            if ui.add_enabled(!s.ai.key_draft.trim().is_empty(), egui::Button::new("Save")).clicked() {
                match assistant::save_key(&dir, &svc, &s.ai.key_draft) {
                    Ok(()) => {
                        s.ai.key_draft.clear();
                        s.ai.models_of = None;
                    }
                    Err(e) => s.say(e),
                }
            }
            if have && ui.button("Forget").clicked() {
                assistant::forget_key(&dir, &svc);
                s.ai.models_of = None;
            }
        });
        ui.label(RichText::new("The key stays on this computer. Your photos are only sent when the assistant looks at them, and only as small pictures.").small().color(p.muted));
    } else {
        ui.label(RichText::new("Runs on this computer through Ollama. Nothing leaves it.").small().color(p.muted));
        ui.label(RichText::new("Get a model").small().color(p.muted));
        if let Some(pl) = &s.ai.pull {
            let frac = if pl.total > 0 { pl.done as f32 / pl.total as f32 } else { 0.0 };
            ui.add(egui::ProgressBar::new(frac).desired_width(260.0).text(format!("{} {}", s.ai.pull_name, pl.status)));
            if ui.button("Stop download").clicked() {
                pl.cancel.store(true, Ordering::Relaxed);
            }
        } else {
            for (name, text) in assistant::LOCAL_SUGGESTIONS {
                ui.horizontal(|ui| {
                    if ui.button("Download").clicked() {
                        start_pull(s, name);
                    }
                    ui.label(text);
                });
            }
        }
    }
    if !ready {
        ui.label(RichText::new("Pick a service and add its key (or pick a local model) to start.").small().color(p.accent));
    } else if ui.button("Done").clicked() {
        s.ai.setup = false;
        s.settings.save(&s.paths.config);
    }
}

fn start_pull(s: &mut Studio, name: &str) {
    let addr = service(s).address;
    let addr = if addr.is_empty() { assistant::LOCAL_ADDRESS.to_owned() } else { addr };
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let (c2, n) = (cancel.clone(), name.to_owned());
    std::thread::spawn(move || {
        let tx2 = tx.clone();
        if let Err(e) = assistant::pull_model(&addr, &n, &c2, move |st, d, t| {
            let _ = tx2.send(Ok((st.to_owned(), d, t)));
        }) {
            let _ = tx.send(Err(e));
        }
    });
    s.ai.pull_name = name.into();
    s.ai.pull = Some(Pull { rx, cancel, status: "starting".into(), done: 0, total: 0 });
}

#[cfg(test)]
mod tests {
    use super::*;
    use glint_core::settings::Paths;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn mock(replies: Vec<String>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for body in replies {
                let Ok((mut c, _)) = l.accept() else { return };
                let mut buf = vec![];
                let mut tmp = [0u8; 8192];
                loop {
                    let n = c.read(&mut tmp).unwrap_or(0);
                    buf.extend_from_slice(&tmp[..n]);
                    let t = String::from_utf8_lossy(&buf).to_string();
                    if let Some(h) = t.find("\r\n\r\n") {
                        let len = t[..h].to_ascii_lowercase().split("content-length:").nth(1).and_then(|r| r.split("\r\n").next()).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
                        if buf.len() >= h + 4 + len || n == 0 {
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                let _ = write!(c, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            }
        });
        addr
    }

    fn draw(ctx: &egui::Context, s: &mut Studio) {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1280.0, 800.0))), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            tick(s, ui.ctx());
            window(ui.ctx(), s);
        });
        out.textures_delta.clear();
    }

    #[test]
    fn asking_shows_a_proposal_and_applying_it_changes_the_photo() {
        let root = std::env::temp_dir().join(format!("glint-test-{}-assistui", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("photos")).unwrap();
        image::RgbImage::from_fn(120, 80, |x, y| image::Rgb([x as u8, y as u8, 80])).save(root.join("photos/a.png")).unwrap();
        let paths = Paths::under(&root.join("profile"));
        glint_core::import::import_path(&paths.catalog_file(), &root.join("photos"), &AtomicBool::new(false), |_| {}).unwrap();
        let ctx = egui::Context::default();
        sedge_kit::install_fonts(&ctx);
        sedge_kit::apply(&ctx, &sedge_kit::Palette::resolve("sedge", "dark", "", true));
        let mut s = Studio::with_paths(&ctx, paths);
        let id = s.photos[0].id;
        let call = |name: &str, args: Value| json!({ "choices": [{ "message": { "role": "assistant", "content": "", "tool_calls": [{ "id": "t", "type": "function", "function": { "name": name, "arguments": args.to_string() } }] } }] }).to_string();
        let addr = mock(vec![
            call("propose_changes", json!({ "summary": "Rate it", "steps": [{ "photo_ids": [id], "rating": 4, "edit": { "exposure": 0.6 } }] })),
            json!({ "choices": [{ "message": { "role": "assistant", "content": "All set." } }] }).to_string(),
        ]);
        s.settings.assistant_open = true;
        s.settings.assistant_provider = "local".into();
        s.settings.assistant_address = format!("{addr}/v1");
        s.settings.assistant_model = "m".into();
        s.select_only(id);
        ask(&mut s, &ctx, "rate my photo".into());
        let mut waiting = None;
        for _ in 0..300 {
            draw(&ctx, &mut s);
            waiting = s.ai.log.iter().position(|e| matches!(e, Entry::Proposal { state: State::Waiting, .. }));
            if waiting.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let i = waiting.expect("no proposal arrived");
        assert_eq!(s.catalog.photo(id).unwrap().rating, 0, "nothing changes before approval");
        decide(&mut s, i, true);
        for _ in 0..300 {
            draw(&ctx, &mut s);
            if s.ai.job.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let p = s.catalog.photo(id).unwrap();
        assert_eq!(p.rating, 4);
        assert_eq!(p.edit.unwrap().exposure, 0.6);
        assert!(s.ai.log.iter().any(|e| matches!(e, Entry::Reply(t) if t == "All set.")));
        assert_eq!(s.photo(id).unwrap().rating, 4, "the screen's list is refreshed");
    }
}
