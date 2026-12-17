//! Loads thumbnails and big previews on background threads and turns them into textures.
//! Newest requests run first, and requests for photos that scrolled out of view are dropped.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};

use glint_core::{Photo, thumbs};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Thumb,
    Preview,
}

/// Longest side of the picture shown in the single-photo view.
pub const PREVIEW_EDGE: u32 = 2600;

struct Job {
    photo: Photo,
    kind: Kind,
}

struct Done {
    id: i64,
    kind: Kind,
    image: Option<egui::ColorImage>,
}

pub struct Slot {
    pub tex: Option<egui::TextureHandle>,
    used: u64,
}

type Queue = Arc<(Mutex<Vec<Job>>, Condvar)>;

pub struct Loader {
    queue: Queue,
    rx: Receiver<Done>,
    pending: HashSet<(i64, Kind)>,
    thumbs: HashMap<i64, Slot>,
    previews: HashMap<i64, Slot>,
    frame: u64,
}

impl Loader {
    pub fn new(ctx: &egui::Context, cache: PathBuf) -> Self {
        let queue: Queue = Arc::new((Mutex::new(Vec::new()), Condvar::new()));
        let (tx, rx) = mpsc::channel();
        let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).saturating_sub(1).clamp(2, 8);
        for _ in 0..workers {
            let (queue, tx, ctx, cache) = (queue.clone(), tx.clone(), ctx.clone(), cache.clone());
            std::thread::spawn(move || {
                loop {
                    let job = {
                        let (lock, cv) = &*queue;
                        let mut q = lock.lock().unwrap();
                        loop {
                            if let Some(j) = q.pop() {
                                break j;
                            }
                            q = cv.wait(q).unwrap();
                        }
                    };
                    let img = match job.kind {
                        Kind::Thumb => thumbs::load_thumb(&cache, &job.photo),
                        Kind::Preview => thumbs::load_preview(&job.photo, PREVIEW_EDGE),
                    };
                    let image = img.map(|i| egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()));
                    if tx.send(Done { id: job.photo.id, kind: job.kind, image }).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self { queue, rx, pending: HashSet::new(), thumbs: HashMap::new(), previews: HashMap::new(), frame: 0 }
    }

    fn request(&mut self, p: &Photo, kind: Kind) {
        if self.pending.insert((p.id, kind)) {
            let (lock, cv) = &*self.queue;
            lock.lock().unwrap().push(Job { photo: p.clone(), kind });
            cv.notify_one();
        }
    }

    /// The thumbnail if it is ready (asks for it otherwise). `Some(None)` means it cannot be made.
    pub fn thumb(&mut self, p: &Photo) -> Option<Option<&egui::TextureHandle>> {
        if !self.thumbs.contains_key(&p.id) {
            self.request(p, Kind::Thumb);
            return None;
        }
        let frame = self.frame;
        let s = self.thumbs.get_mut(&p.id)?;
        s.used = frame;
        Some(s.tex.as_ref())
    }

    pub fn preview(&mut self, p: &Photo) -> Option<Option<&egui::TextureHandle>> {
        if !self.previews.contains_key(&p.id) {
            self.request(p, Kind::Preview);
            return None;
        }
        let frame = self.frame;
        let s = self.previews.get_mut(&p.id)?;
        s.used = frame;
        Some(s.tex.as_ref())
    }

    /// Takes finished pictures from the workers and makes textures. Call once per frame.
    pub fn pump(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        for _ in 0..10 {
            let Ok(d) = self.rx.try_recv() else { return };
            self.pending.remove(&(d.id, d.kind));
            let tex = d.image.map(|img| ctx.load_texture(format!("{:?}-{}", d.kind, d.id), img, egui::TextureOptions::LINEAR));
            let slot = Slot { tex, used: self.frame };
            match d.kind {
                Kind::Thumb => self.thumbs.insert(d.id, slot),
                Kind::Preview => self.previews.insert(d.id, slot),
            };
        }
        ctx.request_repaint();
    }

    /// Drops queued requests for photos nobody is looking at, and old textures beyond a limit.
    pub fn tidy(&mut self, visible: &HashSet<i64>, wanted_previews: &HashSet<i64>) {
        {
            let (lock, _) = &*self.queue;
            let mut q = lock.lock().unwrap();
            let before: Vec<(i64, Kind)> = q.iter().map(|j| (j.photo.id, j.kind)).collect();
            q.retain(|j| match j.kind {
                Kind::Thumb => visible.contains(&j.photo.id),
                Kind::Preview => wanted_previews.contains(&j.photo.id),
            });
            let kept: HashSet<(i64, Kind)> = q.iter().map(|j| (j.photo.id, j.kind)).collect();
            for k in before {
                if !kept.contains(&k) {
                    self.pending.remove(&k);
                }
            }
        }
        if self.thumbs.len() > 900 {
            let mut old: Vec<(u64, i64)> = self.thumbs.iter().filter(|(id, _)| !visible.contains(id)).map(|(id, s)| (s.used, *id)).collect();
            old.sort();
            for (_, id) in old.into_iter().take(self.thumbs.len() - 700) {
                self.thumbs.remove(&id);
            }
        }
        if self.previews.len() > 4 {
            let mut old: Vec<(u64, i64)> = self.previews.iter().filter(|(id, _)| !wanted_previews.contains(id)).map(|(id, s)| (s.used, *id)).collect();
            old.sort();
            for (_, id) in old.into_iter().take(self.previews.len() - 3) {
                self.previews.remove(&id);
            }
        }
    }

    pub fn forget(&mut self, ids: &[i64]) {
        for id in ids {
            self.thumbs.remove(id);
            self.previews.remove(id);
        }
    }
}
