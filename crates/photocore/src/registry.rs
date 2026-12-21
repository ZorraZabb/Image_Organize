//! Model registry + taxonomy, embedded at compile time from `resources/`.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipSpec {
    pub id: String,
    pub repo: String,
    pub files: Vec<ModelFile>,
    pub image_size: u32,
    pub resize: String, // "shortest" (resize + center crop) | "squash"
    pub mean: [f32; 3],
    pub std: [f32; 3],
    pub dim: usize,
    pub logit_scale: f32,
    pub min_confidence: f32,
    /// optional text encoder for "search by text" (multilingual SigLIP2 only)
    #[serde(default)]
    pub search: Option<SearchSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchSpec {
    pub files: Vec<ModelFile>,
    pub context_length: usize,
    /// ranked results below this cosine score are dropped (after the first few)
    pub min_score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceSpec {
    pub id: String,
    pub repo: String,
    pub license: String,
    pub files: Vec<ModelFile>,
    pub det_size: u32,
    pub det_threshold: f32,
    pub match_distance: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub th: String,
    pub clip: String,
    pub face: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Registry {
    pub presets: Vec<Preset>,
    pub clip: Vec<ClipSpec>,
    pub face: Vec<FaceSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub key: String,
    pub th: String,
    pub en: String,
}

#[derive(Debug, Clone, Deserialize)]
struct TaxonomyFile {
    version: u32,
    fallback: Category,
    categories: Vec<Category>,
}

#[derive(Debug, Clone)]
pub struct Taxonomy {
    pub version: u32,
    pub fallback: Category,
    pub categories: Vec<Category>,
}

#[derive(Deserialize)]
struct LabelFile {
    model: String,
    categories: Vec<LabelEntry>,
}
#[derive(Deserialize)]
struct LabelEntry {
    key: String,
    emb: Vec<f32>,
}

/// Category text embeddings for one CLIP model (rows in taxonomy order).
#[derive(Debug, Clone)]
pub struct LabelSet {
    pub keys: Vec<String>,
    pub embs: Vec<Vec<f32>>,
}

const MODELS_JSON: &str = include_str!("../../../resources/models.json");
const TAXONOMY_JSON: &str = include_str!("../../../taxonomy/categories.json");
const LABELS: &[(&str, &str)] = &[
    ("ViT-B-32__openai", include_str!("../../../resources/labels/ViT-B-32__openai.json")),
    ("ViT-B-16-SigLIP2__webli", include_str!("../../../resources/labels/ViT-B-16-SigLIP2__webli.json")),
    ("ViT-L-16-SigLIP2-384__webli", include_str!("../../../resources/labels/ViT-L-16-SigLIP2-384__webli.json")),
];

pub fn registry() -> &'static Registry {
    static R: OnceLock<Registry> = OnceLock::new();
    R.get_or_init(|| serde_json::from_str(MODELS_JSON).expect("resources/models.json is valid"))
}

pub fn taxonomy() -> &'static Taxonomy {
    static T: OnceLock<Taxonomy> = OnceLock::new();
    T.get_or_init(|| {
        let f: TaxonomyFile = serde_json::from_str(TAXONOMY_JSON).expect("taxonomy is valid");
        Taxonomy { version: f.version, fallback: f.fallback, categories: f.categories }
    })
}

pub fn clip_spec(id: &str) -> Option<&'static ClipSpec> {
    registry().clip.iter().find(|c| c.id == id)
}

pub fn face_spec(id: &str) -> Option<&'static FaceSpec> {
    registry().face.iter().find(|c| c.id == id)
}

pub fn preset(id: &str) -> Option<&'static Preset> {
    registry().presets.iter().find(|p| p.id == id)
}

/// Models whose category embeddings ship with the app (others can't be picked yet).
pub fn has_labels(clip_id: &str) -> bool {
    LABELS.iter().any(|(m, _)| *m == clip_id)
}

pub fn labels(clip_id: &str) -> Option<&'static LabelSet> {
    static L: OnceLock<HashMap<String, LabelSet>> = OnceLock::new();
    L.get_or_init(|| {
        let order: Vec<&str> = taxonomy().categories.iter().map(|c| c.key.as_str()).collect();
        LABELS
            .iter()
            .map(|(id, json)| {
                let f: LabelFile = serde_json::from_str(json).expect("label file is valid");
                assert_eq!(f.model, *id);
                let mut keys = Vec::new();
                let mut embs = Vec::new();
                for k in &order {
                    let e = f.categories.iter().find(|c| c.key == *k).unwrap_or_else(|| {
                        panic!("labels/{id}.json lacks category {k}; re-run tools/build_label_embeddings.py")
                    });
                    keys.push(e.key.clone());
                    embs.push(e.emb.clone());
                }
                (id.to_string(), LabelSet { keys, embs })
            })
            .collect()
    })
    .get(clip_id)
}
