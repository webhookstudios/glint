//! Where Glint keeps its files, and the few settings it remembers.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct Paths {
    /// settings.json
    pub config: PathBuf,
    /// catalog.db
    pub data: PathBuf,
    /// thumbnails
    pub cache: PathBuf,
}

impl Paths {
    pub fn get() -> Self {
        if let Some(p) = std::env::var_os("GLINT_PROFILE_DIR") {
            let root = PathBuf::from(p);
            return Self::under(&root);
        }
        let dir = |d: Option<PathBuf>| d.unwrap_or_else(|| PathBuf::from(".")).join("glint");
        Self { config: dir(dirs::config_dir()), data: dir(dirs::data_dir()), cache: dir(dirs::cache_dir()).join("thumbs") }
    }

    pub fn under(root: &Path) -> Self {
        Self { config: root.join("config"), data: root.join("data"), cache: root.join("cache").join("thumbs") }
    }

    /// Developed RAW pictures.
    pub fn raw_cache(&self) -> PathBuf {
        self.cache.parent().map(|p| p.join("raw")).unwrap_or_else(|| self.cache.join("raw"))
    }

    pub fn catalog_file(&self) -> PathBuf {
        self.data.join("catalog.db")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub scheme: String,
    pub accent: String,
    pub width: f32,
    pub height: f32,
    /// Grid thumbnail size in points.
    pub thumb: f32,
    pub sort: String,
    pub last_import_dir: String,
    pub show_info: bool,
    /// What the paste chooser last had ticked.
    pub paste: crate::develop::PasteParts,
    /// What the sync window last had ticked, and whether it evens out brightness.
    pub sync: crate::develop::PasteParts,
    pub sync_match: bool,
    /// Develop makes a virtual copy the first time an unedited photo is changed, and edits that.
    pub edit_copy: bool,
    /// The last soft-proofing target (a `proof::Target` id).
    pub proof: String,
    /// Folders Glint looks at for new photos while it is open.
    pub watched: Vec<String>,
    /// How the People list is ordered: "photos" (most first) or "name".
    pub people_sort: String,
    /// Unnamed groups with fewer photos than this are left out of the People list.
    pub people_min: u32,
    /// Look for faces in newly added photos without being asked (once faces have been scanned).
    pub auto_faces: bool,
    pub assistant_open: bool,
    /// "claude" or a preset id from the assistant.
    pub assistant_provider: String,
    pub assistant_model: String,
    pub assistant_address: String,
    pub export: crate::export::ExportSettings,
    pub sheet: crate::export::SheetSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "sedge".into(),
            scheme: "system".into(),
            accent: String::new(),
            width: 1360.0,
            height: 840.0,
            thumb: 168.0,
            sort: "newest".into(),
            last_import_dir: String::new(),
            show_info: true,
            paste: Default::default(),
            sync: Default::default(),
            sync_match: false,
            edit_copy: true,
            proof: "srgb".into(),
            watched: Vec::new(),
            people_sort: "photos".into(),
            people_min: 2,
            auto_faces: true,
            assistant_open: false,
            assistant_provider: "claude".into(),
            assistant_model: String::new(),
            assistant_address: String::new(),
            export: Default::default(),
            sheet: Default::default(),
        }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join("settings.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(dir.join("settings.json"), s);
        }
    }
}
