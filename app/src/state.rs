//! Everything the window knows: the catalog, what is shown, what is selected, and the actions
//! the screens ask for.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use glint_core::develop::Edit;
use glint_core::export;
use glint_core::import::{self, Progress, Summary};
use glint_core::settings::{Paths, Settings};
use glint_core::{Catalog, Filter, Photo, Scope, Sort};

use crate::dev::Dev;
use crate::loader::Loader;
use crate::widgets::plural;

pub enum Action {
    PickFolder,
    PickFiles,
    Import(PathBuf),
    CancelImport,
    SetScope(Scope),
    Open(i64),
    CloseViewer,
    Step(i32),
    Rate(u8),
    Flag(i8),
    Label(u8),
    AddToAlbum(i64),
    NewAlbumWith(String),
    RemoveFromAlbum(i64),
    AskRemove,
    ConfirmRemove,
    Reveal(i64),
    DeleteAlbum(i64),
    RenameAlbum(i64, String),
    SelectAll,
    /// Open a photo in Develop.
    Develop(i64),
    LeaveDevelop,
    CopyEdit,
    PasteEdit,
    /// Open the window that picks which settings to paste.
    OpenPaste,
    PasteChosen,
    /// Open the window that syncs one photo's settings onto the others selected.
    OpenSync,
    /// Make a virtual copy of each photo the keys act on.
    MakeCopy,
    /// Show the selected photos (two to four) side by side.
    OpenCompare,
    /// Every selected photo whole on one screen.
    OpenSurvey,
    OpenMap,
    CloseMap,
    CloseCompare,
    /// Pick this photo of the compared ones and reject the rest.
    KeepOnly(i64),
    /// Group the selected photos into one stack, topped by the first.
    StackSelected,
    Unstack,
    /// Open or close a stack in the grid.
    ToggleStack(i64),
    MakeStackTop(i64),
    /// Stack shots taken within a couple of seconds of each other.
    AutoStack,
    /// Take back the last paste, sync, reset or applied Assistant change, or put it back.
    UndoBatch,
    RedoBatch,
    SyncChosen,
    ResetEdits,
    /// Open the Export window for the selected photos.
    OpenExport,
    StartExport,
    /// Ask before saving the open export over the photos' own files.
    AskReplace,
    /// Pick an .icc file to proof against.
    ChooseProfile,
    /// Download, remove or stop a picture model (index into `ai::ALL`).
    GetModel(usize),
    /// Download several models one after another.
    GetModels(Vec<usize>),
    ScanFaces,
    CancelFaces,
    RenamePerson(i64, String),
    MergePeople(i64, i64),
    /// Join all of these groups into one (the best-known one is kept).
    JoinPeople(Vec<i64>),
    HidePerson(i64, bool),
    NotThisPerson(i64, i64),
    AskForgetFaces,
    ForgetFaces,
    SetPeopleSort(String),
    SetPeopleMin(u32),
    SetAutoFaces(bool),
    /// Develop the open RAW photo with this camera's colour (None: automatic).
    /// The camera's name, and for a camera made from a DNG file its saved colors (JSON).
    SetCameraProfile(Option<(String, Option<String>)>),
    /// Choose a DNG file and make a camera from its colors.
    AddCameraFromDng,
    ForgetCustomCamera(String),
    /// Add the ticked faces to this person; the unticked ones are not them.
    AnswerSuggestions(i64),
    /// None of these faces is this person.
    RejectSuggestions(i64),
    RemoveModel(usize),
    CancelModel,
    /// Look in this folder for new photos from now on (and bring in what is there).
    WatchFolder(String),
    UnwatchFolder(String),
    PickWatch,
    /// Look for photos whose files are gone.
    CheckMissing,
    /// Point a missing photo at its file in its new place.
    Locate(i64),
    /// Ask before removing every photo whose file is gone.
    AskRemoveMissing,
    StartReplace,
    CancelExport,
    Quit,
}

/// What a file dialog is open for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    ImportFolder,
    ImportFiles,
    ExportDir,
    Profile,
    Dng,
    Watch,
    Locate,
}

pub enum Dialog {
    About,
    Shortcuts,
    /// The photos to export, and whether to make contact sheets instead.
    Export { ids: Vec<i64>, sheet: bool },
    /// Choose which of the copied settings to paste.
    Paste,
    /// Sync settings from one photo onto others.
    Sync { from: i64, to: Vec<i64> },
}

pub struct Toast {
    pub text: String,
    pub until: Instant,
    /// Show an Undo button for the last change to several photos.
    pub undo: bool,
}

/// What a change to several photos' settings replaced, so it can be taken back.
pub struct BatchStep {
    pub label: String,
    pub before: Vec<(i64, Edit)>,
}

enum ImportMsg {
    Progress(Progress),
    Done(Result<Summary, String>),
}

pub struct ImportJob {
    rx: Receiver<ImportMsg>,
    cancel: Arc<AtomicBool>,
    pub progress: Progress,
    pub name: String,
}

enum ExportMsg {
    Progress(export::Progress),
    Done(Result<export::Summary, String>),
}

/// How often the watched folders are looked at.
/// How often photos are checked for missing files.
const MISSING_EVERY: Duration = Duration::from_secs(60);
const WATCH_EVERY: Duration = Duration::from_secs(10);

pub struct ModelJob {
    rx: Receiver<Result<(), String>>,
    progress: Arc<std::sync::atomic::AtomicU64>,
    cancel: Arc<AtomicBool>,
    pub index: usize,
    pub total: u64,
}

impl ModelJob {
    pub fn fraction(&self) -> f32 {
        (self.progress.load(Ordering::Relaxed) as f32 / self.total.max(1) as f32).clamp(0.0, 1.0)
    }
}

/// A scan for faces running in the background.
pub struct FaceJob {
    rx: Receiver<Result<glint_core::faces::ScanProgress, String>>,
    pub done: Arc<std::sync::atomic::AtomicUsize>,
    pub total: Arc<std::sync::atomic::AtomicUsize>,
    pub cancel: Arc<AtomicBool>,
}

pub struct ExportJob {
    rx: Receiver<ExportMsg>,
    cancel: Arc<AtomicBool>,
    pub progress: export::Progress,
    pub what: String,
    /// Photos whose own files are being replaced (empty for a normal export).
    over: Vec<i64>,
}

enum SyncMsg {
    Progress(usize),
    Done(Vec<(i64, Edit)>),
}

/// Syncing with brightness matching, which has to open every photo and so runs apart.
pub struct SyncJob {
    rx: Receiver<SyncMsg>,
    pub done: usize,
    pub total: usize,
}

pub struct Studio {
    pub paths: Paths,
    pub settings: Settings,
    pub catalog: Catalog,
    pub filter: Filter,
    pub photos: Vec<Photo>,
    pub selected: HashSet<i64>,
    pub anchor: Option<i64>,
    /// The photo the info panel shows.
    pub active: Option<i64>,
    pub viewer: Option<i64>,
    pub total: i64,
    pub folders: Vec<(String, i64)>,
    pub years: Vec<(i64, i64)>,
    pub albums: Vec<(i64, String, i64)>,
    pub loader: Loader,
    pub import: Option<ImportJob>,
    pub export: Option<ExportJob>,
    pub sync: Option<SyncJob>,
    pub toast: Option<Toast>,
    /// Photos in each stack (top photo id to count), counting ones hidden by a closed stack.
    pub compare: Option<crate::compare::CompareView>,
    pub map: Option<crate::map::MapView>,
    pub stack_sizes: HashMap<i64, usize>,
    /// Stacks shown open. The others show only their top photo.
    pub open_stacks: HashSet<i64>,
    pub undo_steps: Vec<BatchStep>,
    pub redo_steps: Vec<BatchStep>,
    pub dialog: Option<Dialog>,
    pub confirm_remove: Option<Vec<i64>>,
    /// A picture model being downloaded.
    pub model_job: Option<ModelJob>,
    /// Models still to download after the current one.
    pub model_queue: Vec<usize>,
    /// People found by face grouping, and a scan looking for more.
    pub people: Vec<glint_core::faces::Person>,
    pub avatars: HashMap<i64, (usize, egui::TextureHandle)>,
    pub face_job: Option<FaceJob>,
    pub face_pending: i64,
    pub show_single_faces: bool,
    pub show_hidden_faces: bool,
    /// New faces that might be someone you named, waiting for a yes, and the ones unticked.
    /// Cameras made from DNG files: name and saved colors.
    pub custom_cameras: Vec<(String, String)>,
    pub suggestions: Vec<glint_core::faces::Suggestion>,
    pub suggest_off: HashSet<i64>,
    pub face_tex: HashMap<i64, egui::TextureHandle>,
    /// Faces have been scanned before, so new photos are scanned on their own.
    pub faces_ever: bool,
    /// Do not start a scan on its own (the user stopped one, or it failed) until new photos arrive.
    pub face_auto_hold: bool,
    /// Groups ticked with Ctrl+click, to join.
    pub people_pick: HashSet<i64>,
    pub rename_person: Option<(i64, String)>,
    pub confirm_forget_faces: bool,
    /// Photos whose file could not be found at the last look.
    pub missing: HashSet<i64>,
    pub(crate) missing_job: Option<Receiver<HashSet<i64>>>,
    /// Say what the next look finds, even when nothing changed (the user asked for it).
    missing_say: bool,
    /// The missing photo a file dialog is being asked about.
    locate_for: Option<i64>,
    missing_due: Instant,
    /// A look at the watched folders that is running, and when the next one is due.
    watch_job: Option<Receiver<Result<usize, String>>>,
    watch_due: Instant,
    /// Export window: save over the original files instead of making new ones. Off each time.
    pub export_over: bool,
    /// Photos waiting for a yes before their files are replaced.
    pub confirm_replace: Option<Vec<i64>>,
    pub new_album: Option<String>,
    pub rename_album: Option<(i64, String)>,
    pub look: (String, String, String, bool),
    pub actions: Vec<Action>,
    /// Columns in the grid as last drawn (for the arrow keys).
    pub cols: usize,
    pub scroll_to: Option<i64>,
    /// The photo open in Develop (always the one open in the viewer).
    pub dev: Option<Dev>,
    /// Copied settings.
    pub clip: Option<Edit>,
    pub user_presets: Vec<(String, Edit)>,
    pub ai: crate::assistant_ui::Ai,
    /// A file dialog open in its own thread, so the window keeps answering the system.
    pub picker: Option<(Pick, Receiver<Vec<PathBuf>>)>,
    queued_imports: Vec<PathBuf>,
    /// Keeps Glint in the shared Sedge look (webhookstudios/theme.json).
    pub follower: sedge_kit::shared::Follower,
}

