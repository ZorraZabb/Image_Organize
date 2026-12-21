//! Text search: "ทะเล", "หมาที่ชายหาด", "แม่ ทะเล".
//!
//! Person names in the query are matched against named people (photos must
//! contain all of them); the rest of the query is embedded with the SigLIP2
//! text encoder and compared with the image embeddings stored at index time.

use std::path::Path;

use anyhow::{anyhow, Context, Result};
use ort::session::Session;
use rusqlite::{params, Connection};

use crate::db::{Library, Settings};
use crate::queries::{photo_items, PhotoItem};
use crate::registry::{self, SearchSpec};
use crate::runtime::{self, Device};
use crate::vecmath::{dot, from_bytes, normalize};

/// Always show at least this many ranked results, even below `min_score`.
const MIN_RESULTS: usize = 30;

pub struct TextModel {
    pub clip_id: String,
    sess: Session,
    tok: tokenizers::Tokenizer,
    ctx: usize,
    pad: i32,
    eos: i32,
}

/// open_clip "canonicalize" cleaning used by SigLIP tokenizers:
/// drop ASCII punctuation, lowercase, collapse whitespace.
pub fn canonicalize(s: &str) -> String {
    let no_punct: String = s.chars().filter(|c| !c.is_ascii_punctuation()).collect();
    no_punct.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

impl TextModel {
    pub fn load(model_dir: &Path, clip_id: &str, device: Device) -> Result<Self> {
        let spec = search_spec(clip_id)?;
        let dir = model_dir.join(clip_id).join("textual");
        let tok = tokenizers::Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| anyhow!("tokenizer: {e}"))?;
        let id = |t: &str| tok.token_to_id(t).map(|v| v as i32).ok_or_else(|| anyhow!("tokenizer lacks {t}"));
        let (pad, eos) = (id("<pad>")?, id("<eos>")?);
        // The text encoder runs once per query: a couple of threads is plenty.
        let sess = runtime::session(&dir.join("model.onnx"), device, 4)?;
        Ok(Self { clip_id: clip_id.to_string(), sess, tok, ctx: spec.context_length, pad, eos })
    }

    pub fn token_ids(&self, text: &str) -> Result<Vec<i32>> {
        let enc = self.tok.encode(canonicalize(text), false).map_err(|e| anyhow!("tokenize: {e}"))?;
        let mut ids: Vec<i32> = enc.get_ids().iter().take(self.ctx - 1).map(|&i| i as i32).collect();
        ids.push(self.eos);
        ids.resize(self.ctx, self.pad);
        Ok(ids)
    }

    pub fn embed(&mut self, text: &str) -> Result<Vec<f32>> {
        let ids = self.token_ids(text)?;
        let t = ort::value::Tensor::from_array(([1usize, self.ctx], ids.into_boxed_slice())).map_err(|e| anyhow!("{e}"))?;
        let outs = self.sess.run(ort::inputs!["text" => t]).map_err(|e| anyhow!("text encoder: {e}"))?;
        let (_, data) = outs[0].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let mut v = data.to_vec();
        normalize(&mut v);
        Ok(v)
    }
}

pub fn search_spec(clip_id: &str) -> Result<&'static SearchSpec> {
    registry::clip_spec(clip_id)
        .and_then(|c| c.search.as_ref())
        .ok_or_else(|| anyhow!("โหมดนี้ค้นด้วยข้อความไม่ได้ — เปลี่ยนเป็นโหมด \"มาตรฐาน\" หรือ \"แม่นสุด\""))
}

#[derive(Debug, Default, serde::Serialize)]
pub struct SearchResult {
    /// people recognised in the query (id, name)
    pub people: Vec<(i64, String)>,
    /// the part of the query used for semantic search ("" = names only)
    pub text: String,
    /// semantic part present but the text model isn't installed
    pub needs_model: bool,
    pub items: Vec<PhotoItem>,
}

