//! SQLite library database. Originals are never modified: everything the app
//! "organises" (categories, people, albums) lives here.

use std::path::{Path, PathBuf};

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sources (
  id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, added_at TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE IF NOT EXISTS photos (
  id INTEGER PRIMARY KEY,
  source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  path TEXT UNIQUE NOT NULL,
  size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  hash TEXT, width INTEGER, height INTEGER, format TEXT,
  taken_at TEXT, camera TEXT,
  is_screenshot INTEGER NOT NULL DEFAULT 0,
  thumb INTEGER NOT NULL DEFAULT 0,
  error TEXT,
  missing INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS photos_hash ON photos(hash);
CREATE TABLE IF NOT EXISTS clip (
  photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE,
  model TEXT NOT NULL, emb BLOB NOT NULL, category TEXT NOT NULL, confidence REAL NOT NULL,
  PRIMARY KEY (photo_id, model));
CREATE TABLE IF NOT EXISTS category_override (
  photo_id INTEGER PRIMARY KEY REFERENCES photos(id) ON DELETE CASCADE, category TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS category_names (key TEXT PRIMARY KEY, name TEXT, hidden INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS persons (
  id INTEGER PRIMARY KEY, name TEXT, cover_face_id INTEGER, hidden INTEGER NOT NULL DEFAULT 0,
  created_at TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE IF NOT EXISTS faces (
  id INTEGER PRIMARY KEY,
  photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE,
  model TEXT NOT NULL,
  x1 REAL, y1 REAL, x2 REAL, y2 REAL, score REAL, min_side REAL,
  emb BLOB NOT NULL,
  person_id INTEGER REFERENCES persons(id) ON DELETE SET NULL,
  confirmed INTEGER NOT NULL DEFAULT 0,      -- user put this face here: never auto-moved
  rejected_person INTEGER);                  -- user said "not this person"
CREATE INDEX IF NOT EXISTS faces_person ON faces(person_id);
CREATE INDEX IF NOT EXISTS faces_photo ON faces(photo_id);
CREATE TABLE IF NOT EXISTS face_done (
  photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE, model TEXT NOT NULL,
  PRIMARY KEY (photo_id, model));
CREATE TABLE IF NOT EXISTS albums (id INTEGER PRIMARY KEY, name TEXT NOT NULL, created_at TEXT DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE IF NOT EXISTS album_photos (
  album_id INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
  photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE,
  PRIMARY KEY (album_id, photo_id));
CREATE TABLE IF NOT EXISTS exports (
  id INTEGER PRIMARY KEY, at TEXT DEFAULT CURRENT_TIMESTAMP, target TEXT, mode TEXT, copied INTEGER, skipped INTEGER);
"#;

/// Everything on disk that belongs to one library (db, thumbnails, models).
#[derive(Debug, Clone)]
pub struct Library {
    pub data_dir: PathBuf,
    pub model_dir: PathBuf,
}

impl Library {
    pub fn open(data_dir: &Path, model_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        std::fs::create_dir_all(model_dir)?;
        let lib = Self { data_dir: data_dir.to_path_buf(), model_dir: model_dir.to_path_buf() };
        lib.conn()?.execute_batch(SCHEMA)?;
        Ok(lib)
    }

    pub fn conn(&self) -> Result<Connection> {
        let c = Connection::open(self.data_dir.join("library.sqlite"))?;
        c.busy_timeout(std::time::Duration::from_secs(30))?;
        c.execute_batch("PRAGMA foreign_keys = ON;")?;
        Ok(c)
    }

    pub fn thumb_path(&self, photo_id: i64) -> PathBuf {
        self.data_dir.join("thumbs").join(format!("{}", photo_id / 1000)).join(format!("{photo_id}.jpg"))
    }

    /// Large JPEG for formats the webview can't display (HEIC).
    pub fn preview_path(&self, photo_id: i64) -> PathBuf {
        self.data_dir.join("previews").join(format!("{}", photo_id / 1000)).join(format!("{photo_id}.jpg"))
    }

    pub fn face_thumb_path(&self, face_id: i64) -> PathBuf {
        self.data_dir.join("faces").join(format!("{}", face_id / 1000)).join(format!("{face_id}.jpg"))
    }
}

// ------------------------------------------------------------------ settings
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    pub clip_model: String,
    pub face_model: String,
    pub device: crate::runtime::Device,
    /// cosine distance for "same person"; lower = stricter
    pub face_distance: f32,
    pub face_min_photos: usize,
    /// faces smaller than this (pixels, original image) are kept but not grouped
    pub face_min_size: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            clip_model: "ViT-B-16-SigLIP2__webli".into(),
            face_model: "buffalo_l".into(),
            device: Default::default(),
            face_distance: 0.5,
            face_min_photos: 3,
            face_min_size: 40.0,
        }
    }
}

pub fn get_settings(c: &Connection) -> Result<Settings> {
    let v: Option<String> = c.query_row("SELECT value FROM meta WHERE key='settings'", [], |r| r.get(0)).optional()?;
    Ok(v.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
}

pub fn set_settings(c: &Connection, s: &Settings) -> Result<()> {
    c.execute(
        "INSERT INTO meta(key,value) VALUES('settings',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![serde_json::to_string(s)?],
    )?;
    Ok(())
}