impl Studio {
    pub fn new(ctx: &egui::Context) -> Self {
        Self::with_paths(ctx, Paths::get())
    }

    pub fn with_paths(ctx: &egui::Context, paths: Paths) -> Self {
        let existed = paths.config.join("settings.json").exists();
        let mut settings = Settings::load(&paths.config);
        let follower = sedge_kit::shared::Follower::new("io.github.webhookstudios.Glint", "Glint", &mut settings.theme, &mut settings.scheme, &mut settings.accent, existed);
        let opened = Catalog::open(&paths.catalog_file());
        let library_unreadable = opened.as_ref().err().map(|e| e.to_string());
        let catalog = opened.or_else(|_| Catalog::open_memory()).expect("catalog");
        let filter = Filter { sort: Sort::from_key(&settings.sort), ..Default::default() };
        glint_core::thumbs::set_raw_cache(paths.raw_cache());
        glint_core::ai::set_dir(paths.data.join("models"));
        let loader = Loader::new(ctx, paths.cache.clone());
        let mut s = Self {
            paths,
            settings,
            catalog,
            filter,
            photos: Vec::new(),
            selected: HashSet::new(),
            anchor: None,
            active: None,
            viewer: None,
            total: 0,
            folders: Vec::new(),
            years: Vec::new(),
            albums: Vec::new(),
            loader,
            import: None,
            export: None,
            sync: None,
            toast: None,
            compare: None,
            map: None,
            stack_sizes: HashMap::new(),
            open_stacks: HashSet::new(),
            undo_steps: Vec::new(),
            redo_steps: Vec::new(),
            dialog: None,
            confirm_remove: None,
            model_job: None,
            model_queue: Vec::new(),
            people: Vec::new(),
            avatars: HashMap::new(),
            face_job: None,
            face_pending: 0,
            show_single_faces: false,
            show_hidden_faces: false,
            custom_cameras: Vec::new(),
            suggestions: Vec::new(),
            suggest_off: HashSet::new(),
            face_tex: HashMap::new(),
            faces_ever: false,
            face_auto_hold: false,
            people_pick: HashSet::new(),
            rename_person: None,
            confirm_forget_faces: false,
            missing: HashSet::new(),
            missing_job: None,
            missing_say: false,
            locate_for: None,
            missing_due: Instant::now(),
            watch_job: None,
            watch_due: Instant::now(),
            export_over: false,
            confirm_replace: None,
            new_album: None,
            rename_album: None,
            look: Default::default(),
            actions: Vec::new(),
            cols: 4,
            scroll_to: None,
            dev: None,
            clip: None,
            user_presets: Vec::new(),
            ai: Default::default(),
            picker: None,
            queued_imports: Vec::new(),
            follower,
        };
        s.user_presets = std::fs::read_to_string(s.paths.config.join("presets.json")).ok().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
        s.refresh();
        if let Some(why) = library_unreadable {
            // Better a plain warning than a silently empty library that forgets everything.
            s.say(format!("Could not open your library ({why}). Nothing will be saved this time. Close other copies of Glint and start it again"));
            if let Some(t) = s.toast.as_mut() {
                t.until = Instant::now() + Duration::from_secs(30);
            }
        }
        s
    }

    pub fn save_presets(&self) {
        let _ = std::fs::create_dir_all(&self.paths.config);
        if let Ok(j) = serde_json::to_string_pretty(&self.user_presets) {
            let _ = std::fs::write(self.paths.config.join("presets.json"), j);
        }
    }

    /// Writes the open edit into the catalog (after a short pause, unless `force`), and makes
    /// the grid and viewer pictures draw again with it.
    pub fn save_dev(&mut self, force: bool) {
        let Some(dev) = &mut self.dev else { return };
        if !dev.dirty() || (!force && dev.last_change.elapsed() < Duration::from_millis(500)) {
            return;
        }
        let (id, edit) = (dev.id, dev.edit.clone());
        dev.saved = edit.clone();
        let id = self.copy_first(id);
        self.store_edit(&[id], &edit);
    }

    /// When "Edit a copy" is on and this is an original that has never been edited, makes a
    /// virtual copy and moves the open edit onto it. Returns the photo the edit belongs to.
    fn copy_first(&mut self, id: i64) -> i64 {
        if !self.settings.edit_copy {
            return id;
        }
        let Some(p) = self.photo(id) else { return id };
        if p.copy_of.is_some() || p.edit.is_some() {
            return id;
        }
        let Some(new) = self.catalog.make_copy(id) else { return id };
        self.refresh();
        let swap = |v: &mut Option<i64>| {
            if *v == Some(id) {
                *v = Some(new);
            }
        };
        swap(&mut self.viewer);
        swap(&mut self.active);
        swap(&mut self.anchor);
        swap(&mut self.scroll_to);
        if self.selected.remove(&id) {
            self.selected.insert(new);
        }
        if let Some(d) = self.dev.as_mut() {
            d.id = new;
            d.snaps = None;
        }
        self.say("Editing a copy, so the original stays as it was. Turn this off in the main menu");
        new
    }

    pub(crate) fn store_edit(&mut self, ids: &[i64], edit: &Edit) {
        self.catalog.set_edit(ids, edit);
        for id in ids {
            if let Some(i) = self.index_of(*id) {
                self.photos[i].edit = (!edit.is_default()).then(|| edit.clone());
            }
        }
        self.loader.forget(ids);
    }

