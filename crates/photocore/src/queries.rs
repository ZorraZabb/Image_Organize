//! Read models + small edits used by the UI.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::{Library, Settings};
use crate::registry::taxonomy;

/// SQL expression: the category a photo is shown under (user override wins).
const EFFECTIVE_CAT: &str =
    "COALESCE((SELECT o.category FROM category_override o WHERE o.photo_id=p.id), (SELECT c.category FROM clip c WHERE c.photo_id=p.id AND c.model=?1))";

#[derive(Debug, Serialize)]
pub struct Overview {
    pub sources: Vec<Source>,
    pub photos: i64,
    pub pending: i64,
    pub errors: i64,
    pub missing: i64,
    pub people: i64,
    pub duplicates: i64,
}

#[derive(Debug, Serialize)]
pub struct Source {
    pub id: i64,
    pub path: String,
    pub photos: i64,
}

pub fn overview(c: &Connection, st: &Settings) -> Result<Overview> {
    let one = |sql: &str| -> Result<i64> { Ok(c.query_row(sql, params![st.clip_model, st.face_model], |r| r.get(0))?) };
    let sources = c
        .prepare("SELECT s.id, s.path, (SELECT COUNT(*) FROM photos p WHERE p.source_id=s.id AND p.missing=0) FROM sources s ORDER BY s.path")?
        .query_map([], |r| Ok(Source { id: r.get(0)?, path: r.get(1)?, photos: r.get(2)? }))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Overview {
        sources,
        photos: one("SELECT COUNT(*) FROM photos WHERE missing=0 AND ?1 IS NOT NULL AND ?2 IS NOT NULL")?,
        pending: one(
            "SELECT COUNT(*) FROM photos p WHERE p.missing=0 AND p.error IS NULL AND (
               NOT EXISTS(SELECT 1 FROM clip x WHERE x.photo_id=p.id AND x.model=?1) OR
               NOT EXISTS(SELECT 1 FROM face_done x WHERE x.photo_id=p.id AND x.model=?2))",
        )?,
        errors: one("SELECT COUNT(*) FROM photos WHERE missing=0 AND error IS NOT NULL AND ?1 IS NOT NULL AND ?2 IS NOT NULL")?,
        missing: one("SELECT COUNT(*) FROM photos WHERE missing=1 AND ?1 IS NOT NULL AND ?2 IS NOT NULL")?,
        people: one("SELECT COUNT(*) FROM persons WHERE hidden=0 AND ?1 IS NOT NULL AND ?2 IS NOT NULL")?,
        duplicates: one(
            "SELECT COALESCE(SUM(n-1),0) FROM (SELECT COUNT(*) n FROM photos WHERE hash IS NOT NULL AND missing=0 AND ?1 IS NOT NULL AND ?2 IS NOT NULL GROUP BY hash HAVING n>1)",
        )?,
    })
}

pub fn add_source(c: &Connection, path: &str) -> Result<()> {
    c.execute("INSERT OR IGNORE INTO sources(path) VALUES(?1)", [path])?;
    Ok(())
}

pub fn remove_source(c: &Connection, id: i64) -> Result<()> {
    c.execute("DELETE FROM sources WHERE id=?1", [id])?;
    Ok(())
}

// --------------------------------------------------------------- categories
#[derive(Debug, Serialize)]
pub struct CategoryInfo {
    pub key: String,
    pub name: String,
    pub default_name: String,
    pub hidden: bool,
    pub count: i64,
    pub cover: Option<String>,
}

pub fn categories(c: &Connection, st: &Settings) -> Result<Vec<CategoryInfo>> {
    categories_with(c, st, None)
}

