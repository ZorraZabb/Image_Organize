//! Export = copy (or hard-link) photos into folders under a target PATH.
//! Originals are never moved, renamed or deleted, and nothing is overwritten.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{bail, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db::Settings;
use crate::queries::{group_photos, Filter};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Copy,
    /// Same drive only: takes no extra space; falls back to copy across drives.
    Hardlink,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub groups: Vec<Filter>,
    pub target: PathBuf,
    pub mode: Mode,
    pub by_year: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanItem {
    pub src: PathBuf,
    pub dest: PathBuf,
    pub size: u64,
    /// destination already holds this exact file (from a previous export)
    pub exists: bool,
}

#[derive(Debug, Serialize)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    pub folders: Vec<(String, usize)>,
    pub new_bytes: u64,
    pub free_bytes: Option<u64>,
}

pub fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '_' } else { c })
        .collect();
    let s = s.trim().trim_end_matches('.').to_string();
    if s.is_empty() { "_".into() } else { s }
}

fn year_of(taken: &Option<String>, mtime: i64) -> String {
    if let Some(t) = taken {
        if t.len() >= 4 {
            return t[..4].to_string();
        }
    }
    // days since epoch -> civil year (good enough for folder names)
    let y = 1970 + (mtime as f64 / 31_556_952.0).floor() as i64;
    y.to_string()
}

pub fn plan(c: &Connection, st: &Settings, req: &Request) -> Result<Plan> {
    if req.target.as_os_str().is_empty() {
        bail!("ยังไม่ได้เลือกโฟลเดอร์ปลายทาง");
    }
    let mut items = Vec::new();
    let mut folders = Vec::new();
    for g in &req.groups {
        let (name, photos) = group_photos(c, st, g)?;
        let base = req.target.join(sanitize(&name));
        folders.push((name, photos.len()));
        let mut taken: HashMap<PathBuf, HashSet<String>> = HashMap::new();
        for (_, src, taken_at, mtime) in photos {
            let src = PathBuf::from(src);
            let dir = if req.by_year { base.join(year_of(&taken_at, mtime)) } else { base.clone() };
            let size = std::fs::metadata(&src).map(|m| m.len()).unwrap_or(0);
            let used = taken.entry(dir.clone()).or_default();
            let file = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "photo".into());
            let (stem, ext) = match file.rsplit_once('.') {
                Some((a, b)) => (a.to_string(), format!(".{b}")),
                None => (file.clone(), String::new()),
            };
            let mut n = 1;
            let (dest, exists) = loop {
                let cand = if n == 1 { file.clone() } else { format!("{stem} ({n}){ext}") };
                let p = dir.join(&cand);
                if used.contains(&cand.to_lowercase()) {
                    n += 1;
                    continue;
                }
                match std::fs::metadata(&p) {
                    Ok(m) if m.len() == size => break (p, true), // already exported earlier
                    Ok(_) => n += 1,                              // different file: never overwrite
                    Err(_) => break (p, false),
                }
                if n > 9999 {
                    bail!("too many name collisions in {}", dir.display());
                }
            };
            used.insert(dest.file_name().unwrap().to_string_lossy().to_lowercase());
            items.push(PlanItem { src, dest, size, exists });
        }
    }
    let new_bytes = items.iter().filter(|i| !i.exists).map(|i| i.size).sum();
    Ok(Plan { items, folders, new_bytes, free_bytes: free_space(&req.target) })
}

fn free_space(p: &Path) -> Option<u64> {
    let _ = p;
    None // filled in by the app shell (platform specific); kept optional
}

#[derive(Debug, Default, Serialize)]
pub struct Outcome {
    pub copied: usize,
    pub linked: usize,
    pub skipped: usize,
    pub failed: Vec<(String, String)>,
}

pub fn run(plan: &Plan, mode: Mode, cancel: &AtomicBool, mut progress: impl FnMut(usize, usize)) -> Result<Outcome> {
    let mut out = Outcome::default();
    let total = plan.items.len();
    for (i, it) in plan.items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if it.exists {
            out.skipped += 1;
        } else {
            let r = (|| -> std::io::Result<bool> {
                std::fs::create_dir_all(it.dest.parent().unwrap())?;
                if mode == Mode::Hardlink && std::fs::hard_link(&it.src, &it.dest).is_ok() {
                    return Ok(true);
                }
                // copy to a temp name first so a crash never leaves a half-written photo
                let tmp = it.dest.with_extension("partial-copy");
                std::fs::copy(&it.src, &tmp)?;
                std::fs::rename(&tmp, &it.dest)?;
                Ok(false)
            })();
            match r {
                Ok(true) => out.linked += 1,
                Ok(false) => out.copied += 1,
                Err(e) => out.failed.push((it.src.to_string_lossy().into(), e.to_string())),
            }
        }
        progress(i + 1, total);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_names() {
        assert_eq!(sanitize("เอกสาร/ใบเสร็จ"), "เอกสาร_ใบเสร็จ");
        assert_eq!(sanitize("  a:b?. "), "a_b_");
        assert_eq!(sanitize(""), "_");
    }
}