    fn open_dev(&mut self, ctx: &egui::Context, id: i64) {
        self.save_dev(true);
        self.dev = self.photo(id).map(|p| Dev::open(ctx, p));
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), until: Instant::now() + Duration::from_secs(4), undo: false });
    }

    /// Like `say`, with an Undo button that stays a little longer.
    pub fn say_undoable(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), until: Instant::now() + Duration::from_secs(9), undo: true });
    }

    /// Notes what these photos' settings are now, before a change to them, so it can be undone.
    pub fn remember(&mut self, label: &str, ids: &[i64]) {
        let before: Vec<(i64, Edit)> = ids.iter().map(|id| (*id, self.current_edit(*id))).collect();
        if before.is_empty() {
            return;
        }
        self.undo_steps.push(BatchStep { label: label.to_string(), before });
        if self.undo_steps.len() > 30 {
            self.undo_steps.remove(0);
        }
        self.redo_steps.clear();
    }

    /// Sets photos' settings back to a step, and returns a step that undoes that.
    fn restore(&mut self, step: BatchStep) -> BatchStep {
        let now: Vec<(i64, Edit)> = step.before.iter().map(|(id, _)| (*id, self.current_edit(*id))).collect();
        for (id, e) in &step.before {
            self.store_edit(&[*id], e);
            if let Some(d) = self.dev.as_mut()
                && d.id == *id
            {
                d.edit = e.clone();
                d.saved = e.clone();
            }
        }
        BatchStep { label: step.label, before: now }
    }

    /// Reads the catalog again: the photos shown and the sidebar lists.
    pub fn refresh(&mut self) {
        self.photos = self.catalog.query(&self.filter);
        // Stacks: a closed stack shows only its top photo (when that photo is in the results).
        self.stack_sizes.clear();
        for p in &self.photos {
            if let Some(s) = p.stack {
                *self.stack_sizes.entry(s).or_insert(0) += 1;
            }
        }
        let tops: HashSet<i64> = self.photos.iter().filter(|p| p.stack == Some(p.id)).map(|p| p.id).collect();
        let open = &self.open_stacks;
        self.photos.retain(|p| p.stack.is_none_or(|s| s == p.id || open.contains(&s) || !tops.contains(&s)));
        if self.filter.scope == Scope::Missing {
            let gone = &self.missing;
            self.photos.retain(|p| gone.contains(&p.id));
        }
        self.people = self.catalog.people();
        let (pending, faces) = self.catalog.face_counts();
        self.face_pending = pending;
        self.faces_ever = faces > 0;
        self.suggestions = self.catalog.suggestions();
        self.custom_cameras = self.catalog.custom_cameras();
        let waiting: HashSet<i64> = self.suggestions.iter().flat_map(|s| s.faces.iter().map(|f| f.face)).collect();
        self.suggest_off.retain(|id| waiting.contains(id));
        self.face_tex.retain(|id, _| waiting.contains(id));
        let live: HashSet<i64> = self.people.iter().map(|p| p.id).collect();
        self.avatars.retain(|id, _| live.contains(id));
        self.people_pick.retain(|id| live.contains(id));
        if let Scope::Person(id) = self.filter.scope {
            if !live.contains(&id) {
                self.filter.scope = Scope::All;
                self.photos = self.catalog.query(&self.filter);
            }
        }
        self.total = self.catalog.count();
        self.folders = self.catalog.folders();
        self.years = self.catalog.years();
        self.albums = self.catalog.albums();
        let ids: HashSet<i64> = self.photos.iter().map(|p| p.id).collect();
        self.selected.retain(|id| ids.contains(id));
        if let Some(c) = self.compare.as_mut() {
            c.ids.retain(|i| ids.contains(i));
            if c.ids.len() < 2 {
                self.compare = None;
            }
        }
        if self.active.is_some_and(|a| !ids.contains(&a)) {
            self.active = self.selected.iter().next().copied();
        }
        if self.anchor.is_some_and(|a| !ids.contains(&a)) {
            self.anchor = None;
        }
    }

    pub fn index_of(&self, id: i64) -> Option<usize> {
        self.photos.iter().position(|p| p.id == id)
    }

    pub fn photo(&self, id: i64) -> Option<&Photo> {
        self.index_of(id).map(|i| &self.photos[i])
    }

    /// Photos the keys and menus act on: the selection, or the photo open in the viewer.
    pub fn targets(&self) -> Vec<i64> {
        if let Some(v) = self.viewer {
            return vec![v];
        }
        let mut ids: Vec<i64> = self.photos.iter().filter(|p| self.selected.contains(&p.id)).map(|p| p.id).collect();
        if ids.is_empty()
            && let Some(a) = self.active
        {
            ids.push(a);
        }
        ids
    }

    pub fn select_only(&mut self, id: i64) {
        self.selected.clear();
        self.selected.insert(id);
        self.anchor = Some(id);
        self.active = Some(id);
    }

    /// A Ctrl or Shift click on a filmstrip photo while developing: picks it as a place to sync to
    /// without leaving the open photo.
    pub fn click_pick(&mut self, id: i64, mods: egui::Modifiers) {
        let open = self.viewer;
        if let Some(v) = open {
            self.selected.insert(v);
        }
        self.click_select(id, mods);
        if let Some(v) = open {
            self.selected.insert(v);
            self.active = Some(v);
        }
    }

    /// A click on a cell: plain, with Ctrl/Cmd to toggle, or with Shift to select a range.
    pub fn click_select(&mut self, id: i64, mods: egui::Modifiers) {
        if mods.shift
            && let (Some(a), Some(b)) = (self.anchor.and_then(|a| self.index_of(a)), self.index_of(id))
        {
            let (lo, hi) = (a.min(b), a.max(b));
            if !mods.command {
                self.selected.clear();
            }
            for p in &self.photos[lo..=hi] {
                self.selected.insert(p.id);
            }
            self.active = Some(id);
        } else if mods.command {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
            self.anchor = Some(id);
            self.active = Some(id);
        } else {
            self.select_only(id);
        }
    }

    pub fn set_sort(&mut self, sort: Sort) {
        self.filter.sort = sort;
        self.settings.sort = sort.key().into();
        self.settings.save(&self.paths.config);
        self.refresh();
    }

    pub fn set_scope(&mut self, scope: Scope) {
        self.filter.scope = scope;
        self.viewer = None;
        self.refresh();
        self.scroll_to = self.photos.first().map(|p| p.id);
    }

    fn start_import(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.import.is_some() {
            self.say("An import is already running");
            return;
        }
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (db, cancel2, ctx2, root) = (self.paths.catalog_file(), cancel.clone(), ctx.clone(), path.clone());
        std::thread::spawn(move || {
            let r = import::import_path(&db, &root, &cancel2, |p| {
                let _ = tx.send(ImportMsg::Progress(p));
                ctx2.request_repaint();
            });
            let _ = tx.send(ImportMsg::Done(r));
            ctx2.request_repaint();
        });
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned());
        self.settings.last_import_dir = path.parent().unwrap_or(&path).to_string_lossy().into_owned();
        self.import = Some(ImportJob { rx, cancel, progress: Progress::default(), name });
    }

    /// Opens a file dialog without blocking the window: a blocked window is reported by the
    /// desktop as "not responding".
    pub fn pick(&mut self, ctx: &egui::Context, kind: Pick) {
        if self.picker.is_some() {
            return;
        }
        let start = match kind {
            Pick::ExportDir => self.settings.export.dir.clone(),
            _ => self.settings.last_import_dir.clone(),
        };
        let (tx, rx) = mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let mut d = rfd::FileDialog::new();
            if !start.is_empty() && std::path::Path::new(&start).is_dir() {
                d = d.set_directory(&start);
            }
            let got = match kind {
                Pick::ImportFolder => d.set_title("Choose a folder of photos").pick_folder().into_iter().collect(),
                Pick::ImportFiles => d.set_title("Choose photos").add_filter("Photos", &glint_core::PICTURE_EXTS.iter().chain(glint_core::RAW_EXTS).copied().collect::<Vec<_>>()).pick_files().unwrap_or_default(),
                Pick::ExportDir => d.set_title("Save exported photos to").pick_folder().into_iter().collect(),
                Pick::Watch => d.set_title("Watch a folder for new photos").pick_folder().into_iter().collect(),
                Pick::Locate => d.set_title("Where is this photo now?").add_filter("Photos", &glint_core::PICTURE_EXTS.iter().chain(glint_core::RAW_EXTS).copied().collect::<Vec<_>>()).pick_file().into_iter().collect(),
                Pick::Dng => d.set_title("Choose a DNG file from your camera").add_filter("DNG files", &["dng"]).pick_file().into_iter().collect(),
                Pick::Profile => d.set_title("Choose a color profile").add_filter("Color profiles", &["icc", "icm"]).pick_file().into_iter().collect(),
            };
            let _ = tx.send(got);
            ctx2.request_repaint();
        });
        self.picker = Some((kind, rx));
    }

    /// Takes the answer of a file dialog. Call once per frame.
    pub fn poll_picker(&mut self, ctx: &egui::Context) {
        self.start_next_import(ctx);
        let Some((kind, rx)) = &self.picker else { return };
        let kind = *kind;
        let got = match rx.try_recv() {
            Ok(g) => g,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => vec![],
        };
        self.picker = None;
        match kind {
            Pick::ImportFolder | Pick::ImportFiles => {
                self.queued_imports.extend(got);
                self.start_next_import(ctx);
            }
            Pick::ExportDir => {
                if let Some(f) = got.into_iter().next() {
                    self.settings.export.dir = f.to_string_lossy().into();
                }
            }
            Pick::Locate => {
                if let (Some(f), Some(id)) = (got.into_iter().next(), self.locate_for.take()) {
                    self.relink(id, &f);
                }
            }
            Pick::Watch => {
                if let Some(f) = got.into_iter().next() {
                    self.apply_action(ctx, Action::WatchFolder(f.to_string_lossy().into()));
                }
            }
            Pick::Dng => {
                if let Some(f) = got.into_iter().next() {
                    match glint_core::rawdev::colors_in_file(&f) {
                        Some((name, colors)) => {
                            let name = format!("Custom: {name}");
                            let json = serde_json::to_string(&colors).unwrap_or_default();
                            self.catalog.save_custom_camera(&name, &json);
                            self.custom_cameras = self.catalog.custom_cameras();
                            self.apply_action(ctx, Action::SetCameraProfile(Some((name, Some(json)))));
                        }
                        None => self.say("That file has no camera color data. Use a DNG made from your camera's RAW files"),
                    }
                }
            }
            Pick::Profile => {
                if let Some(f) = got.into_iter().next() {
                    let t = glint_core::proof::Target::File(f);
                    self.settings.proof = t.id();
                    self.settings.save(&self.paths.config);
                    if let Some(d) = self.dev.as_mut() {
                        d.proof = Some(t);
                    }
                }
            }
        }
    }

    fn start_next_import(&mut self, ctx: &egui::Context) {
        if self.import.is_none() && !self.queued_imports.is_empty() {
            let p = self.queued_imports.remove(0);
            self.start_import(ctx, p);
        }
    }

    /// Points a missing photo (and its virtual copies) at the file `new`. Other missing photos
    /// that were in the same folder are looked for, by name, in the new folder too.
    pub(crate) fn relink(&mut self, id: i64, new: &Path) {
        let Some(old) = self.photo(id).map(|p| p.path.clone()) else { return };
        let Some(p) = import::read_photo(new, 0) else {
            self.say("Glint could not read that file as a photo");
            return;
        };
        if !self.catalog.relink(&old, &p) {
            self.say("That file is already in Glint as another photo");
            return;
        }
        let mut found = 1;
        let (old_dir, new_dir) = (Path::new(&old).parent().map(Path::to_path_buf), new.parent().map(Path::to_path_buf));
        if let (Some(od), Some(nd)) = (old_dir, new_dir)
            && od != nd
        {
            let gone: HashSet<String> = self.catalog.all_files().into_iter().filter(|(i, _)| self.missing.contains(i)).map(|(_, p)| p).collect();
            for path in gone {
                let path = PathBuf::from(path);
                if path.parent() != Some(od.as_path()) {
                    continue;
                }
                let Some(name) = path.file_name() else { continue };
                let cand = nd.join(name);
                if cand.is_file()
                    && let Some(q) = import::read_photo(&cand, 0)
                    && self.catalog.relink(&path.to_string_lossy(), &q)
                {
                    found += 1;
                }
            }
        }
        // Everything that showed the old file draws again, and the missing list is made anew.
        let ids: Vec<i64> = self.catalog.ids_at_path(&p.path);
        for i in &ids {
            if let Some(q) = self.catalog.photo(*i) {
                glint_core::thumbs::forget_thumb(&self.paths.cache, &q);
            }
        }
        self.loader.forget(&ids);
        self.missing_due = Instant::now();
        self.missing.retain(|i| !ids.contains(i));
        self.refresh();
        self.say(if found > 1 { format!("Found {} in the new place", plural(found, "photo", "photos")) } else { "Found it. The photo keeps its rating and settings".to_string() });
    }

    /// Takes news from a face scan. Call once per frame.
    pub fn poll_faces(&mut self) {
        let Some(job) = &self.face_job else { return };
        let Ok(r) = job.rx.try_recv() else { return };
        self.face_job = None;
        match r {
            Ok(p) => {
                let n = self.catalog.people().iter().filter(|p| !p.hidden && p.photos > 1).count();
                self.say(if p.total == 0 { "No new photos to look at".to_string() } else { {
                    let maybe: usize = self.catalog.suggestions().iter().map(|s| s.faces.len()).sum();
                    let more = if maybe > 0 { format!(" · {} to check for people you named", plural(maybe, "face", "faces")) } else { String::new() };
                    format!("Looked at {} and found {}. {} to look through{more}", plural(p.done, "photo", "photos"), plural(p.faces, "face", "faces"), plural(n, "group", "groups"))
                } });
            }
            Err(e) => {
                self.face_auto_hold = true;
                self.say(format!("Could not look for faces: {e}"));
            }
        }
        self.refresh();
    }

    /// The small picture of a suggested face, made into a texture the first time it is needed.
    pub fn face_texture(&mut self, ctx: &egui::Context, id: i64, jpeg: &[u8]) -> Option<egui::TextureHandle> {
        if let Some(t) = self.face_tex.get(&id) {
            return Some(t.clone());
        }
        let img = image::load_from_memory(jpeg).ok()?.to_rgba8();
        let tex = ctx.load_texture(format!("maybe-{id}"), egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()), egui::TextureOptions::LINEAR);
        self.face_tex.insert(id, tex.clone());
        Some(tex)
    }

    /// Once faces have been scanned, photos added later are scanned on their own in the background.
    pub fn auto_scan_faces(&mut self) {
        if self.settings.auto_faces && self.faces_ever && self.face_pending > 0 && !self.face_auto_hold && self.face_job.is_none() && self.import.is_none() && glint_core::faces::ready() {
            self.actions.push(Action::ScanFaces);
        }
    }

    /// Settles one person's suggested faces: ticked ones join them, the rest are not them.
    fn answer_suggestions(&mut self, person: i64, reject_all: bool) {
        if let Some(s) = self.suggestions.iter().find(|s| s.person == person) {
            let (mut yes, mut no) = (Vec::new(), Vec::new());
            for f in &s.faces {
                if reject_all || self.suggest_off.contains(&f.face) {
                    no.push(f.face);
                } else {
                    yes.push(f.face);
                }
            }
            let name = s.name.clone();
            self.catalog.answer_suggestions(person, &yes, &no);
            self.say(if yes.is_empty() { "Left them out".to_string() } else { format!("Added {} to {name}", plural(yes.len(), "face", "faces")) });
        }
        self.refresh();
    }

    /// The small picture of a person's face, made into a texture the first time it is needed.
    pub fn avatar(&mut self, ctx: &egui::Context, id: i64) -> Option<egui::TextureHandle> {
        let p = self.people.iter().find(|p| p.id == id)?;
        if let Some((n, t)) = self.avatars.get(&id) {
            if *n == p.avatar.len() {
                return Some(t.clone());
            }
        }
        let img = image::load_from_memory(&p.avatar).ok()?.to_rgba8();
        let tex = ctx.load_texture(format!("face-{id}"), egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()), egui::TextureOptions::LINEAR);
        self.avatars.insert(id, (p.avatar.len(), tex.clone()));
        Some(tex)
    }

    /// Takes news from a model download. Call once per frame.
    pub fn poll_models(&mut self) {
        let Some(job) = &self.model_job else { return };
        let Ok(r) = job.rx.try_recv() else { return };
        let (index, name) = (job.index, glint_core::ai::ALL.get(job.index).map(|m| m.label.to_lowercase()).unwrap_or_default());
        self.model_job = None;
        let next = if r.is_ok() && !self.model_queue.is_empty() { Some(self.model_queue.remove(0)) } else { None };
        if r.is_err() {
            self.model_queue.clear();
        }
        match r {
            Ok(()) => {
                if let Some(n) = next {
                    self.actions.push(Action::GetModel(n));
                } else if glint_core::ai::ALL.get(index).is_some_and(|m| m.id.starts_with("face")) {
                    if glint_core::faces::ready() {
                        self.say("Face grouping is ready. Press Look for faces in the sidebar");
                    }
                } else {
                    self.say(format!("The {name} is ready. Masks that look for it use it now"));
                    if let Some(d) = self.dev.as_mut() {
                        d.redraw();
                    }
                }
            }
            Err(e) => self.say(format!("Could not get the {name}: {e}")),
        }
    }

    /// Looks (in the background) for photos whose files are gone: when Glint starts, then once a
    /// minute, and when asked. Nothing is removed; they are only marked.
    #[cfg(test)]
    pub fn missing_job_done(&self) -> bool {
        self.missing_job.is_none()
    }

    pub fn poll_missing(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.missing_job {
            match rx.try_recv() {
                Ok(found) => {
                    self.missing_job = None;
                    self.missing_due = Instant::now() + MISSING_EVERY;
                    let changed = found != self.missing;
                    self.missing = found;
                    if changed {
                        self.refresh();
                    }
                    if std::mem::take(&mut self.missing_say) {
                        self.say(if self.missing.is_empty() { "All files are where Glint expects them".to_string() } else { format!("{} missing. Right-click Missing files in the sidebar to remove them from Glint", plural(self.missing.len(), "file is", "files are")) });
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.missing_job = None;
                    self.missing_due = Instant::now() + MISSING_EVERY;
                }
            }
        }
        ctx.request_repaint_after(MISSING_EVERY);
        if Instant::now() < self.missing_due {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (db, ctx2) = (self.paths.catalog_file(), ctx.clone());
        std::thread::spawn(move || {
            let files = glint_core::catalog::Catalog::open(&db).map(|c| c.all_files()).unwrap_or_default();
            let mut gone = HashSet::new();
            let mut seen: HashMap<String, bool> = HashMap::new();
            for (id, path) in files {
                let here = *seen.entry(path.clone()).or_insert_with(|| Path::new(&path).exists());
                if !here {
                    gone.insert(id);
                }
            }
            let _ = tx.send(gone);
            ctx2.request_repaint();
        });
        self.missing_job = Some(rx);
    }

    /// Makes the next look at the watched folders happen now (for tests).
    #[cfg(test)]
    pub fn watch_due_now(&mut self) {
        self.watch_due = Instant::now();
    }

    /// Looks in the watched folders every little while and brings in new photos. Call once per
    /// frame. Waits while an import or export is running.
    pub fn poll_watch(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.watch_job {
            match rx.try_recv() {
                Ok(r) => {
                    self.watch_job = None;
                    self.watch_due = Instant::now() + WATCH_EVERY;
                    if let Ok(n) = r
                        && n > 0
                    {
                        self.refresh();
                        self.say(format!("Added {} from watched folders", plural(n, "new photo", "new photos")));
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.watch_job = None;
                    self.watch_due = Instant::now() + WATCH_EVERY;
                }
            }
        }
        if self.settings.watched.is_empty() {
            return;
        }
        ctx.request_repaint_after(WATCH_EVERY);
        if Instant::now() < self.watch_due || self.import.is_some() || self.watch_job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (db, roots, ctx2) = (self.paths.catalog_file(), self.settings.watched.iter().map(PathBuf::from).collect::<Vec<_>>(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(import::import_new(&db, &roots));
            ctx2.request_repaint();
        });
        self.watch_job = Some(rx);
    }

    /// Takes news from a running import. Call once per frame.
    pub fn poll_import(&mut self) {
        let Some(job) = &mut self.import else { return };
        let mut finished = None;
        while let Ok(m) = job.rx.try_recv() {
            match m {
                ImportMsg::Progress(p) => job.progress = p,
                ImportMsg::Done(r) => finished = Some(r),
            }
        }
        let live = job.progress.added;
        if let Some(r) = finished {
            self.import = None;
            match r {
                Ok(s) => {
                    let mut text = if s.added == 0 { "No new photos found".to_string() } else { format!("Added {}", plural(s.added, "photo", "photos")) };
                    if s.known > 0 {
                        text += &format!(" · {} already in your library", s.known);
                    }
                    if s.failed > 0 {
                        text += &format!(" · {} could not be read", s.failed);
                    }
                    if s.cancelled {
                        text += " · stopped early";
                    }
                    self.say(text);
                    if s.added > 0 {
                        self.face_auto_hold = false;
                        self.filter.scope = Scope::LastImport;
                        self.filter.text.clear();
                    }
                }
                Err(e) => self.say(format!("Import failed: {e}")),
            }
            self.refresh();
            self.scroll_to = self.photos.first().map(|p| p.id);
        } else if live > 0 && self.total != self.catalog.count() && live % 48 == 0 {
            self.refresh();
        }
    }

    fn start_export(&mut self, ctx: &egui::Context, ids: Vec<i64>, sheet: bool) {
        if self.export.is_some() {
            self.say("An export is already running");
            return;
        }
        self.save_dev(true);
        let photos: Vec<Photo> = self.photos.iter().filter(|p| ids.contains(&p.id)).cloned().collect();
        if photos.is_empty() {
            return;
        }
        self.settings.save(&self.paths.config);
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (cancel2, ctx2, set, sh) = (cancel.clone(), ctx.clone(), self.settings.export.clone(), self.settings.sheet.clone());
        let what = if sheet { "contact sheet".to_string() } else { plural(photos.len(), "photo", "photos") };
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let ctx3 = ctx2.clone();
            let progress = move |p| {
                let _ = tx2.send(ExportMsg::Progress(p));
                ctx3.request_repaint();
            };
            let r = if sheet {
                export::contact_sheets(&photos, &sh, &set, &cancel2, progress).map(|files| export::Summary { cancelled: cancel2.load(Ordering::Relaxed), files, failed: 0 })
            } else {
                Ok(export::export_batch(&photos, &set, &cancel2, progress))
            };
            let _ = tx.send(ExportMsg::Done(r));
            ctx2.request_repaint();
        });
        self.dialog = None;
        self.export = Some(ExportJob { rx, cancel, progress: export::Progress::default(), what, over: Vec::new() });
    }

    /// Saves the edited pictures over the photos' own files (the old files are kept first).
    fn start_replace(&mut self, ctx: &egui::Context, ids: Vec<i64>) {
        if self.export.is_some() {
            self.say("An export is already running");
            return;
        }
        self.save_dev(true);
        // One file once, even when an original and its copies are all selected: take the one with an edit.
        let mut photos: Vec<Photo> = Vec::new();
        for p in self.photos.iter().filter(|p| ids.contains(&p.id)) {
            match photos.iter().position(|q| q.path == p.path) {
                Some(i) if photos[i].edit.is_none() && p.edit.is_some() => photos[i] = p.clone(),
                Some(_) => {}
                None => photos.push(p.clone()),
            }
        }
        if photos.is_empty() {
            return;
        }
        let over: Vec<i64> = photos.iter().map(|p| p.id).collect();
        let backup = self.paths.data.join("replaced originals");
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (cancel2, ctx2) = (cancel.clone(), ctx.clone());
        let what = plural(photos.len(), "original", "originals");
        std::thread::spawn(move || {
            let (tx2, ctx3) = (tx.clone(), ctx2.clone());
            let progress = move |p| {
                let _ = tx2.send(ExportMsg::Progress(p));
                ctx3.request_repaint();
            };
            let r = export::replace_batch(&photos, &backup, &cancel2, progress);
            let _ = tx.send(ExportMsg::Done(Ok(r)));
            ctx2.request_repaint();
        });
        self.dialog = None;
        self.export = Some(ExportJob { rx, cancel, progress: export::Progress::default(), what, over });
    }

    /// After a file was rewritten: its entries show the new file, and the edit (now part of
    /// the picture) is cleared on the photo that was saved.
    fn finish_replace(&mut self, id: i64, path: &Path) {
        let key = path.to_string_lossy().into_owned();
        let (size, mtime) = std::fs::metadata(path).map(|m| (m.len() as i64, m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0))).unwrap_or((0, 0));
        let (w, h) = image::image_dimensions(path).unwrap_or((0, 0));
        self.catalog.refresh_file(&key, size, mtime, w, h);
        self.catalog.set_edit(&[id], &Edit::default());
        // Every entry on this file draws again.
        let ids = self.catalog.ids_at_path(&key);
        for i in &ids {
            if let Some(p) = self.catalog.photo(*i) {
                glint_core::thumbs::forget_thumb(&self.paths.cache, &p);
            }
        }
        self.loader.forget(&ids);
    }

    /// Takes news from a running export. Call once per frame.
    pub fn poll_export(&mut self) {
        let Some(job) = &mut self.export else { return };
        let mut finished = None;
        while let Ok(m) = job.rx.try_recv() {
            match m {
                ExportMsg::Progress(p) => job.progress = p,
                ExportMsg::Done(r) => finished = Some(r),
            }
        }
        let Some(r) = finished else { return };
        let over = self.export.take().map(|j| j.over).unwrap_or_default();
        match r {
            Ok(sum) if !over.is_empty() => {
                for id in &over {
                    if let Some(path) = self.photo(*id).map(|p| p.path.clone()).filter(|p| sum.files.iter().any(|f| f.to_string_lossy() == p.as_str())) {
                        self.finish_replace(*id, Path::new(&path));
                    }
                }
                self.refresh();
                let mut text = if sum.files.is_empty() { "No originals were replaced".to_string() } else { format!("Saved over {}. The old files are kept in Glint's replaced originals folder", plural(sum.files.len(), "original", "originals")) };
                if sum.failed > 0 {
                    text += &format!(" · {} skipped (RAW, HEIC, other formats or nothing to save)", sum.failed);
                }
                self.say(text);
            }
            Ok(sum) => {
                let mut text = if sum.files.is_empty() { "Nothing was exported".to_string() } else { format!("Exported {} to {}", plural(sum.files.len(), "file", "files"), self.settings.export.dir) };
                if sum.failed > 0 {
                    text += &format!(" · {} could not be made", sum.failed);
                }
                if sum.cancelled {
                    text += " · stopped early";
                }
                self.say(text);
            }
            Err(e) => self.say(format!("Export failed: {e}")),
        }
    }

    /// The photo to sync from and the photos to sync onto: the open photo and the rest of the
    /// selection, or in the grid the photo clicked last and the rest of the selection.
    pub fn sync_pair(&self) -> Option<(i64, Vec<i64>)> {
        let from = match self.viewer {
            Some(v) => v,
            None => self.active.filter(|a| self.selected.contains(a))?,
        };
        let to: Vec<i64> = self.photos.iter().filter(|p| self.selected.contains(&p.id) && p.id != from).map(|p| p.id).collect();
        (!to.is_empty()).then_some((from, to))
    }

    /// The saved or open edit of a photo.
    fn current_edit(&self, id: i64) -> Edit {
        match (&self.dev, self.viewer) {
            (Some(d), Some(v)) if v == id => d.edit.clone(),
            _ => self.photo(id).and_then(|p| p.edit.clone()).unwrap_or_default(),
        }
    }

    /// Puts the chosen groups of one photo's settings on others, optionally evening out how
    /// bright they look.
    fn sync(&mut self, ctx: &egui::Context, from: i64, to: Vec<i64>, parts: glint_core::develop::PasteParts, even: bool) {
        let src = self.current_edit(from);
        if !even {
            self.remember("Sync", &to);
            for id in &to {
                let cur = self.current_edit(*id);
                self.store_edit(&[*id], &cur.paste_parts(&src, &parts));
            }
            self.say_undoable(format!("Synced settings onto {}", plural(to.len(), "photo", "photos")));
            return;
        }
        let Some(src_photo) = self.photo(from).cloned() else { return };
        let targets: Vec<(Photo, Edit)> = to.iter().filter_map(|id| self.photo(*id).cloned().map(|p| { let e = self.current_edit(*id); (p, e) })).collect();
        let total = targets.len();
        let (tx, rx) = mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            use glint_core::develop::{exposure_to_match, median_brightness, render};
            let want = glint_core::thumbs::load_oriented(&src_photo, 512).map(|b| median_brightness(&render(&b, &src)));
            let mut out = Vec::new();
            for (i, (p, cur)) in targets.into_iter().enumerate() {
                let mut e = cur.paste_parts(&src, &parts);
                if let (Some(w), Some(b)) = (want, glint_core::thumbs::load_oriented(&p, 512)) {
                    e.exposure = exposure_to_match(&b, &e, w);
                }
                out.push((p.id, e));
                let _ = tx.send(SyncMsg::Progress(i + 1));
                ctx2.request_repaint();
            }
            let _ = tx.send(SyncMsg::Done(out));
            ctx2.request_repaint();
        });
        self.sync = Some(SyncJob { rx, done: 0, total });
    }

    /// Takes news from a running sync. Call once per frame.
    pub fn poll_sync(&mut self) {
        let Some(job) = &mut self.sync else { return };
        let mut finished = None;
        while let Ok(m) = job.rx.try_recv() {
            match m {
                SyncMsg::Progress(n) => job.done = n,
                SyncMsg::Done(v) => finished = Some(v),
            }
        }
        let Some(results) = finished else { return };
        self.sync = None;
        let n = results.len();
        let ids: Vec<i64> = results.iter().map(|(id, _)| *id).collect();
        self.remember("Sync", &ids);
        for (id, e) in results {
            self.store_edit(&[id], &e);
        }
        self.say_undoable(format!("Synced settings onto {} and matched their brightness", plural(n, "photo", "photos")));
    }

    /// Puts the copied settings (the chosen groups) on the selected photos.
    fn paste(&mut self, parts: &glint_core::develop::PasteParts) {
        let Some(clip) = self.clip.clone() else {
            self.say("Copy settings from a photo first");
            return;
        };
        let ids = self.targets();
        self.remember("Paste", &ids);
        for id in &ids {
            let cur = self.photo(*id).and_then(|p| p.edit.clone()).unwrap_or_default();
            self.store_edit(&[*id], &cur.paste_parts(&clip, parts));
        }
        if let (Some(d), Some(v)) = (self.dev.as_mut(), self.viewer)
            && ids.contains(&v)
        {
            // Like a slider change, so it can be undone.
            d.undo.push(d.edit.clone());
            d.redo.clear();
            d.edit = d.edit.paste_parts(&clip, parts);
            d.saved = d.edit.clone();
        }
        self.say_undoable(format!("Pasted settings on {}", plural(ids.len(), "photo", "photos")));
    }

    pub fn apply_action(&mut self, ctx: &egui::Context, a: Action) {
        match a {
            Action::PickFolder => self.pick(ctx, Pick::ImportFolder),
            Action::PickFiles => self.pick(ctx, Pick::ImportFiles),
            Action::Import(p) => self.start_import(ctx, p),
            Action::CancelImport => {
                if let Some(j) = &self.import {
                    j.cancel.store(true, Ordering::Relaxed);
                }
            }
            Action::SetScope(s) => self.set_scope(s),
            Action::Open(id) => {
                self.map = None;
                self.select_only(id);
                self.viewer = Some(id);
                self.scroll_to = Some(id);
            }
            Action::CloseViewer => {
                self.save_dev(true);
                self.dev = None;
                if let Some(v) = self.viewer.take() {
                    self.scroll_to = Some(v);
                }
            }
            Action::Step(d) => {
                if let Some(i) = self.viewer.and_then(|v| self.index_of(v)) {
                    let n = (i as i32 + d).clamp(0, self.photos.len() as i32 - 1) as usize;
                    let id = self.photos[n].id;
                    self.viewer = Some(id);
                    self.select_only(id);
                    if self.dev.is_some() {
                        self.open_dev(ctx, id);
                    }
                }
            }
            Action::Develop(id) if self.missing.contains(&id) => {
                self.say("This photo's file is missing, so it cannot be edited. Its settings are kept");
            }
            Action::Develop(id) => {
                self.map = None;
                self.select_only(id);
                self.viewer = Some(id);
                self.scroll_to = Some(id);
                self.open_dev(ctx, id);
            }
            Action::LeaveDevelop => {
                self.save_dev(true);
                self.dev = None;
            }
            Action::CopyEdit => {
                let src = self.dev.as_ref().map(|d| d.edit.clone()).or_else(|| self.active.and_then(|a| self.photo(a)).map(|p| p.edit.clone().unwrap_or_default()));
                if let Some(e) = src {
                    self.clip = Some(e);
                    self.say("Settings copied");
                }
            }
            Action::PasteEdit => self.paste(&glint_core::develop::PasteParts::default()),
            Action::OpenPaste => {
                if self.clip.is_none() {
                    self.say("Copy settings from a photo first");
                } else if self.targets().is_empty() {
                    self.say("Select a photo to paste onto");
                } else {
                    self.dialog = Some(Dialog::Paste);
                }
            }
            Action::PasteChosen => {
                let parts = self.settings.paste.clone();
                self.settings.save(&self.paths.config);
                self.dialog = None;
                self.paste(&parts);
            }
            Action::OpenSync => {
                if self.sync.is_some() {
                    self.say("Still syncing");
                } else if let Some((from, to)) = self.sync_pair() {
                    self.dialog = Some(Dialog::Sync { from, to });
                } else if self.viewer.is_some() {
                    self.say("Ctrl+click other photos in the strip below to pick where to sync to");
                } else {
                    self.say("Select two or more photos. The one you clicked last is synced onto the rest");
                }
            }
            Action::SyncChosen => {
                let (parts, even) = (self.settings.sync.clone(), self.settings.sync_match);
                self.settings.save(&self.paths.config);
                if let Some(Dialog::Sync { from, to }) = self.dialog.take() {
                    self.sync(ctx, from, to, parts, even);
                }
            }
            Action::ResetEdits => {
                let ids = self.targets();
                self.remember("Reset", &ids);
                self.store_edit(&ids, &Edit::default());
                if let (Some(d), Some(v)) = (self.dev.as_mut(), self.viewer)
                    && ids.contains(&v)
                {
                    d.edit = Edit::default();
                    d.saved = Edit::default();
                }
                self.say_undoable(format!("Reset {}", plural(ids.len(), "photo", "photos")));
            }
            Action::OpenExport => {
                let ids = self.targets();
                if ids.is_empty() {
                    self.say("Select a photo to export");
                } else {
                    self.save_dev(true);
                    self.export_over = false;
                    self.dialog = Some(Dialog::Export { ids, sheet: false });
                }
            }
            Action::StartExport => {
                if let Some(Dialog::Export { ids, sheet }) = &self.dialog {
                    let (ids, sheet) = (ids.clone(), *sheet);
                    self.start_export(ctx, ids, sheet);
                }
            }
            Action::AddCameraFromDng => self.pick(ctx, Pick::Dng),
            Action::ForgetCustomCamera(name) => {
                self.catalog.delete_custom_camera(&name);
                self.custom_cameras = self.catalog.custom_cameras();
            }
            Action::ChooseProfile => self.pick(ctx, Pick::Profile),
            Action::PickWatch => self.pick(ctx, Pick::Watch),
            Action::GetModel(i) => {
                let Some(m) = glint_core::ai::ALL.get(i).copied() else { return };
                if self.model_job.is_some() {
                    self.say("A download is already running");
                } else if glint_core::ai::installed(m) {
                    self.say(format!("{} is already installed", m.label));
                } else {
                    let (tx, rx) = mpsc::channel();
                    let progress = Arc::new(std::sync::atomic::AtomicU64::new(0));
                    let cancel = Arc::new(AtomicBool::new(false));
                    let (p2, c2, ctx2) = (progress.clone(), cancel.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let r = glint_core::ai::download(m, &c2, |done, _| {
                            p2.store(done, Ordering::Relaxed);
                            ctx2.request_repaint();
                        });
                        let _ = tx.send(r);
                        ctx2.request_repaint();
                    });
                    self.model_job = Some(ModelJob { rx, progress, cancel, index: i, total: m.size });
                    self.say(format!("Downloading the {} ({:.1} MB)", m.label.to_lowercase(), m.size as f32 / 1_000_000.0));
                }
            }
            Action::RemoveModel(i) => {
                if let Some(m) = glint_core::ai::ALL.get(i).copied() {
                    glint_core::ai::remove(m);
                    self.say(format!("Removed the {}. Masks use the picture-based finder again", m.label.to_lowercase()));
                    if let Some(d) = self.dev.as_mut() {
                        d.redraw();
                    }
                }
            }
            Action::GetModels(list) => {
                let mut todo: Vec<usize> = list.into_iter().filter(|i| glint_core::ai::ALL.get(*i).is_some_and(|m| !glint_core::ai::installed(m))).collect();
                if todo.is_empty() {
                    self.say("Already installed");
                } else {
                    let first = todo.remove(0);
                    self.model_queue = todo;
                    self.actions.push(Action::GetModel(first));
                }
            }
            Action::ScanFaces => {
                if self.face_job.is_some() {
                    self.say("Already looking for faces");
                } else if !glint_core::faces::ready() {
                    self.say("The face models are not downloaded yet");
                } else {
                    let (tx, rx) = mpsc::channel();
                    let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                    let total = Arc::new(std::sync::atomic::AtomicUsize::new(self.face_pending.max(1) as usize));
                    let cancel = Arc::new(AtomicBool::new(false));
                    let (d2, t2, c2, ctx2, file) = (done.clone(), total.clone(), cancel.clone(), ctx.clone(), self.paths.catalog_file());
                    std::thread::spawn(move || {
                        let r = glint_core::faces::scan(&file, &c2, |p| {
                            d2.store(p.done, Ordering::Relaxed);
                            t2.store(p.total.max(1), Ordering::Relaxed);
                            ctx2.request_repaint();
                        });
                        let _ = tx.send(r);
                        ctx2.request_repaint();
                    });
                    self.face_job = Some(FaceJob { rx, done, total, cancel });
                }
            }
            Action::CancelFaces => {
                if let Some(j) = &self.face_job {
                    j.cancel.store(true, Ordering::Relaxed);
                }
                self.face_auto_hold = true;
            }
            Action::RenamePerson(id, name) => {
                self.catalog.rename_person(id, &name);
                self.refresh();
            }
            Action::MergePeople(from, into) => {
                self.catalog.merge_people(from, into);
                if self.filter.scope == Scope::Person(from) {
                    self.filter.scope = Scope::Person(into);
                }
                self.say("Joined the two groups");
                self.refresh();
            }
            Action::JoinPeople(ids) => {
                let mut all: Vec<&glint_core::faces::Person> = self.people.iter().filter(|p| ids.contains(&p.id)).collect();
                // Keep the group that already has a name (the biggest of those), else the biggest.
                all.sort_by_key(|p| (p.name.is_empty(), std::cmp::Reverse(p.photos)));
                if let Some(target) = all.first().map(|p| p.id) {
                    let others: Vec<i64> = all.iter().skip(1).map(|p| p.id).collect();
                    for o in &others {
                        self.catalog.merge_people(*o, target);
                    }
                    if matches!(self.filter.scope, Scope::Person(p) if others.contains(&p)) {
                        self.filter.scope = Scope::Person(target);
                    }
                    self.say(format!("Joined {} into one", plural(others.len() + 1, "group", "groups")));
                }
                self.people_pick.clear();
                self.refresh();
            }
            Action::HidePerson(id, hidden) => {
                self.catalog.hide_person(id, hidden);
                if hidden && self.filter.scope == Scope::Person(id) {
                    self.filter.scope = Scope::All;
                }
                self.say(if hidden { "Hidden. Show hidden groups from the People heading to bring it back" } else { "Shown again" });
                self.refresh();
            }
            Action::NotThisPerson(photo, person) => {
                self.catalog.not_this_person(photo, person);
                self.refresh();
            }
            Action::SetCameraProfile(pick) => {
                let (choice, colors) = match pick {
                    Some((c, j)) => (Some(c), j),
                    None => (None, None),
                };
                let Some(id) = self.dev.as_ref().map(|d| d.id) else { return };
                let Some(path) = self.photo(id).map(|p| p.path.clone()) else { return };
                self.save_dev(true);
                self.catalog.set_camera_profile(&path, choice.as_deref(), colors.as_deref());
                // Everything that shows this file draws again with the new colour.
                let ids = self.catalog.ids_at_path(&path);
                for i in &ids {
                    if let Some(p) = self.catalog.photo(*i) {
                        glint_core::thumbs::forget_thumb(&self.paths.cache, &p);
                    }
                }
                self.loader.forget(&ids);
                self.refresh();
                self.open_dev(ctx, id);
                self.say(match choice {
                    Some(c) => format!("Colors now follow the {c}"),
                    None => "Colors are automatic again".to_string(),
                });
            }
            Action::SetAutoFaces(on) => {
                self.settings.auto_faces = on;
                self.settings.save(&self.paths.config);
                self.face_auto_hold = false;
            }
            Action::AnswerSuggestions(person) => self.answer_suggestions(person, false),
            Action::RejectSuggestions(person) => self.answer_suggestions(person, true),
            Action::SetPeopleMin(n) => {
                self.settings.people_min = n;
                self.settings.save(&self.paths.config);
            }
            Action::SetPeopleSort(how) => {
                self.settings.people_sort = how;
                self.settings.save(&self.paths.config);
            }
            Action::AskForgetFaces => self.confirm_forget_faces = true,
            Action::ForgetFaces => {
                self.confirm_forget_faces = false;
                self.catalog.forget_faces();
                if matches!(self.filter.scope, Scope::Person(_)) {
                    self.filter.scope = Scope::All;
                }
                self.say("Forgot all faces and names. Look for faces again to start over");
                self.refresh();
            }
            Action::CancelModel => {
                if let Some(j) = &self.model_job {
                    j.cancel.store(true, Ordering::Relaxed);
                }
            }
            Action::Locate(id) => {
                if self.picker.is_none() {
                    self.locate_for = Some(id);
                    self.pick(ctx, Pick::Locate);
                }
            }
            Action::CheckMissing => {
                self.missing_due = Instant::now();
                self.missing_say = true;
            }
            Action::AskRemoveMissing => {
                if self.missing.is_empty() {
                    self.say("No missing files found");
                } else {
                    self.confirm_remove = Some(self.missing.iter().copied().collect());
                }
            }
            Action::WatchFolder(dir) => {
                if !self.settings.watched.contains(&dir) {
                    self.settings.watched.push(dir.clone());
                    self.settings.save(&self.paths.config);
                }
                self.watch_due = Instant::now();
                self.say(format!("Watching {} for new photos", Path::new(&dir).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(dir)));
            }
            Action::UnwatchFolder(dir) => {
                self.settings.watched.retain(|d| *d != dir);
                self.settings.save(&self.paths.config);
                self.say("Stopped watching that folder. Photos already in Glint stay");
            }
            Action::AskReplace => {
                if let Some(Dialog::Export { ids, .. }) = &self.dialog {
                    self.confirm_replace = Some(ids.clone());
                }
            }
            Action::StartReplace => {
                if let Some(ids) = self.confirm_replace.take() {
                    self.start_replace(ctx, ids);
                }
            }
            Action::CancelExport => {
                if let Some(j) = &self.export {
                    j.cancel.store(true, Ordering::Relaxed);
                }
            }
            Action::UndoBatch => match self.undo_steps.pop() {
                Some(step) => {
                    let n = step.before.len();
                    let redo = self.restore(step);
                    let text = format!("Undid {} on {}", redo.label.to_lowercase(), plural(n, "photo", "photos"));
                    self.redo_steps.push(redo);
                    self.say(text);
                }
                None => self.say("Nothing to undo"),
            },
            Action::RedoBatch => match self.redo_steps.pop() {
                Some(step) => {
                    let n = step.before.len();
                    let undo = self.restore(step);
                    let text = format!("Did {} again on {}", undo.label.to_lowercase(), plural(n, "photo", "photos"));
                    self.undo_steps.push(undo);
                    self.say(text);
                }
                None => self.say("Nothing to redo"),
            },
            Action::StackSelected => {
                let ids: Vec<i64> = self.photos.iter().filter(|p| self.selected.contains(&p.id)).map(|p| p.id).collect();
                match self.catalog.stack(&ids) {
                    Some(top) => {
                        self.open_stacks.remove(&top);
                        self.refresh();
                        self.select_only(top);
                        self.say(format!("Stacked {}. Click the number on the photo to open or close the stack", plural(ids.len(), "photo", "photos")));
                    }
                    None => self.say("Select two or more photos to stack"),
                }
            }
            Action::Unstack => {
                let ids: Vec<i64> = self.all_in_stacks(&self.targets());
                self.catalog.unstack(&ids);
                self.refresh();
                self.say("Unstacked");
            }
            Action::ToggleStack(top) => {
                if !self.open_stacks.remove(&top) {
                    self.open_stacks.insert(top);
                }
                let hidden = self.active.is_some_and(|a| self.photo(a).is_some_and(|p| p.stack == Some(top) && p.id != top));
                self.refresh();
                if hidden && self.index_of(top).is_some() {
                    self.select_only(top);
                }
            }
            Action::MakeStackTop(id) => {
                self.catalog.make_stack_top(id);
                self.open_stacks.remove(&id);
                self.refresh();
                self.select_only(id);
            }
            Action::AutoStack => {
                let mut pool: Vec<Photo> = self.photos.iter().filter(|p| self.selected.contains(&p.id)).cloned().collect();
                if pool.len() < 2 {
                    pool = self.catalog.query(&self.filter);
                }
                let n = self.catalog.auto_stack(&pool, 2);
                self.refresh();
                self.say(if n == 0 { "No bursts found (shots within 2 seconds of each other)".to_string() } else { format!("Made {} from bursts", plural(n, "stack", "stacks")) });
            }
            Action::OpenCompare => {
                let mut ids: Vec<i64> = self.photos.iter().filter(|p| self.selected.contains(&p.id)).map(|p| p.id).collect();
                if ids.len() < 2 {
                    self.say("Select two to four photos to compare (Ctrl+click)");
                } else {
                    if ids.len() > crate::compare::MAX {
                        ids.truncate(crate::compare::MAX);
                        self.say(format!("Compare shows {} at a time. Showing the first {}", crate::compare::MAX, crate::compare::MAX));
                    }
                    self.save_dev(true);
                    self.dev = None;
                    self.viewer = None;
                    self.select_only(ids[0]);
                    self.map = None;
                    self.compare = Some(crate::compare::CompareView::new(ids));
                }
            }
            Action::OpenSurvey => {
                let mut ids: Vec<i64> = self.photos.iter().filter(|p| self.selected.contains(&p.id)).map(|p| p.id).collect();
                if ids.len() < 2 {
                    self.say("Select the photos to survey first (Ctrl+A for all shown)");
                } else {
                    if ids.len() > crate::compare::SURVEY_MAX {
                        ids.truncate(crate::compare::SURVEY_MAX);
                        self.say(format!("A survey shows {} at a time. Showing the first {}", crate::compare::SURVEY_MAX, crate::compare::SURVEY_MAX));
                    }
                    self.save_dev(true);
                    self.dev = None;
                    self.viewer = None;
                    self.select_only(ids[0]);
                    self.map = None;
                    self.compare = Some(crate::compare::CompareView::survey(ids));
                }
            }
            Action::OpenMap => {
                self.save_dev(true);
                self.dev = None;
                self.viewer = None;
                self.compare = None;
                self.map = Some(crate::map::MapView::new());
            }
            Action::CloseMap => {
                if self.map.take().is_some() {
                    self.scroll_to = self.active;
                }
            }
            Action::CloseCompare => {
                if let Some(c) = self.compare.take() {
                    self.selected = c.ids.iter().copied().filter(|i| self.index_of(*i).is_some()).collect();
                    self.scroll_to = self.active;
                }
            }
            Action::KeepOnly(keep) => {
                if let Some(c) = self.compare.take() {
                    let others: Vec<i64> = c.ids.iter().copied().filter(|i| *i != keep).collect();
                    self.catalog.set_flag(&[keep], 1);
                    self.catalog.set_flag(&others, -1);
                    self.refresh();
                    self.select_only(keep);
                    self.scroll_to = Some(keep);
                    self.say(format!("Kept one and rejected {}. Rejected photos are hidden; the Rejected filter shows them", plural(others.len(), "other", "others")));
                }
            }
            Action::MakeCopy => {
                self.save_dev(true);
                let ids = self.targets();
                let made: Vec<i64> = ids.iter().filter_map(|id| self.catalog.make_copy(*id)).collect();
                if made.is_empty() {
                    self.say("Select a photo to make a virtual copy of");
                } else {
                    self.refresh();
                    if self.viewer.is_none() {
                        self.selected = made.iter().copied().collect();
                        self.active = made.last().copied();
                        self.anchor = self.active;
                        self.scroll_to = self.active;
                    }
                    self.say(if made.len() == 1 { "Made a virtual copy. It has its own settings; the file is shared".to_string() } else { format!("Made {} virtual copies", made.len()) });
                }
            }
            Action::Rate(r) => self.edit(|c, ids| c.set_rating(ids, r)),
            Action::Flag(f) => self.edit(|c, ids| c.set_flag(ids, f)),
            Action::Label(l) => self.edit(|c, ids| c.set_label(ids, l)),
            Action::AddToAlbum(album) => {
                let ids = self.targets();
                self.catalog.add_to_album(album, &ids);
                let name = self.albums.iter().find(|a| a.0 == album).map(|a| a.1.clone()).unwrap_or_default();
                self.say(format!("Added {} to {name}", plural(ids.len(), "photo", "photos")));
                self.refresh();
            }
            Action::NewAlbumWith(name) => {
                if let Some(album) = self.catalog.create_album(&name) {
                    let ids = self.targets();
                    if !ids.is_empty() {
                        self.catalog.add_to_album(album, &ids);
                    }
                    self.say(format!("Album “{}” ready", name.trim()));
                    self.refresh();
                }
            }
            Action::RemoveFromAlbum(album) => {
                let ids = self.targets();
                self.catalog.remove_from_album(album, &ids);
                self.refresh();
            }
            Action::AskRemove => {
                let ids = self.targets();
                // A closed stack goes as a whole.
                let closed: Vec<i64> = ids.iter().copied().filter(|i| self.stack_sizes.get(i).is_some_and(|n| *n > 1) && !self.open_stacks.contains(i)).collect();
                let mut ids = ids;
                if !closed.is_empty() {
                    for p in self.catalog.query(&self.filter) {
                        if p.stack.is_some_and(|s| closed.contains(&s)) && !ids.contains(&p.id) {
                            ids.push(p.id);
                        }
                    }
                }
                if !ids.is_empty() {
                    self.confirm_remove = Some(ids);
                }
            }
            Action::ConfirmRemove => {
                if let Some(ids) = self.confirm_remove.take() {
                    let next = self.neighbor_after(&ids);
                    self.catalog.remove(&ids);
                    self.loader.forget(&ids);
                    let all_gone = ids.iter().all(|i| self.missing.contains(i));
                    self.say(if all_gone { format!("Removed {} whose files were missing", plural(ids.len(), "photo", "photos")) } else { format!("Removed {} from Glint. The files are still on your computer.", plural(ids.len(), "photo", "photos")) });
                    let live: HashSet<i64> = self.catalog.all_files().into_iter().map(|f| f.0).collect();
                    self.missing.retain(|i| live.contains(i));
                    if self.missing.is_empty() && self.filter.scope == Scope::Missing {
                        self.filter.scope = Scope::All;
                    }
                    self.refresh_keeping_viewer(next);
                }
            }
            Action::Reveal(id) => {
                if let Some(p) = self.photo(id).and_then(|p| std::path::Path::new(&p.path).parent().map(|d| d.to_path_buf())) {
                    let _ = open::that_detached(p);
                }
            }
            Action::DeleteAlbum(id) => {
                self.catalog.delete_album(id);
                if self.filter.scope == Scope::Album(id) {
                    self.filter.scope = Scope::All;
                }
                self.refresh();
            }
            Action::RenameAlbum(id, name) => {
                if !self.catalog.rename_album(id, &name) {
                    self.say("That name is already used or empty");
                }
                self.refresh();
            }
            Action::SelectAll => {
                self.selected = self.photos.iter().map(|p| p.id).collect();
                self.active = self.photos.first().map(|p| p.id);
            }
            Action::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    /// The first photo after the given ones that stays in the list (for moving on in the viewer).
    fn neighbor_after(&self, ids: &[i64]) -> Option<i64> {
        let i = self.viewer.and_then(|v| self.index_of(v))?;
        self.photos[i + 1..].iter().chain(self.photos[..i].iter().rev()).map(|p| p.id).find(|id| !ids.contains(id))
    }

    fn refresh_keeping_viewer(&mut self, next: Option<i64>) {
        self.refresh();
        if self.viewer.is_some_and(|v| self.index_of(v).is_none()) {
            self.viewer = next.filter(|n| self.index_of(*n).is_some());
            if let Some(v) = self.viewer {
                self.select_only(v);
            }
        }
    }

    /// These photos plus everyone in their stacks (including photos a closed stack hides).
    pub fn all_in_stacks(&self, ids: &[i64]) -> Vec<i64> {
        let tops: HashSet<i64> = ids.iter().filter_map(|i| self.photo(*i).and_then(|p| p.stack)).collect();
        let mut out: Vec<i64> = ids.to_vec();
        if !tops.is_empty() {
            for p in self.catalog.query(&self.filter) {
                if p.stack.is_some_and(|s| tops.contains(&s)) && !out.contains(&p.id) {
                    out.push(p.id);
                }
            }
        }
        out
    }

    fn edit(&mut self, f: impl FnOnce(&Catalog, &[i64])) {
        let ids = self.targets();
        if ids.is_empty() {
            return;
        }
        // A rejected photo may drop out of the list; if it was open, move on to the next one.
        let next = self.neighbor_after(&ids);
        f(&self.catalog, &ids);
        self.refresh_keeping_viewer(next);
    }
}