pub fn categories_with(c: &Connection, st: &Settings, lib: Option<&Library>) -> Result<Vec<CategoryInfo>> {
    let tax = taxonomy();
    let mut out = Vec::new();
    let all = tax.categories.iter().chain(std::iter::once(&tax.fallback));
    let mut q = c.prepare(&format!(
        "SELECT COUNT(*), (SELECT p2.id FROM photos p2 JOIN clip c2 ON c2.photo_id=p2.id AND c2.model=?1
            WHERE p2.missing=0 AND p2.thumb=1 AND c2.category=?2
              AND NOT EXISTS(SELECT 1 FROM category_override o WHERE o.photo_id=p2.id AND o.category<>?2)
            ORDER BY c2.confidence DESC LIMIT 1)
         FROM photos p WHERE p.missing=0 AND {EFFECTIVE_CAT} = ?2"
    ))?;
    for cat in all {
        let (count, cover): (i64, Option<i64>) = q.query_row(params![st.clip_model, cat.key], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let (name, hidden): (Option<String>, bool) = c
            .query_row("SELECT name, hidden FROM category_names WHERE key=?1", [&cat.key], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .unwrap_or((None, false));
        out.push(CategoryInfo {
            key: cat.key.clone(),
            name: name.unwrap_or_else(|| cat.th.clone()),
            default_name: cat.th.clone(),
            hidden,
            count,
            cover: cover.and_then(|id| lib.map(|l| l.thumb_path(id).to_string_lossy().to_string())),
        });
    }
    Ok(out)
}

pub fn rename_category(c: &Connection, key: &str, name: &str) -> Result<()> {
    let name = name.trim();
    c.execute(
        "INSERT INTO category_names(key,name) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET name=excluded.name",
        params![key, if name.is_empty() { None } else { Some(name) }],
    )?;
    Ok(())
}

pub fn hide_category(c: &Connection, key: &str, hidden: bool) -> Result<()> {
    c.execute(
        "INSERT INTO category_names(key,hidden) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET hidden=excluded.hidden",
        params![key, hidden],
    )?;
    Ok(())
}

pub fn set_photo_category(c: &mut Connection, photo_ids: &[i64], key: Option<&str>) -> Result<()> {
    let tx = c.transaction()?;
    for id in photo_ids {
        match key {
            Some(k) => tx.execute("INSERT OR REPLACE INTO category_override(photo_id,category) VALUES(?1,?2)", params![id, k])?,
            None => tx.execute("DELETE FROM category_override WHERE photo_id=?1", [id])?,
        };
    }
    tx.commit()?;
    Ok(())
}

// ------------------------------------------------------------------ photos
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum Filter {
    All,
    Category(String),
    Person(i64),
    Album(i64),
    Duplicates,
    Errors,
}

#[derive(Debug, Serialize)]
pub struct PhotoItem {
    pub id: i64,
    pub path: String,
    pub thumb: Option<String>,
    /// what the viewer should load: a JPEG preview for HEIC, else the original
    pub view: String,
    pub taken_at: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub category: Option<String>,
}

pub fn photos(c: &Connection, lib: &Library, st: &Settings, f: &Filter, offset: i64, limit: i64) -> Result<(i64, Vec<PhotoItem>)> {
    let (cond, arg): (String, rusqlite::types::Value) = match f {
        Filter::All => ("1".into(), rusqlite::types::Value::Null),
        Filter::Category(k) => (format!("{EFFECTIVE_CAT} = ?2"), k.clone().into()),
        Filter::Person(id) => ("p.id IN (SELECT photo_id FROM faces WHERE person_id=?2)".into(), (*id).into()),
        Filter::Album(id) => ("p.id IN (SELECT photo_id FROM album_photos WHERE album_id=?2)".into(), (*id).into()),
        Filter::Duplicates => (
            "p.hash IN (SELECT hash FROM photos WHERE hash IS NOT NULL AND missing=0 GROUP BY hash HAVING COUNT(*)>1)".into(),
            rusqlite::types::Value::Null,
        ),
        Filter::Errors => ("p.error IS NOT NULL".into(), rusqlite::types::Value::Null),
    };
    let order = if matches!(f, Filter::Duplicates) { "p.hash, p.path" } else { "COALESCE(p.taken_at, datetime(p.mtime,'unixepoch')) DESC, p.id DESC" };
    let base = format!("FROM photos p WHERE p.missing=0 AND ({cond}) AND (?2 IS NULL OR 1)");
    let total: i64 = c.query_row(&format!("SELECT COUNT(*) {base}"), params![st.clip_model, arg], |r| r.get(0))?;
    let mut q = c.prepare(&format!(
        "SELECT p.id, p.path, p.thumb, p.taken_at, p.width, p.height, {EFFECTIVE_CAT}, p.format {base} ORDER BY {order} LIMIT ?3 OFFSET ?4"
    ))?;
    let items = q
        .query_map(params![st.clip_model, arg, limit, offset], |r| photo_item(lib, r))?
        .collect::<rusqlite::Result<_>>()?;
    Ok((total, items))
}

/// Photo items for `ids`, in the same order (missing ids are skipped).
pub fn photo_items(c: &Connection, lib: &Library, st: &Settings, ids: &[i64]) -> Result<Vec<PhotoItem>> {
    let mut q = c.prepare(&format!("SELECT p.id, p.path, p.thumb, p.taken_at, p.width, p.height, {EFFECTIVE_CAT}, p.format FROM photos p WHERE p.id=?2"))?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(item) = q.query_row(params![st.clip_model, id], |r| photo_item(lib, r)).optional()? {
            out.push(item);
        }
    }
    Ok(out)
}

