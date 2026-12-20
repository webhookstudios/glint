//! The photo catalog: one SQLite file listing every photo Glint knows about, with ratings,
//! flags, color labels and albums. The photos themselves stay where they are.

use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Photo {
    pub id: i64,
    pub path: String,
    pub folder: String,
    pub name: String,
    pub ext: String,
    pub size: i64,
    pub mtime: i64,
    /// Unix seconds, 0 when unknown.
    pub taken: i64,
    pub width: u32,
    pub height: u32,
    pub camera: String,
    pub lens: String,
    pub iso: u32,
    pub aperture: f32,
    pub shutter: String,
    pub focal: f32,
    pub orientation: u8,
    pub gps: Option<(f64, f64)>,
    /// 0 to 5 stars.
    pub rating: u8,
    /// -1 rejected, 0 none, 1 picked.
    pub flag: i8,
    /// 0 none, 1 red, 2 yellow, 3 green, 4 blue, 5 purple.
    pub label: u8,
    pub raw: bool,
    pub batch: i64,
    /// The saved edit, if the photo has one.
    pub edit: Option<crate::develop::Edit>,
    /// For a virtual copy: the photo it is another version of. Same file, its own edit and marks.
    pub copy_of: Option<i64>,
    /// The stack this photo is in: the id of the stack's top photo. None when not stacked.
    pub stack: Option<i64>,
    /// A camera picked by the user for this RAW file's colour (a `camera::label`). None: automatic.
    pub profile: Option<String>,
    /// The colour data behind `profile` when it was made from a DNG file (JSON), else None.
    pub profile_colors: Option<String>,
}

