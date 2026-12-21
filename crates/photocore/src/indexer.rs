//! Scan source folders and run the models over new/changed photos.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, UNIX_EPOCH};

use anyhow::{anyhow, Result};
use rayon::prelude::*;
use rusqlite::{params, Connection, OptionalExtension};

use crate::clip::ClipModel;
use crate::db::{get_settings, Library, Settings};
use crate::face::{face_thumb, FaceModel};
use crate::imageio::{self, Loaded};
use crate::runtime::default_threads;
use crate::vecmath::to_bytes;

const MIN_FILE_BYTES: u64 = 4 * 1024;
const DECODE_MAX_SIDE: u32 = 1920;
const THUMB_SIDE: u32 = 360;

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Progress {
    pub phase: &'static str, // "scan" | "index" | "people" | "done"
    pub done: usize,
    pub total: usize,
    pub current: Option<String>,
    pub errors: usize,
    pub eta_secs: Option<u64>,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct ScanResult {
    pub found: usize,
    pub added: usize,
    pub changed: usize,
    pub missing: usize,
}

fn mtime(m: &std::fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn skip_dir(p: &Path, data_dir: &Path) -> bool {
    p.starts_with(data_dir)
        || p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with('.') || n == "@eaDir" || n == "$RECYCLE.BIN").unwrap_or(false)
}

/// Walk every source folder and sync the `photos` table with what is on disk.
pub fn scan(lib: &Library, cancel: &AtomicBool, progress: &mut dyn FnMut(&Progress)) -> Result<ScanResult> {
    let mut c = lib.conn()?;
    let sources: Vec<(i64, String)> =
        c.prepare("SELECT id, path FROM sources")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut res = ScanResult::default();
    let mut seen = std::collections::HashSet::new();
    let tx = c.transaction()?;
    for (sid, root) in sources {
        let walker = walkdir::WalkDir::new(&root).follow_links(false).into_iter();
        for e in walker.filter_entry(|e| !(e.file_type().is_dir() && e.depth() > 0 && skip_dir(e.path(), &lib.data_dir))) {
            if cancel.load(Ordering::Relaxed) {
                return Err(anyhow!("cancelled"));
            }
            let Ok(e) = e else { continue };
            if !e.file_type().is_file() || !imageio::is_supported(e.path()) {
                continue;
            }
            let Ok(m) = std::fs::metadata(e.path()) else { continue };
            if m.len() < MIN_FILE_BYTES {
                continue;
            }
            let path = e.path().to_string_lossy().to_string();
            let (size, mt) = (m.len() as i64, mtime(&m));
            res.found += 1;
            if res.found % 500 == 0 {
                progress(&Progress { phase: "scan", done: res.found, current: Some(path.clone()), ..Default::default() });
            }
            let old: Option<(i64, i64, i64)> = tx
                .query_row("SELECT id, size, mtime FROM photos WHERE path=?1", [&path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()?;
            match old {
                None => {
                    tx.execute("INSERT INTO photos(source_id,path,size,mtime) VALUES(?1,?2,?3,?4)", params![sid, path, size, mt])?;
                    seen.insert(tx.last_insert_rowid());
                    res.added += 1;
                }
                Some((id, s, t)) => {
                    seen.insert(id);
                    if s != size || t != mt {
                        reset_photo(&tx, id)?;
                        tx.execute("UPDATE photos SET size=?2, mtime=?3, missing=0 WHERE id=?1", params![id, size, mt])?;
                        res.changed += 1;
                    } else {
                        tx.execute("UPDATE photos SET missing=0 WHERE id=?1 AND missing=1", [id])?;
                    }
                }
            }
        }
    }
    let all: Vec<i64> = tx.prepare("SELECT id FROM photos WHERE missing=0")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for id in all.into_iter().filter(|id| !seen.contains(id)) {
        tx.execute("UPDATE photos SET missing=1 WHERE id=?1", [id])?;
        res.missing += 1;
    }
    tx.commit()?;
    Ok(res)
}

fn reset_photo(c: &Connection, id: i64) -> Result<()> {
    c.execute("DELETE FROM clip WHERE photo_id=?1", [id])?;
    c.execute("DELETE FROM faces WHERE photo_id=?1", [id])?;
    c.execute("DELETE FROM face_done WHERE photo_id=?1", [id])?;
    c.execute("UPDATE photos SET hash=NULL, width=NULL, thumb=0, error=NULL WHERE id=?1", [id])?;
    Ok(())
}

const SCREENSHOT_NAMES: &[&str] =
    &["screenshot", "screen shot", "screen_shot", "screencap", "ภาพหน้าจอ", "スクリーンショット", "截屏", "屏幕截图", "스크린샷"];

/// Metadata signal for screenshots: 2 = file name says so (certain),
/// 1 = PNG without camera EXIF in a screen-like aspect ratio (hint), 0 = no.
pub fn screenshot_signal(path: &Path, l: &Loaded) -> u8 {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if SCREENSHOT_NAMES.iter().any(|s| name.contains(s)) {
        return 2;
    }
    let (a, b) = (l.width.max(l.height) as f32, l.width.min(l.height).max(1) as f32);
    let ratio = a / b;
    if l.format == "png" && l.exif.camera.is_none() && b >= 600.0 && (1.55..=2.35).contains(&ratio) {
        return 1;
    }
    0
}

struct Decoded {
    id: i64,
    path: PathBuf,
    result: Result<(Loaded, String)>, // image + blake3 hash
}

struct Work {
    id: i64,
    path: PathBuf,
    need_meta: bool,
    need_thumb: bool,
    need_clip: bool,
    need_face: bool,
}

/// Re-derive categories from stored embeddings when the shipped taxonomy or
/// thresholds changed (cheap: no model run). Screenshot file-name rule is kept.
pub fn reclassify_if_needed(c: &mut Connection, st: &Settings) -> Result<usize> {
    let Some(spec) = crate::registry::clip_spec(&st.clip_model) else { return Ok(0) };
    let Some(labels) = crate::registry::labels(&st.clip_model) else { return Ok(0) };
    let stamp = format!("{}:{}:{}", crate::registry::taxonomy().version, spec.min_confidence, spec.logit_scale);
    let key = format!("labels:{}", st.clip_model);
    let old: Option<String> = c.query_row("SELECT value FROM meta WHERE key=?1", [&key], |r| r.get(0)).optional()?;
    if old.as_deref() == Some(stamp.as_str()) {
        return Ok(0);
    }
    let rows: Vec<(i64, Vec<u8>, i64)> = c
        .prepare("SELECT c.photo_id, c.emb, p.is_screenshot FROM clip c JOIN photos p ON p.id=c.photo_id WHERE c.model=?1")?
        .query_map([&st.clip_model], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let tx = c.transaction()?;
    let si = labels.keys.iter().position(|k| k == "screenshot").unwrap_or(0);
    for (id, emb, shot) in &rows {
        let mut p = crate::clip::classify(spec, labels, &crate::vecmath::from_bytes(emb));
        if *shot == 2 || (*shot == 1 && p.probs[si] >= 0.15) {
            p.category = "screenshot".into();
        }
        tx.execute("UPDATE clip SET category=?3, confidence=?4 WHERE photo_id=?1 AND model=?2", params![id, st.clip_model, p.category, p.confidence])?;
    }
    tx.execute("INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, stamp])?;
    tx.commit()?;
    Ok(rows.len())
}

/// Run the configured models over every photo that is missing results.
pub fn index(lib: &Library, cancel: &AtomicBool, progress: &mut dyn FnMut(&Progress)) -> Result<()> {
    let mut c = lib.conn()?;
    let st: Settings = get_settings(&c)?;
    reclassify_if_needed(&mut c, &st)?;
    let work: Vec<Work> = c
        .prepare(
            "SELECT p.id, p.path, p.width IS NULL, p.thumb = 0,
               NOT EXISTS(SELECT 1 FROM clip x WHERE x.photo_id=p.id AND x.model=?1),
               NOT EXISTS(SELECT 1 FROM face_done x WHERE x.photo_id=p.id AND x.model=?2)
             FROM photos p WHERE p.missing=0 AND p.error IS NULL ORDER BY p.id",
        )?
        .query_map(params![st.clip_model, st.face_model], |r| {
            Ok(Work {
                id: r.get(0)?,
                path: PathBuf::from(r.get::<_, String>(1)?),
                need_meta: r.get(2)?,
                need_thumb: r.get(3)?,
                need_clip: r.get(4)?,
                need_face: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|w| w.need_meta || w.need_thumb || w.need_clip || w.need_face)
        .collect();
    let total = work.len();
    if total == 0 {
        return Ok(());
    }
    progress(&Progress { phase: "index", total, current: Some("กำลังโหลดโมเดล…".into()), ..Default::default() });

    let threads = default_threads();
    let mut clip = if work.iter().any(|w| w.need_clip) {
        Some(ClipModel::load(&lib.model_dir, &st.clip_model, st.device, threads)?)
    } else {
        None
    };
    let mut face = if work.iter().any(|w| w.need_face) {
        Some(FaceModel::load(&lib.model_dir, &st.face_model, st.device, threads)?)
    } else {
        None
    };

    // Decode on a rayon pool while the models run on this thread.
    let (txd, rxd) = crossbeam_channel::bounded::<Decoded>(12);
    let jobs: Vec<(i64, PathBuf)> = work.iter().map(|w| (w.id, w.path.clone())).collect();
    let by_id: std::collections::HashMap<i64, &Work> = work.iter().map(|w| (w.id, w)).collect();
    std::thread::scope(|scope| -> Result<()> {
        scope.spawn(move || {
            let pool = rayon::ThreadPoolBuilder::new().num_threads((threads / 2).max(2)).build().unwrap();
            pool.install(|| {
                jobs.par_iter().for_each_with(txd, |tx, (id, path)| {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let result = std::fs::read(path).map_err(anyhow::Error::from).and_then(|bytes| {
                        let hash = blake3::hash(&bytes).to_hex().to_string();
                        Ok((imageio::load_bytes(&bytes, DECODE_MAX_SIDE)?, hash))
                    });
                    let _ = tx.send(Decoded { id: *id, path: path.clone(), result });
                })
            });
        });

        let mut conn = lib.conn()?;
        let mut done = 0usize;
        let mut errors = 0usize;
        let started = Instant::now();
        let mut tx = conn.transaction()?;
        for d in rxd.iter() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let w = by_id[&d.id];
            let r = d.result.and_then(|(img, hash)| {
                process_one(lib, &tx, &st, w, &d.path, &img, &hash, clip.as_mut(), face.as_mut())
            });
            if let Err(e) = r {
                errors += 1;
                tx.execute("UPDATE photos SET error=?2 WHERE id=?1", params![d.id, format!("{e:#}")])?;
            }
            done += 1;
            if done.is_multiple_of(16) {
                tx.commit()?;
                tx = conn.transaction()?;
            }
            let el = started.elapsed().as_secs_f64();
            let eta = if done >= 4 { Some((el / done as f64 * (total - done) as f64) as u64) } else { None };
            progress(&Progress { phase: "index", done, total, current: Some(d.path.to_string_lossy().into()), errors, eta_secs: eta });
        }
        tx.commit()?;
        // drain so the decoder threads can finish promptly after a cancel
        for _ in rxd.iter() {}
        Ok(())
    })?;
    if cancel.load(Ordering::Relaxed) {
        return Err(anyhow!("cancelled"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_one(
    lib: &Library,
    c: &Connection,
    st: &Settings,
    w: &Work,
    path: &Path,
    img: &Loaded,
    hash: &str,
    clip: Option<&mut ClipModel>,
    face: Option<&mut FaceModel>,
) -> Result<()> {
    if w.need_meta {
        c.execute(
            "UPDATE photos SET hash=?2, width=?3, height=?4, format=?5, taken_at=?6, camera=?7, is_screenshot=?8 WHERE id=?1",
            params![w.id, hash, img.width, img.height, img.format, img.exif.taken_at, img.exif.camera, screenshot_signal(path, img)],
        )?;
    }
    if w.need_thumb {
        imageio::save_thumb(&img.rgb, THUMB_SIDE, &lib.thumb_path(w.id))?;
        if img.format == "heic" {
            imageio::save_thumb(&img.rgb, DECODE_MAX_SIDE, &lib.preview_path(w.id))?;
        }
        c.execute("UPDATE photos SET thumb=1 WHERE id=?1", [w.id])?;
    }
    if w.need_clip {
        if let Some(m) = clip {
            let emb = m.embed(&img.rgb)?;
            let mut p = m.classify(&emb);
            let shot = screenshot_signal(path, img);
            let si = m.labels.keys.iter().position(|k| k == "screenshot").unwrap_or(0);
            if shot == 2 || (shot == 1 && p.probs[si] >= 0.15) {
                p.category = "screenshot".into();
                p.confidence = p.confidence.max(p.probs[si]);
            }
            c.execute(
                "INSERT OR REPLACE INTO clip(photo_id,model,emb,category,confidence) VALUES(?1,?2,?3,?4,?5)",
                params![w.id, st.clip_model, to_bytes(&emb), p.category, p.confidence],
            )?;
        }
    }
    if w.need_face {
        if let Some(m) = face {
            let scale = img.width as f32 / img.rgb.width() as f32; // back to original pixels
            for d in m.detect(&img.rgb)? {
                let emb = m.embed(&img.rgb, &d)?;
                c.execute(
                    "INSERT INTO faces(photo_id,model,x1,y1,x2,y2,score,min_side,emb) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                    params![
                        w.id, st.face_model,
                        d.bbox[0] * scale, d.bbox[1] * scale, d.bbox[2] * scale, d.bbox[3] * scale,
                        d.score, d.min_side() * scale, to_bytes(&emb)
                    ],
                )?;
                let fid = c.last_insert_rowid();
                let t = face_thumb(&img.rgb, &d, 160);
                imageio::save_thumb(&t, 160, &lib.face_thumb_path(fid))?;
            }
            c.execute("INSERT OR IGNORE INTO face_done(photo_id,model) VALUES(?1,?2)", params![w.id, st.face_model])?;
        }
    }
    Ok(())
}
