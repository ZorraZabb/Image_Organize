//! Download model files from Hugging Face on first use (sha256-verified).

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{anyhow, bail, Context, Result};
use sha2::{Digest, Sha256};

use crate::registry::{self, ModelFile};

#[derive(Debug, Clone, serde::Serialize)]
pub struct ModelStatus {
    pub id: String,
    pub kind: &'static str,
    pub installed: bool,
    pub download_bytes: u64,
}

/// Suffix for a CLIP model's optional text encoder, e.g. "ViT-B-16-SigLIP2__webli#search".
pub const SEARCH_SUFFIX: &str = "#search";

/// Folder of a model id (the text encoder lives next to the image encoder).
fn dir_for(model_dir: &Path, id: &str) -> PathBuf {
    model_dir.join(id.strip_suffix(SEARCH_SUFFIX).unwrap_or(id))
}

fn files_for(id: &str) -> Option<(&'static str, &'static str, &'static [ModelFile])> {
    if let Some(base) = id.strip_suffix(SEARCH_SUFFIX) {
        let c = registry::clip_spec(base)?;
        return c.search.as_ref().map(|s| ("search", c.repo.as_str(), s.files.as_slice()));
    }
    if let Some(c) = registry::clip_spec(id) {
        return Some(("clip", c.repo.as_str(), c.files.as_slice()));
    }
    registry::face_spec(id).map(|f| ("face", f.repo.as_str(), f.files.as_slice()))
}

fn marker(dir: &Path, f: &ModelFile) -> PathBuf {
    dir.join(format!("{}.verified", f.path.replace('/', "_")))
}

fn file_ok(dir: &Path, f: &ModelFile) -> bool {
    let p = dir.join(&f.path);
    p.metadata().map(|m| m.len() == f.size).unwrap_or(false) && marker(dir, f).exists()
}

pub fn status(model_dir: &Path, id: &str) -> Option<ModelStatus> {
    let (kind, _, files) = files_for(id)?;
    let dir = dir_for(model_dir, id);
    let missing: u64 = files.iter().filter(|f| !file_ok(&dir, f)).map(|f| f.size).sum();
    Some(ModelStatus { id: id.to_string(), kind, installed: missing == 0, download_bytes: missing })
}

fn sha256_file(p: &Path) -> Result<String> {
    let mut h = Sha256::new();
    let mut f = File::open(p)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Make sure every file of model `id` is present; `progress(done_bytes, total_bytes)`.
pub fn ensure(model_dir: &Path, id: &str, cancel: &AtomicBool, mut progress: impl FnMut(u64, u64)) -> Result<()> {
    let (_, repo, files) = files_for(id).ok_or_else(|| anyhow!("unknown model {id}"))?;
    let dir = dir_for(model_dir, id);
    let total: u64 = files.iter().filter(|f| !file_ok(&dir, f)).map(|f| f.size).sum();
    let mut done = 0u64;
    for f in files {
        if file_ok(&dir, f) {
            continue;
        }
        let dest = dir.join(&f.path);
        std::fs::create_dir_all(dest.parent().unwrap())?;
        // A file already on disk with the right size (e.g. copied in manually) only needs verifying.
        if dest.metadata().map(|m| m.len() != f.size).unwrap_or(true) {
            let part = dest.with_extension("part");
            let url = format!("https://huggingface.co/{repo}/resolve/main/{}", f.path);
            let mut res = ureq::get(&url).call().with_context(|| format!("download {url}"))?;
            let mut reader = res.body_mut().as_reader();
            let mut out = File::create(&part)?;
            let mut buf = vec![0u8; 1 << 20];
            loop {
                if cancel.load(Ordering::Relaxed) {
                    drop(out);
                    let _ = std::fs::remove_file(&part);
                    bail!("cancelled");
                }
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n])?;
                done += n as u64;
                progress(done, total);
            }
            out.flush()?;
            drop(out);
            std::fs::rename(&part, &dest)?;
        } else {
            done += f.size;
        }
        let got = sha256_file(&dest)?;
        if got != f.sha256 {
            let _ = std::fs::remove_file(&dest);
            bail!("checksum mismatch for {}/{} — please retry", id, f.path);
        }
        File::create(marker(&dir, f))?;
        progress(done, total);
    }
    Ok(())
}