/// Split "แม่ ทะเล" into (people found, remaining text). Longest names first so
/// "แม่ใหญ่" wins over "แม่".
pub fn parse_people(c: &Connection, query: &str) -> Result<(Vec<(i64, String)>, String)> {
    let mut named: Vec<(i64, String)> = c
        .prepare("SELECT id, name FROM persons WHERE name IS NOT NULL AND hidden=0")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    named.sort_by_key(|(_, n): &(i64, String)| std::cmp::Reverse(n.chars().count()));
    let mut rest = query.to_lowercase();
    let mut found = Vec::new();
    for (id, name) in named {
        let n = name.trim().to_lowercase();
        if !n.is_empty() && rest.contains(&n) {
            rest = rest.replacen(&n, " ", 1);
            found.push((id, name));
        }
    }
    let rest = rest.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok((found, rest))
}

pub fn search(c: &Connection, lib: &Library, st: &Settings, model: Option<&mut TextModel>, query: &str, limit: usize) -> Result<SearchResult> {
    let (people, text) = parse_people(c, query)?;
    let mut res = SearchResult { people: people.clone(), text: text.clone(), ..Default::default() };

    // Candidate photos: those containing every named person mentioned (or all).
    let candidates: Option<std::collections::HashSet<i64>> = if people.is_empty() {
        None
    } else {
        let mut set: Option<std::collections::HashSet<i64>> = None;
        for (pid, _) in &people {
            let ids: std::collections::HashSet<i64> = c
                .prepare("SELECT DISTINCT f.photo_id FROM faces f JOIN photos p ON p.id=f.photo_id WHERE f.person_id=?1 AND p.missing=0")?
                .query_map([pid], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            set = Some(match set {
                None => ids,
                Some(s) => s.intersection(&ids).copied().collect(),
            });
        }
        set
    };

    if text.is_empty() {
        // names only: newest first
        let mut ids: Vec<i64> = candidates.map(|s| s.into_iter().collect()).unwrap_or_default();
        let order: std::collections::HashMap<i64, String> = c
            .prepare("SELECT id, COALESCE(taken_at, datetime(mtime,'unixepoch')) FROM photos WHERE missing=0")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        ids.sort_by(|a, b| order.get(b).cmp(&order.get(a)));
        ids.truncate(limit);
        res.items = photo_items(c, lib, st, &ids)?;
        return Ok(res);
    }

    let Some(model) = model else {
        res.needs_model = true;
        if let Some(cands) = candidates {
            // still useful: show the people's photos unranked
            let ids: Vec<i64> = cands.into_iter().take(limit).collect();
            res.items = photo_items(c, lib, st, &ids)?;
        }
        return Ok(res);
    };
    if model.clip_id != st.clip_model {
        return Err(anyhow!("text model mismatch"));
    }
    let spec = search_spec(&st.clip_model)?;
    let q = model.embed(&text).context("embed query")?;

    let mut stmt = c.prepare("SELECT c.photo_id, c.emb FROM clip c JOIN photos p ON p.id=c.photo_id WHERE c.model=?1 AND p.missing=0")?;
    let mut scored: Vec<(i64, f32)> = stmt
        .query_map(params![st.clip_model], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))?
        .filter_map(|r| r.ok())
        .filter(|(id, _)| candidates.as_ref().map(|s| s.contains(id)).unwrap_or(true))
        .map(|(id, e)| (id, dot(&q, &from_bytes(&e))))
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    // With a person filter the set is already small: keep everything, ranked.
    let keep = if candidates.is_some() {
        scored.len()
    } else {
        scored.iter().take_while(|(_, s)| *s >= spec.min_score).count().max(MIN_RESULTS.min(scored.len()))
    };
    let ids: Vec<i64> = scored.iter().take(keep.min(limit)).map(|(id, _)| *id).collect();
    res.items = photo_items(c, lib, st, &ids)?;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalize_matches_open_clip() {
        assert_eq!(canonicalize("  A photo of a Dog! "), "a photo of a dog");
        assert_eq!(canonicalize("หมา  ที่ทะเล?"), "หมา ที่ทะเล");
    }
}