fn photo_item(lib: &Library, r: &rusqlite::Row) -> rusqlite::Result<PhotoItem> {
    let id: i64 = r.get(0)?;
    let has_thumb: bool = r.get(2)?;
    let path: String = r.get(1)?;
    let format: Option<String> = r.get(7)?;
    Ok(PhotoItem {
        id,
        view: if format.as_deref() == Some("heic") && has_thumb { lib.preview_path(id).to_string_lossy().to_string() } else { path.clone() },
        path,
        thumb: has_thumb.then(|| lib.thumb_path(id).to_string_lossy().to_string()),
        taken_at: r.get(3)?,
        width: r.get(4)?,
        height: r.get(5)?,
        category: r.get(6)?,
    })
}

#[derive(Debug, Serialize)]
pub struct FaceItem {
    pub id: i64,
    pub photo_id: i64,
    pub person_id: Option<i64>,
    pub person_name: Option<String>,
    pub thumb: String,
    pub bbox: [f64; 4],
}

#[derive(Debug, Serialize)]
pub struct PhotoDetail {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub taken_at: Option<String>,
    pub camera: Option<String>,
    pub category: Option<String>,
    pub confidence: Option<f64>,
    pub overridden: bool,
    pub error: Option<String>,
    pub faces: Vec<FaceItem>,
    pub albums: Vec<i64>,
}