impl Photo {
    /// Width and height as shown (EXIF turns of 90° swap them).
    pub fn shown_size(&self) -> (u32, u32) {
        if (5..=8).contains(&self.orientation) { (self.height, self.width) } else { (self.width, self.height) }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Scope {
    #[default]
    All,
    /// Photos from the most recent import.
    LastImport,
    Folder(String),
    Album(i64),
    Year(i64),
    /// Photos with this person (a group from face grouping) in them.
    Person(i64),
    /// Photos whose file cannot be found. The app knows which; the catalog returns everything.
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Newest,
    Oldest,
    Name,
    Rating,
}

impl Sort {
    pub fn key(self) -> &'static str {
        match self {
            Sort::Newest => "newest",
            Sort::Oldest => "oldest",
            Sort::Name => "name",
            Sort::Rating => "rating",
        }
    }
    pub fn from_key(s: &str) -> Self {
        match s {
            "oldest" => Sort::Oldest,
            "name" => Sort::Name,
            "rating" => Sort::Rating,
            _ => Sort::Newest,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Filter {
    pub scope: Scope,
    pub text: String,
    pub min_rating: u8,
    /// Only picked photos.
    pub picked_only: bool,
    /// Show rejected photos too (they are hidden by default outside "rejected only").
    pub rejected_only: bool,
    pub label: Option<u8>,
    pub sort: Sort,
}

/// Runs of photos taken within `gap` seconds of the one before, same camera and folder, two or
/// more long, oldest shot first. Photos with no time, or already in a stack, are skipped.
pub fn burst_groups(photos: &[Photo], gap: i64) -> Vec<Vec<i64>> {
    let mut v: Vec<&Photo> = photos.iter().filter(|p| p.taken > 0 && p.stack.is_none() && p.copy_of.is_none()).collect();
    v.sort_by(|a, b| (&a.folder, &a.camera, a.taken, &a.name).cmp(&(&b.folder, &b.camera, b.taken, &b.name)));
    let mut out: Vec<Vec<i64>> = Vec::new();
    let mut run: Vec<&Photo> = Vec::new();
    for p in v {
        if let Some(l) = run.last()
            && (l.folder != p.folder || l.camera != p.camera || p.taken - l.taken > gap)
        {
            if run.len() > 1 {
                out.push(run.iter().map(|x| x.id).collect());
            }
            run.clear();
        }
        run.push(p);
    }
    if run.len() > 1 {
        out.push(run.iter().map(|x| x.id).collect());
    }
    out
}

pub struct Catalog {
    db: Connection,
}

const COLS: &str = "id,path,folder,name,ext,size,mtime,taken,width,height,camera,lens,iso,aperture,shutter,focal,orientation,gps_lat,gps_lon,rating,flag,label,raw,batch,(SELECT json FROM edits WHERE photo_id=photos.id),copy_of,stack,(SELECT camera FROM camera_profiles WHERE path=photos.path),(SELECT colors FROM camera_profiles WHERE path=photos.path)";

pub(crate) const PHOTO_COLS: &str = COLS;

pub(crate) fn row_to_photo(r: &rusqlite::Row) -> rusqlite::Result<Photo> {
    let lat: Option<f64> = r.get(17)?;
    let lon: Option<f64> = r.get(18)?;
    Ok(Photo {
        id: r.get(0)?,
        path: r.get(1)?,
        folder: r.get(2)?,
        name: r.get(3)?,
        ext: r.get(4)?,
        size: r.get(5)?,
        mtime: r.get(6)?,
        taken: r.get(7)?,
        width: r.get(8)?,
        height: r.get(9)?,
        camera: r.get(10)?,
        lens: r.get(11)?,
        iso: r.get(12)?,
        aperture: r.get::<_, f64>(13)? as f32,
        shutter: r.get(14)?,
        focal: r.get::<_, f64>(15)? as f32,
        orientation: r.get::<_, i64>(16)? as u8,
        gps: lat.zip(lon),
        rating: r.get::<_, i64>(19)? as u8,
        flag: r.get::<_, i64>(20)? as i8,
        label: r.get::<_, i64>(21)? as u8,
        raw: r.get::<_, i64>(22)? != 0,
        batch: r.get(23)?,
        edit: r.get::<_, Option<String>>(24)?.and_then(|j| serde_json::from_str(&j).ok()),
        copy_of: r.get(25)?,
        stack: r.get(26)?,
        profile: r.get(27)?,
        profile_colors: r.get(28)?,
    })
}

impl Catalog {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let db = Connection::open(path)?;
        // The first time an older catalog is opened by a version with virtual copies, keep a
        // copy of it as it was.
        let old = db.query_row("SELECT COUNT(*) FROM pragma_table_info('photos') WHERE name='copy_of'", [], |r| r.get::<_, i64>(0)).map(|n| n == 0).unwrap_or(false)
            && db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name='photos'", [], |r| r.get::<_, i64>(0)).map(|n| n > 0).unwrap_or(false);
        if old {
            let _ = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
            let _ = std::fs::copy(path, path.with_extension("db-before-copies"));
        }
        Self::setup(db)
    }

    pub fn open_memory() -> rusqlite::Result<Self> {
        Self::setup(Connection::open_in_memory()?)
    }

    fn setup(db: Connection) -> rusqlite::Result<Self> {
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        let _ = db.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()));
        db.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS photos(
               id INTEGER PRIMARY KEY, path TEXT NOT NULL, folder TEXT NOT NULL, name TEXT NOT NULL, ext TEXT NOT NULL,
               size INTEGER NOT NULL DEFAULT 0, mtime INTEGER NOT NULL DEFAULT 0, taken INTEGER NOT NULL DEFAULT 0,
               width INTEGER NOT NULL DEFAULT 0, height INTEGER NOT NULL DEFAULT 0,
               camera TEXT NOT NULL DEFAULT '', lens TEXT NOT NULL DEFAULT '', iso INTEGER NOT NULL DEFAULT 0,
               aperture REAL NOT NULL DEFAULT 0, shutter TEXT NOT NULL DEFAULT '', focal REAL NOT NULL DEFAULT 0,
               orientation INTEGER NOT NULL DEFAULT 1, gps_lat REAL, gps_lon REAL,
               rating INTEGER NOT NULL DEFAULT 0, flag INTEGER NOT NULL DEFAULT 0, label INTEGER NOT NULL DEFAULT 0,
               raw INTEGER NOT NULL DEFAULT 0, batch INTEGER NOT NULL DEFAULT 0,
               copy_of INTEGER REFERENCES photos(id) ON DELETE CASCADE);
             CREATE INDEX IF NOT EXISTS photos_taken ON photos(taken);
             CREATE INDEX IF NOT EXISTS photos_folder ON photos(folder);
             CREATE TABLE IF NOT EXISTS edits(
               photo_id INTEGER PRIMARY KEY REFERENCES photos(id) ON DELETE CASCADE,
               json TEXT NOT NULL, updated INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS snapshots(
               id INTEGER PRIMARY KEY, photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE,
               name TEXT NOT NULL, json TEXT NOT NULL, created INTEGER NOT NULL DEFAULT 0);
             CREATE INDEX IF NOT EXISTS snapshots_photo ON snapshots(photo_id);
             CREATE TABLE IF NOT EXISTS people(
               id INTEGER PRIMARY KEY, name TEXT NOT NULL DEFAULT '', hidden INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS faces(
               id INTEGER PRIMARY KEY, photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE,
               x REAL NOT NULL, y REAL NOT NULL, w REAL NOT NULL, h REAL NOT NULL, score REAL NOT NULL DEFAULT 0,
               emb BLOB NOT NULL, crop BLOB NOT NULL,
               person_id INTEGER REFERENCES people(id) ON DELETE SET NULL, manual INTEGER NOT NULL DEFAULT 0);
             CREATE INDEX IF NOT EXISTS faces_photo ON faces(photo_id);
             CREATE INDEX IF NOT EXISTS faces_person ON faces(person_id);
             CREATE TABLE IF NOT EXISTS face_scans(photo_id INTEGER PRIMARY KEY REFERENCES photos(id) ON DELETE CASCADE);
             CREATE TABLE IF NOT EXISTS camera_profiles(path TEXT PRIMARY KEY, camera TEXT NOT NULL, colors TEXT);
             CREATE TABLE IF NOT EXISTS custom_cameras(name TEXT PRIMARY KEY, colors TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS albums(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
             CREATE TABLE IF NOT EXISTS album_photos(
               album_id INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
               photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE,
               PRIMARY KEY(album_id, photo_id));",
        )?;
        let cat = Self { db };
        cat.migrate()?;
        Ok(cat)
    }

    /// Catalogs from before virtual copies had a file path that could appear only once. Rebuilds
    /// the photo table so a file can have copies, keeping everything that hangs off it.
    fn migrate(&self) -> rusqlite::Result<()> {
        let has_copy_col: bool = self.db.query_row("SELECT COUNT(*) FROM pragma_table_info('photos') WHERE name='copy_of'", [], |r| r.get::<_, i64>(0)).map(|n| n > 0).unwrap_or(true);
        if !has_copy_col {
            self.db.execute_batch("PRAGMA foreign_keys=OFF; BEGIN;")?;
            let r = self.db.execute_batch(
                "CREATE TABLE photos_new(
                   id INTEGER PRIMARY KEY, path TEXT NOT NULL, folder TEXT NOT NULL, name TEXT NOT NULL, ext TEXT NOT NULL,
                   size INTEGER NOT NULL DEFAULT 0, mtime INTEGER NOT NULL DEFAULT 0, taken INTEGER NOT NULL DEFAULT 0,
                   width INTEGER NOT NULL DEFAULT 0, height INTEGER NOT NULL DEFAULT 0,
                   camera TEXT NOT NULL DEFAULT '', lens TEXT NOT NULL DEFAULT '', iso INTEGER NOT NULL DEFAULT 0,
                   aperture REAL NOT NULL DEFAULT 0, shutter TEXT NOT NULL DEFAULT '', focal REAL NOT NULL DEFAULT 0,
                   orientation INTEGER NOT NULL DEFAULT 1, gps_lat REAL, gps_lon REAL,
                   rating INTEGER NOT NULL DEFAULT 0, flag INTEGER NOT NULL DEFAULT 0, label INTEGER NOT NULL DEFAULT 0,
                   raw INTEGER NOT NULL DEFAULT 0, batch INTEGER NOT NULL DEFAULT 0,
                   copy_of INTEGER REFERENCES photos(id) ON DELETE CASCADE);
                 INSERT INTO photos_new(id,path,folder,name,ext,size,mtime,taken,width,height,camera,lens,iso,aperture,shutter,focal,orientation,gps_lat,gps_lon,rating,flag,label,raw,batch)
                   SELECT id,path,folder,name,ext,size,mtime,taken,width,height,camera,lens,iso,aperture,shutter,focal,orientation,gps_lat,gps_lon,rating,flag,label,raw,batch FROM photos;
                 DROP TABLE photos;
                 ALTER TABLE photos_new RENAME TO photos;
                 CREATE INDEX IF NOT EXISTS photos_taken ON photos(taken);
                 CREATE INDEX IF NOT EXISTS photos_folder ON photos(folder);",
            );
            match r {
                Ok(()) => self.db.execute_batch("COMMIT;")?,
                Err(e) => {
                    let _ = self.db.execute_batch("ROLLBACK;");
                    let _ = self.db.execute_batch("PRAGMA foreign_keys=ON;");
                    return Err(e);
                }
            }
            self.db.execute_batch("PRAGMA foreign_keys=ON;")?;
        }
        let has_stack: bool = self.db.query_row("SELECT COUNT(*) FROM pragma_table_info('photos') WHERE name='stack'", [], |r| r.get::<_, i64>(0)).map(|n| n > 0).unwrap_or(true);
        if !has_stack {
            self.db.execute_batch("ALTER TABLE photos ADD COLUMN stack INTEGER;")?;
        }
        let has_suggest: bool = self.db.query_row("SELECT COUNT(*) FROM pragma_table_info('faces') WHERE name='suggest_id'", [], |r| r.get::<_, i64>(0)).map(|n| n > 0).unwrap_or(true);
        if !has_suggest {
            // A new face that looks like a named person waits here for the user to confirm.
            self.db.execute_batch("ALTER TABLE faces ADD COLUMN suggest_id INTEGER;")?;
        }
        let has_colors: bool = self.db.query_row("SELECT COUNT(*) FROM pragma_table_info('camera_profiles') WHERE name='colors'", [], |r| r.get::<_, i64>(0)).map(|n| n > 0).unwrap_or(true);
        if !has_colors {
            self.db.execute_batch("ALTER TABLE camera_profiles ADD COLUMN colors TEXT;")?;
        }
        // A file is in the catalog once; its virtual copies share the path.
        self.db.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS photos_path ON photos(path) WHERE copy_of IS NULL;")
    }

    pub fn begin(&self) -> rusqlite::Result<()> {
        self.db.execute_batch("BEGIN")
    }

    pub fn commit(&self) -> rusqlite::Result<()> {
        self.db.execute_batch("COMMIT")
    }

    pub fn next_batch(&self) -> i64 {
        self.db.query_row("SELECT COALESCE(MAX(batch),0)+1 FROM photos", [], |r| r.get(0)).unwrap_or(1)
    }

    pub fn has_path(&self, path: &str) -> bool {
        self.db.query_row("SELECT 1 FROM photos WHERE path=?1 AND copy_of IS NULL", [path], |_| Ok(())).is_ok()
    }

    /// Adds a photo. Returns its id, or None when the path was already in the catalog.
    pub fn insert(&self, p: &Photo) -> rusqlite::Result<Option<i64>> {
        let n = self.db.execute(
            "INSERT OR IGNORE INTO photos(path,folder,name,ext,size,mtime,taken,width,height,camera,lens,iso,aperture,shutter,focal,orientation,gps_lat,gps_lon,raw,batch)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20)",
            params![
                p.path, p.folder, p.name, p.ext, p.size, p.mtime, p.taken, p.width, p.height, p.camera, p.lens, p.iso, p.aperture as f64, p.shutter, p.focal as f64,
                p.orientation, p.gps.map(|g| g.0), p.gps.map(|g| g.1), p.raw as i64, p.batch
            ],
        )?;
        Ok((n > 0).then(|| self.db.last_insert_rowid()))
    }

    /// Makes a virtual copy: another entry for the same file with its own copy of the edit,
    /// rating, flag and label. Copying a copy makes another copy of the original. Returns the
    /// new id.
    pub fn make_copy(&self, id: i64) -> Option<i64> {
        let from = self.photo(id)?;
        let master = from.copy_of.unwrap_or(from.id);
        self.db
            .execute(
                "INSERT INTO photos(path,folder,name,ext,size,mtime,taken,width,height,camera,lens,iso,aperture,shutter,focal,orientation,gps_lat,gps_lon,rating,flag,label,raw,batch,copy_of)
                 SELECT path,folder,name,ext,size,mtime,taken,width,height,camera,lens,iso,aperture,shutter,focal,orientation,gps_lat,gps_lon,rating,flag,label,raw,batch,?2 FROM photos WHERE id=?1",
                params![id, master],
            )
            .ok()?;
        let new = self.db.last_insert_rowid();
        if let Some(e) = &from.edit {
            self.set_edit(&[new], e);
        }
        for (_, name, _, e) in self.snapshots(id).into_iter().rev() {
            self.add_snapshot(new, &name, &e);
        }
        Some(new)
    }

    /// How many virtual copies a photo has (zero for a copy itself).
    pub fn copies_of(&self, id: i64) -> i64 {
        self.db.query_row("SELECT COUNT(*) FROM photos WHERE copy_of=?1", [id], |r| r.get(0)).unwrap_or(0)
    }

    pub fn photo(&self, id: i64) -> Option<Photo> {
        self.db.query_row(&format!("SELECT {COLS} FROM photos WHERE id=?1"), [id], row_to_photo).ok()
    }

    /// Points every entry that shows `old` at another file (details of the new file are
    /// taken from `p`). False when that file is already in the catalog under another entry.
    pub fn relink(&self, old: &str, p: &Photo) -> bool {
        if old != p.path && self.has_path(&p.path) {
            return false;
        }
        self.db
            .execute(
                "UPDATE photos SET path=?2, folder=?3, name=?4, ext=?5, size=?6, mtime=?7, width=?8, height=?9, orientation=?10, raw=?11 WHERE path=?1",
                params![old, p.path, p.folder, p.name, p.ext, p.size, p.mtime, p.width, p.height, p.orientation, p.raw],
            )
            .is_ok()
    }

    /// Every entry's id and file path (virtual copies included).
    pub fn all_files(&self) -> Vec<(i64, String)> {
        let Ok(mut st) = self.db.prepare("SELECT id, path FROM photos") else { return Vec::new() };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.db
    }

    pub fn count(&self) -> i64 {
        self.db.query_row("SELECT COUNT(*) FROM photos", [], |r| r.get(0)).unwrap_or(0)
    }

    pub fn query(&self, f: &Filter) -> Vec<Photo> {
        let mut wh: Vec<String> = Vec::new();
        let mut args: Vec<Value> = Vec::new();
        match &f.scope {
            Scope::All | Scope::Missing => {}
            Scope::LastImport => wh.push("batch=(SELECT MAX(batch) FROM photos)".into()),
            Scope::Folder(d) => {
                wh.push("folder=?".into());
                args.push(d.clone().into());
            }
            Scope::Album(a) => {
                wh.push("id IN (SELECT photo_id FROM album_photos WHERE album_id=?)".into());
                args.push((*a).into());
            }
            Scope::Person(p) => {
                wh.push("(id IN (SELECT photo_id FROM faces WHERE person_id=?) OR copy_of IN (SELECT photo_id FROM faces WHERE person_id=?))".into());
                args.push((*p).into());
                args.push((*p).into());
            }
            Scope::Year(y) => {
                wh.push("taken>0 AND CAST(strftime('%Y',taken,'unixepoch') AS INTEGER)=?".into());
                args.push((*y).into());
            }
        }
        for word in f.text.split_whitespace() {
            wh.push("(name LIKE ? ESCAPE '\\' OR camera LIKE ? ESCAPE '\\' OR lens LIKE ? ESCAPE '\\' OR folder LIKE ? ESCAPE '\\')".into());
            let like = format!("%{}%", word.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
            for _ in 0..4 {
                args.push(like.clone().into());
            }
        }
        if f.min_rating > 0 {
            wh.push("rating>=?".into());
            args.push((f.min_rating as i64).into());
        }
        if f.rejected_only {
            wh.push("flag=-1".into());
        } else {
            wh.push("flag>=0".into());
            if f.picked_only {
                wh.push("flag=1".into());
            }
        }
        if let Some(l) = f.label {
            wh.push("label=?".into());
            args.push((l as i64).into());
        }
        let order = match f.sort {
            Sort::Newest => "taken DESC, name",
            Sort::Oldest => "taken ASC, name",
            Sort::Name => "name COLLATE NOCASE, taken",
            Sort::Rating => "rating DESC, taken DESC",
        };
        let where_sql = if wh.is_empty() { String::new() } else { format!("WHERE {}", wh.join(" AND ")) };
        let sql = format!("SELECT {COLS} FROM photos {where_sql} ORDER BY {order}, id");
        let Ok(mut st) = self.db.prepare(&sql) else { return Vec::new() };
        st.query_map(params_from_iter(args), row_to_photo).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    fn set_column(&self, col: &str, ids: &[i64], v: i64) {
        if let Ok(mut st) = self.db.prepare(&format!("UPDATE photos SET {col}=?1 WHERE id=?2")) {
            for id in ids {
                let _ = st.execute(params![v, id]);
            }
        }
    }

    pub fn set_rating(&self, ids: &[i64], rating: u8) {
        self.set_column("rating", ids, rating.min(5) as i64);
    }

    pub fn set_flag(&self, ids: &[i64], flag: i8) {
        self.set_column("flag", ids, flag.clamp(-1, 1) as i64);
    }

    pub fn set_label(&self, ids: &[i64], label: u8) {
        self.set_column("label", ids, label.min(5) as i64);
    }

    /// Saves a photo's edit (an untouched edit removes it).
    pub fn set_edit(&self, ids: &[i64], edit: &crate::develop::Edit) {
        if edit.is_default() {
            if let Ok(mut st) = self.db.prepare("DELETE FROM edits WHERE photo_id=?1") {
                for id in ids {
                    let _ = st.execute([id]);
                }
            }
            return;
        }
        let json = serde_json::to_string(edit).unwrap_or_default();
        if let Ok(mut st) = self.db.prepare("INSERT INTO edits(photo_id,json,updated) VALUES(?1,?2,?3) ON CONFLICT(photo_id) DO UPDATE SET json=?2, updated=?3") {
            for id in ids {
                let _ = st.execute(params![id, json, crate::now()]);
            }
        }
    }

    /// Keeps a named copy of a photo's whole edit so it can be come back to later.
    pub fn add_snapshot(&self, photo_id: i64, name: &str, edit: &crate::develop::Edit) -> Option<i64> {
        let name = name.trim();
        let name = if name.is_empty() { "Snapshot" } else { name };
        let json = serde_json::to_string(edit).ok()?;
        self.db.execute("INSERT INTO snapshots(photo_id,name,json,created) VALUES(?1,?2,?3,?4)", params![photo_id, name, json, crate::now()]).ok()?;
        Some(self.db.last_insert_rowid())
    }

    /// A photo's snapshots, newest first: (id, name, created, edit).
    pub fn snapshots(&self, photo_id: i64) -> Vec<(i64, String, i64, crate::develop::Edit)> {
        let Ok(mut st) = self.db.prepare("SELECT id,name,created,json FROM snapshots WHERE photo_id=?1 ORDER BY id DESC") else { return Vec::new() };
        st.query_map([photo_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?)))
            .map(|rows| rows.filter_map(Result::ok).filter_map(|(id, n, c, j)| Some((id, n, c, serde_json::from_str(&j).ok()?))).collect())
            .unwrap_or_default()
    }

    pub fn delete_snapshot(&self, id: i64) {
        let _ = self.db.execute("DELETE FROM snapshots WHERE id=?1", [id]);
    }

    /// Takes photos out of the catalog. The files on disk are not touched.
    /// Every entry (originals and virtual copies) that shows this file.
    /// Picks the camera whose colour a RAW file is developed with (None goes back to automatic).
    /// `colors` is the saved colour data when the camera was made from a DNG file.
    pub fn set_camera_profile(&self, path: &str, camera: Option<&str>, colors: Option<&str>) {
        match camera {
            Some(c) => {
                let _ = self.db.execute("INSERT OR REPLACE INTO camera_profiles(path,camera,colors) VALUES(?1,?2,?3)", rusqlite::params![path, c, colors]);
            }
            None => {
                let _ = self.db.execute("DELETE FROM camera_profiles WHERE path=?1", [path]);
            }
        }
    }

    /// Cameras the user made from DNG files: name and colour data (JSON), A to Z.
    pub fn custom_cameras(&self) -> Vec<(String, String)> {
        let Ok(mut st) = self.db.prepare("SELECT name, colors FROM custom_cameras ORDER BY name COLLATE NOCASE") else { return Vec::new() };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
    }
    pub fn save_custom_camera(&self, name: &str, colors: &str) {
        let _ = self.db.execute("INSERT OR REPLACE INTO custom_cameras(name,colors) VALUES(?1,?2)", rusqlite::params![name, colors]);
    }
    pub fn delete_custom_camera(&self, name: &str) {
        let _ = self.db.execute("DELETE FROM custom_cameras WHERE name=?1", [name]);
    }

    pub fn ids_at_path(&self, path: &str) -> Vec<i64> {
        let Ok(mut st) = self.db.prepare("SELECT id FROM photos WHERE path=?1") else { return Vec::new() };
        st.query_map([path], |r| r.get(0)).map(|rows| rows.flatten().collect()).unwrap_or_default()
    }

    /// Notes that a file was rewritten: new size, time and picture size, and upright.
    pub fn refresh_file(&self, path: &str, size: i64, mtime: i64, width: u32, height: u32) {
        let _ = self.db.execute("UPDATE photos SET size=?2, mtime=?3, width=?4, height=?5, orientation=1 WHERE path=?1", params![path, size, mtime, width, height]);
    }

    pub fn remove(&self, ids: &[i64]) {
        if let Ok(mut st) = self.db.prepare("DELETE FROM photos WHERE id=?1") {
            for id in ids {
                let _ = st.execute([id]);
            }
        }
        self.tidy_stacks();
    }

    /// Puts the photos in one stack, topped by the first of them. Photos that were in other
    /// stacks leave them. Fewer than two photos make no stack.
    pub fn stack(&self, ids: &[i64]) -> Option<i64> {
        if ids.len() < 2 {
            return None;
        }
        let top = ids[0];
        if let Ok(mut st) = self.db.prepare("UPDATE photos SET stack=?1 WHERE id=?2") {
            for id in ids {
                let _ = st.execute(params![top, id]);
            }
        }
        self.tidy_stacks();
        Some(top)
    }

    /// Takes photos out of their stacks.
    pub fn unstack(&self, ids: &[i64]) {
        if let Ok(mut st) = self.db.prepare("UPDATE photos SET stack=NULL WHERE id=?1") {
            for id in ids {
                let _ = st.execute([id]);
            }
        }
        self.tidy_stacks();
    }

    /// Makes a photo the top of its stack.
    pub fn make_stack_top(&self, id: i64) {
        let Some(s) = self.photo(id).and_then(|p| p.stack) else { return };
        let _ = self.db.execute("UPDATE photos SET stack=?1 WHERE stack=?2", params![id, s]);
    }

    /// Dissolves stacks that are down to one photo, and gives a stack a new top when its top
    /// photo is gone.
    fn tidy_stacks(&self) {
        let dangling: Vec<(i64, i64)> = self
            .db
            .prepare("SELECT stack, MIN(id) FROM photos WHERE stack IS NOT NULL AND NOT EXISTS (SELECT 1 FROM photos t WHERE t.id=photos.stack) GROUP BY stack")
            .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|rows| rows.filter_map(Result::ok).collect()))
            .unwrap_or_default();
        for (old, new) in dangling {
            let _ = self.db.execute("UPDATE photos SET stack=?1 WHERE stack=?2", params![new, old]);
        }
        let _ = self.db.execute_batch("UPDATE photos SET stack=NULL WHERE stack IS NOT NULL AND (SELECT COUNT(*) FROM photos q WHERE q.stack=photos.stack)<2;");
    }

    /// Stacks runs of shots taken within `gap` seconds of each other (a burst) with the same
    /// camera in the same folder. Photos already stacked are left alone. Returns how many
    /// stacks were made.
    pub fn auto_stack(&self, photos: &[Photo], gap: i64) -> usize {
        let groups = burst_groups(photos, gap);
        for g in &groups {
            self.stack(g);
        }
        groups.len()
    }

    /// (folder, photo count), busiest path order.
    pub fn folders(&self) -> Vec<(String, i64)> {
        let Ok(mut st) = self.db.prepare("SELECT folder, COUNT(*) FROM photos WHERE flag>=0 GROUP BY folder ORDER BY folder COLLATE NOCASE") else { return Vec::new() };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// (year, photo count), newest first. Undated photos are left out.
    pub fn years(&self) -> Vec<(i64, i64)> {
        let Ok(mut st) = self.db.prepare("SELECT CAST(strftime('%Y',taken,'unixepoch') AS INTEGER) y, COUNT(*) FROM photos WHERE taken>0 AND flag>=0 GROUP BY y ORDER BY y DESC") else { return Vec::new() };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// (id, name, photo count)
    pub fn albums(&self) -> Vec<(i64, String, i64)> {
        let Ok(mut st) = self.db.prepare("SELECT a.id, a.name, COUNT(p.photo_id) FROM albums a LEFT JOIN album_photos p ON p.album_id=a.id GROUP BY a.id ORDER BY a.name COLLATE NOCASE") else { return Vec::new() };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// Makes an album, or finds the one with that name.
    pub fn create_album(&self, name: &str) -> Option<i64> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let _ = self.db.execute("INSERT OR IGNORE INTO albums(name) VALUES(?1)", [name]);
        self.db.query_row("SELECT id FROM albums WHERE name=?1", [name], |r| r.get(0)).ok()
    }

    pub fn rename_album(&self, id: i64, name: &str) -> bool {
        let name = name.trim();
        !name.is_empty() && self.db.execute("UPDATE albums SET name=?1 WHERE id=?2", params![name, id]).is_ok_and(|n| n > 0)
    }

    pub fn delete_album(&self, id: i64) {
        let _ = self.db.execute("DELETE FROM albums WHERE id=?1", [id]);
    }

    pub fn add_to_album(&self, album: i64, ids: &[i64]) {
        if let Ok(mut st) = self.db.prepare("INSERT OR IGNORE INTO album_photos(album_id,photo_id) VALUES(?1,?2)") {
            for id in ids {
                let _ = st.execute(params![album, id]);
            }
        }
    }

    pub fn remove_from_album(&self, album: i64, ids: &[i64]) {
        if let Ok(mut st) = self.db.prepare("DELETE FROM album_photos WHERE album_id=?1 AND photo_id=?2") {
            for id in ids {
                let _ = st.execute(params![album, id]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(name: &str, folder: &str, taken: i64) -> Photo {
        Photo { path: format!("{folder}/{name}"), folder: folder.into(), name: name.into(), ext: "jpg".into(), taken, orientation: 1, batch: 1, ..Default::default() }
    }

    fn sample() -> Catalog {
        let c = Catalog::open_memory().unwrap();
        c.insert(&photo("a.jpg", "/p/trip", 1_700_000_000)).unwrap();
        c.insert(&photo("b.jpg", "/p/trip", 1_600_000_000)).unwrap();
        c.insert(&Photo { camera: "Nikon Z6".into(), ..photo("c.jpg", "/p/home", 1_500_000_000) }).unwrap();
        c
    }

    #[test]
    fn snapshots_are_kept_per_photo_newest_first_and_go_with_the_photo() {
        let c = sample();
        let ids: Vec<i64> = c.query(&Filter::default()).into_iter().map(|p| p.id).collect();
        let warm = crate::develop::Edit { temp: 30.0, crop: Some([0.1, 0.1, 0.8, 0.8]), ..Default::default() };
        let cool = crate::develop::Edit { temp: -30.0, ..Default::default() };
        let a = c.add_snapshot(ids[0], "Warm", &warm).unwrap();
        c.add_snapshot(ids[0], "  ", &cool).unwrap();
        c.add_snapshot(ids[1], "Other photo", &cool).unwrap();
        let list = c.snapshots(ids[0]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].1, "Snapshot", "a blank name gets a default");
        assert_eq!(list[1].1, "Warm");
        assert_eq!(list[1].3, warm, "the whole edit, crop included, comes back");
        c.delete_snapshot(a);
        assert_eq!(c.snapshots(ids[0]).len(), 1);
        c.remove(&[ids[1]]);
        assert!(c.snapshots(ids[1]).is_empty());
    }

    #[test]
    fn virtual_copies_share_the_file_but_not_the_edit_and_go_with_the_original() {
        let c = sample();
        let id = c.query(&Filter::default())[0].id;
        let warm = crate::develop::Edit { temp: 30.0, ..Default::default() };
        c.set_edit(&[id], &warm);
        c.set_rating(&[id], 4);
        c.add_snapshot(id, "Warm", &warm);
        let n = c.count();
        let copy = c.make_copy(id).unwrap();
        assert_eq!(c.count(), n + 1);
        let (a, b) = (c.photo(id).unwrap(), c.photo(copy).unwrap());
        assert_eq!((a.path.as_str(), b.path.as_str()), (a.path.as_str(), a.path.as_str()));
        assert_eq!((b.copy_of, b.rating, b.edit.clone()), (Some(id), 4, Some(warm.clone())));
        assert_eq!(c.snapshots(copy).len(), 1, "snapshots come along");
        // Own edit: changing the copy leaves the original alone.
        c.set_edit(&[copy], &crate::develop::Edit { temp: -50.0, ..Default::default() });
        assert_eq!(c.photo(id).unwrap().edit, Some(warm));
        // A copy of a copy is another copy of the original.
        let again = c.make_copy(copy).unwrap();
        assert_eq!(c.photo(again).unwrap().copy_of, Some(id));
        assert_eq!(c.copies_of(id), 2);
        // Importing the same file again does not add it, and a copy does not block a real add.
        assert_eq!(c.insert(&photo("a.jpg", "/p/trip", 5)).unwrap(), None);
        assert!(c.has_path(&a.path));
        // Taking the original out takes its copies too; taking a copy out leaves the original.
        c.remove(&[again]);
        assert!(c.photo(id).is_some() && c.photo(copy).is_some());
        c.remove(&[id]);
        assert!(c.photo(copy).is_none() && c.count() == n - 1);
    }

    #[test]
    fn an_older_catalog_is_rebuilt_for_copies_without_losing_anything() {
        let dir = std::env::temp_dir().join(format!("glint-test-{}-migrate", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("old.db");
        {
            let db = Connection::open(&file).unwrap();
            db.execute_batch(
                "CREATE TABLE photos(
                   id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, folder TEXT NOT NULL, name TEXT NOT NULL, ext TEXT NOT NULL,
                   size INTEGER NOT NULL DEFAULT 0, mtime INTEGER NOT NULL DEFAULT 0, taken INTEGER NOT NULL DEFAULT 0,
                   width INTEGER NOT NULL DEFAULT 0, height INTEGER NOT NULL DEFAULT 0,
                   camera TEXT NOT NULL DEFAULT '', lens TEXT NOT NULL DEFAULT '', iso INTEGER NOT NULL DEFAULT 0,
                   aperture REAL NOT NULL DEFAULT 0, shutter TEXT NOT NULL DEFAULT '', focal REAL NOT NULL DEFAULT 0,
                   orientation INTEGER NOT NULL DEFAULT 1, gps_lat REAL, gps_lon REAL,
                   rating INTEGER NOT NULL DEFAULT 0, flag INTEGER NOT NULL DEFAULT 0, label INTEGER NOT NULL DEFAULT 0,
                   raw INTEGER NOT NULL DEFAULT 0, batch INTEGER NOT NULL DEFAULT 0);
                 CREATE TABLE edits(photo_id INTEGER PRIMARY KEY REFERENCES photos(id) ON DELETE CASCADE, json TEXT NOT NULL, updated INTEGER NOT NULL DEFAULT 0);
                 CREATE TABLE albums(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
                 CREATE TABLE album_photos(album_id INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE, photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE, PRIMARY KEY(album_id, photo_id));
                 INSERT INTO photos(id,path,folder,name,ext,rating) VALUES(7,'/p/x.jpg','/p','x.jpg','jpg',3);
                 INSERT INTO edits(photo_id,json) VALUES(7,'{\"temp\":12.0}');
                 INSERT INTO albums(id,name) VALUES(1,'Keep');
                 INSERT INTO album_photos VALUES(1,7);",
            )
            .unwrap();
        }
        let c = Catalog::open(&file).unwrap();
        let p = c.photo(7).unwrap();
        assert_eq!((p.rating, p.copy_of, p.edit.map(|e| e.temp)), (3, None, Some(12.0)), "photo and its edit survive");
        assert_eq!(c.albums()[0].2, 1, "album membership survives");
        let copy = c.make_copy(7).unwrap();
        assert_eq!(c.photo(copy).unwrap().path, "/p/x.jpg");
        drop(c);
        // Opening again does nothing more.
        let c = Catalog::open(&file).unwrap();
        assert_eq!(c.count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stacks_group_photos_pick_a_top_and_tidy_themselves() {
        let c = Catalog::open_memory().unwrap();
        let ids: Vec<i64> = (0..5).map(|i| c.insert(&photo(&format!("{i}.jpg"), "/p", 1_700_000_000 + i)).unwrap().unwrap()).collect();
        assert_eq!(c.stack(&ids[..1]), None, "one photo is no stack");
        assert_eq!(c.stack(&ids[0..3]), Some(ids[0]));
        assert!(ids[0..3].iter().all(|i| c.photo(*i).unwrap().stack == Some(ids[0])));
        assert_eq!(c.photo(ids[3]).unwrap().stack, None);
        c.make_stack_top(ids[2]);
        assert!(ids[0..3].iter().all(|i| c.photo(*i).unwrap().stack == Some(ids[2])));
        // Taking out the top gives the stack a new top; taking out down to one dissolves it.
        c.remove(&[ids[2]]);
        assert!(ids[0..2].iter().all(|i| c.photo(*i).unwrap().stack == Some(ids[0])));
        c.unstack(&[ids[1]]);
        assert_eq!(c.photo(ids[0]).unwrap().stack, None, "a stack of one is no stack");
        // Moving a photo to a new stack takes it out of the old one.
        c.stack(&[ids[0], ids[1], ids[3]]);
        c.stack(&[ids[3], ids[4]]);
        assert_eq!(c.photo(ids[3]).unwrap().stack, Some(ids[3]));
        assert_eq!(c.photo(ids[0]).unwrap().stack, Some(ids[0]));
        // Virtual copies are not stacked with their original.
        let copy = c.make_copy(ids[0]).unwrap();
        assert_eq!(c.photo(copy).unwrap().stack, None);
    }

    #[test]
    fn bursts_are_found_by_time_camera_and_folder() {
        let c = Catalog::open_memory().unwrap();
        let mk = |n: &str, f: &str, cam: &str, t: i64| Photo { camera: cam.into(), ..photo(n, f, t) };
        for p in [
            mk("a1", "/p", "X", 1000), mk("a2", "/p", "X", 1001), mk("a3", "/p", "X", 1002),
            mk("b1", "/p", "X", 1100), // alone
            mk("c1", "/p", "X", 1200), mk("c2", "/p", "X", 1200),
            mk("d1", "/p", "Y", 1200), // another camera at the same moment
            mk("e1", "/q", "X", 1200), // another folder
            mk("n1", "/p", "X", 0), mk("n2", "/p", "X", 0), // no time
        ] {
            c.insert(&p).unwrap();
        }
        let all = c.query(&Filter::default());
        let names = |g: &Vec<i64>| g.iter().map(|id| all.iter().find(|p| p.id == *id).unwrap().name.clone()).collect::<Vec<_>>();
        let mut groups: Vec<Vec<String>> = burst_groups(&all, 2).iter().map(names).collect();
        groups.sort();
        assert_eq!(groups, vec![vec!["a1", "a2", "a3"], vec!["c1", "c2"]]);
        assert_eq!(c.auto_stack(&all, 2), 2);
        let after = c.query(&Filter::default());
        assert!(burst_groups(&after, 2).is_empty(), "already stacked photos are left alone");
        assert_eq!(after.iter().filter(|p| p.stack.is_some()).count(), 5);
    }

    #[test]
    fn same_path_is_added_once() {
        let c = sample();
        assert_eq!(c.insert(&photo("a.jpg", "/p/trip", 5)).unwrap(), None);
        assert_eq!(c.count(), 3);
    }

    #[test]
    fn sorting_and_scopes() {
        let c = sample();
        let names = |f: &Filter| c.query(f).into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(names(&Filter::default()), ["a.jpg", "b.jpg", "c.jpg"]);
        assert_eq!(names(&Filter { sort: Sort::Oldest, ..Default::default() }), ["c.jpg", "b.jpg", "a.jpg"]);
        assert_eq!(names(&Filter { scope: Scope::Folder("/p/home".into()), ..Default::default() }), ["c.jpg"]);
        assert_eq!(names(&Filter { scope: Scope::Year(2020), ..Default::default() }), ["b.jpg"]);
        assert_eq!(c.years().len(), 3);
        assert_eq!(c.folders().len(), 2);
    }

    #[test]
    fn search_finds_names_and_cameras_and_treats_symbols_as_text() {
        let c = sample();
        assert_eq!(c.query(&Filter { text: "nikon".into(), ..Default::default() }).len(), 1);
        assert_eq!(c.query(&Filter { text: "trip b".into(), ..Default::default() }).len(), 1);
        assert_eq!(c.query(&Filter { text: "%".into(), ..Default::default() }).len(), 0);
    }

    #[test]
    fn ratings_flags_labels() {
        let c = sample();
        let all = c.query(&Filter::default());
        let ids: Vec<i64> = all.iter().map(|p| p.id).collect();
        c.set_rating(&ids[..2], 4);
        c.set_rating(&ids[2..], 9);
        assert_eq!(c.photo(ids[0]).unwrap().rating, 4);
        assert_eq!(c.photo(ids[2]).unwrap().rating, 5);
        assert_eq!(c.query(&Filter { min_rating: 5, ..Default::default() }).len(), 1);
        c.set_flag(&ids[..1], -1);
        assert_eq!(c.query(&Filter::default()).len(), 2);
        assert_eq!(c.query(&Filter { rejected_only: true, ..Default::default() }).len(), 1);
        c.set_flag(&ids[1..2], 1);
        assert_eq!(c.query(&Filter { picked_only: true, ..Default::default() }).len(), 1);
        c.set_label(&ids[1..2], 3);
        assert_eq!(c.query(&Filter { label: Some(3), ..Default::default() }).len(), 1);
    }

    #[test]
    fn edits_are_saved_loaded_and_cleared() {
        use crate::develop::Edit;
        let c = sample();
        let id = c.query(&Filter::default())[0].id;
        assert!(c.photo(id).unwrap().edit.is_none());
        c.set_edit(&[id], &Edit { exposure: 1.0, ..Default::default() });
        assert_eq!(c.photo(id).unwrap().edit.unwrap().exposure, 1.0);
        c.set_edit(&[id], &Edit { exposure: 2.0, ..Default::default() });
        assert_eq!(c.photo(id).unwrap().edit.unwrap().exposure, 2.0);
        c.set_edit(&[id], &Edit::default());
        assert!(c.photo(id).unwrap().edit.is_none());
        c.set_edit(&[id], &Edit { vignette: 5.0, ..Default::default() });
        c.remove(&[id]);
        assert_eq!(c.count(), 2);
    }

    #[test]
    fn albums_keep_photos_and_forget_them_with_the_photo() {
        let c = sample();
        let ids: Vec<i64> = c.query(&Filter::default()).iter().map(|p| p.id).collect();
        let a = c.create_album(" Best ").unwrap();
        assert_eq!(c.create_album("Best"), Some(a));
        assert_eq!(c.create_album("  "), None);
        c.add_to_album(a, &ids[..2]);
        c.add_to_album(a, &ids[..1]);
        assert_eq!(c.albums(), vec![(a, "Best".to_string(), 2)]);
        assert_eq!(c.query(&Filter { scope: Scope::Album(a), ..Default::default() }).len(), 2);
        c.remove_from_album(a, &ids[..1]);
        c.remove(&ids[1..2]);
        assert_eq!(c.albums()[0].2, 0);
        c.delete_album(a);
        assert!(c.albums().is_empty());
        assert_eq!(c.count(), 2);
    }

    #[test]
    fn a_picked_camera_profile_is_remembered_per_file_and_can_be_cleared() {
        let c = Catalog::open_memory().unwrap();
        let id = c.insert(&photo("a.cr2", "/p", 1_500_000_000)).unwrap().unwrap();
        let path = c.photo(id).unwrap().path;
        assert_eq!(c.photo(id).unwrap().profile, None);
        c.set_camera_profile(&path, Some("Canon EOS 5D Mark III"), None);
        assert_eq!(c.photo(id).unwrap().profile.as_deref(), Some("Canon EOS 5D Mark III"));
        c.set_camera_profile(&path, None, None);
        assert_eq!(c.photo(id).unwrap().profile, None);
    }
}