pub fn photo_detail(c: &Connection, lib: &Library, st: &Settings, id: i64) -> Result<PhotoDetail> {
    let mut d = c.query_row(
        &format!(
            "SELECT p.id, p.path, p.size, p.width, p.height, p.taken_at, p.camera, {EFFECTIVE_CAT},
               (SELECT confidence FROM clip WHERE photo_id=p.id AND model=?1),
               EXISTS(SELECT 1 FROM category_override WHERE photo_id=p.id), p.error
             FROM photos p WHERE p.id=?2"
        ),
        params![st.clip_model, id],
        |r| {
            Ok(PhotoDetail {
                id: r.get(0)?,
                path: r.get(1)?,
                size: r.get(2)?,
                width: r.get(3)?,
                height: r.get(4)?,
                taken_at: r.get(5)?,
                camera: r.get(6)?,
                category: r.get(7)?,
                confidence: r.get(8)?,
                overridden: r.get(9)?,
                error: r.get(10)?,
                faces: vec![],
                albums: vec![],
            })
        },
    )?;
    d.faces = faces_where(c, lib, "f.photo_id=?1 AND f.model=?2", params![id, st.face_model], 1000)?;
    d.albums = c.prepare("SELECT album_id FROM album_photos WHERE photo_id=?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(d)
}

fn faces_where(c: &Connection, lib: &Library, cond: &str, p: impl rusqlite::Params, limit: i64) -> Result<Vec<FaceItem>> {
    let mut q = c.prepare(&format!(
        "SELECT f.id, f.photo_id, f.person_id, s.name, f.x1, f.y1, f.x2, f.y2 FROM faces f
         LEFT JOIN persons s ON s.id=f.person_id WHERE {cond} ORDER BY f.score*f.min_side DESC LIMIT {limit}"
    ))?;
    let v = q
        .query_map(p, |r| {
            let id: i64 = r.get(0)?;
            Ok(FaceItem {
                id,
                photo_id: r.get(1)?,
                person_id: r.get(2)?,
                person_name: r.get(3)?,
                thumb: lib.face_thumb_path(id).to_string_lossy().to_string(),
                bbox: [r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?],
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

// ------------------------------------------------------------------ people
#[derive(Debug, Serialize)]
pub struct PersonInfo {
    pub id: i64,
    pub name: Option<String>,
    pub photos: i64,
    pub cover: Option<String>,
    pub hidden: bool,
}

pub fn people(c: &Connection, lib: &Library, include_hidden: bool) -> Result<Vec<PersonInfo>> {
    let mut q = c.prepare(
        "SELECT s.id, s.name, (SELECT COUNT(DISTINCT f.photo_id) FROM faces f JOIN photos p ON p.id=f.photo_id
            WHERE f.person_id=s.id AND p.missing=0) n, s.cover_face_id, s.hidden
         FROM persons s WHERE (?1 OR s.hidden=0) ORDER BY s.name IS NULL, n DESC",
    )?;
    let v = q
        .query_map([include_hidden], |r| {
            let cover: Option<i64> = r.get(3)?;
            Ok(PersonInfo {
                id: r.get(0)?,
                name: r.get(1)?,
                photos: r.get(2)?,
                cover: cover.map(|f| lib.face_thumb_path(f).to_string_lossy().to_string()),
                hidden: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v.into_iter().filter(|p| p.photos > 0).collect())
}

pub fn person_faces(c: &Connection, lib: &Library, person: i64) -> Result<Vec<FaceItem>> {
    faces_where(c, lib, "f.person_id=?1", [person], 2000)
}

pub fn ungrouped_faces(c: &Connection, lib: &Library, st: &Settings, limit: i64) -> Result<Vec<FaceItem>> {
    faces_where(c, lib, "f.person_id IS NULL AND f.model=?1 AND f.min_side >= ?2", params![st.face_model, st.face_min_size], limit)
}

// ------------------------------------------------------------------ albums
#[derive(Debug, Serialize)]
pub struct AlbumInfo {
    pub id: i64,
    pub name: String,
    pub count: i64,
    pub cover: Option<String>,
}

pub fn albums(c: &Connection, lib: &Library) -> Result<Vec<AlbumInfo>> {
    let mut q = c.prepare(
        "SELECT a.id, a.name, (SELECT COUNT(*) FROM album_photos x WHERE x.album_id=a.id),
           (SELECT x.photo_id FROM album_photos x JOIN photos p ON p.id=x.photo_id WHERE x.album_id=a.id AND p.thumb=1 LIMIT 1)
         FROM albums a ORDER BY a.name",
    )?;
    let v = q
        .query_map([], |r| {
            let cover: Option<i64> = r.get(3)?;
            Ok(AlbumInfo { id: r.get(0)?, name: r.get(1)?, count: r.get(2)?, cover: cover.map(|p| lib.thumb_path(p).to_string_lossy().to_string()) })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

pub fn create_album(c: &Connection, name: &str) -> Result<i64> {
    c.execute("INSERT INTO albums(name) VALUES(?1)", [name.trim()])?;
    Ok(c.last_insert_rowid())
}

pub fn rename_album(c: &Connection, id: i64, name: &str) -> Result<()> {
    c.execute("UPDATE albums SET name=?2 WHERE id=?1", params![id, name.trim()])?;
    Ok(())
}

pub fn delete_album(c: &Connection, id: i64) -> Result<()> {
    c.execute("DELETE FROM albums WHERE id=?1", [id])?;
    Ok(())
}

pub fn album_add(c: &mut Connection, id: i64, photos: &[i64]) -> Result<()> {
    let tx = c.transaction()?;
    for p in photos {
        tx.execute("INSERT OR IGNORE INTO album_photos(album_id,photo_id) VALUES(?1,?2)", params![id, p])?;
    }
    tx.commit()?;
    Ok(())
}

pub fn album_remove(c: &mut Connection, id: i64, photos: &[i64]) -> Result<()> {
    let tx = c.transaction()?;
    for p in photos {
        tx.execute("DELETE FROM album_photos WHERE album_id=?1 AND photo_id=?2", params![id, p])?;
    }
    tx.commit()?;
    Ok(())
}

/// (id, path, taken_at, mtime) of one photo in an export group.
pub type GroupPhoto = (i64, String, Option<String>, i64);

/// Photo ids + display name for an export group.
pub fn group_photos(c: &Connection, st: &Settings, f: &Filter) -> Result<(String, Vec<GroupPhoto>)> {
    let name = match f {
        Filter::Category(k) => categories(c, st)?.into_iter().find(|x| &x.key == k).map(|x| x.name).unwrap_or_else(|| k.clone()),
        Filter::Person(id) => c
            .query_row("SELECT COALESCE(name, 'บุคคล ' || id) FROM persons WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_else(|_| format!("บุคคล {id}")),
        Filter::Album(id) => c.query_row("SELECT name FROM albums WHERE id=?1", [id], |r| r.get(0)).unwrap_or_else(|_| format!("อัลบั้ม {id}")),
        Filter::All => "ทั้งหมด".into(),
        Filter::Duplicates => "รูปซ้ำ".into(),
        Filter::Errors => "เปิดไม่ได้".into(),
    };
    let (cond, arg): (String, rusqlite::types::Value) = match f {
        Filter::Category(k) => (format!("{EFFECTIVE_CAT} = ?2"), k.clone().into()),
        Filter::Person(id) => ("p.id IN (SELECT photo_id FROM faces WHERE person_id=?2)".into(), (*id).into()),
        Filter::Album(id) => ("p.id IN (SELECT photo_id FROM album_photos WHERE album_id=?2)".into(), (*id).into()),
        _ => ("1".into(), rusqlite::types::Value::Null),
    };
    let mut q = c.prepare(&format!("SELECT p.id, p.path, p.taken_at, p.mtime FROM photos p WHERE p.missing=0 AND ({cond}) AND (?2 IS NULL OR 1)"))?;
    let v = q
        .query_map(params![st.clip_model, arg], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok((name, v))
}
