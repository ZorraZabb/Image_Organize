//! CLIP / SigLIP image encoder + zero-shot categorisation against the
//! precomputed taxonomy embeddings.

use std::path::Path;

use anyhow::{anyhow, Result};
use image::RgbImage;
use ort::session::Session;

use crate::imageio::resize_exact;
use crate::registry::{self, ClipSpec, LabelSet};
use crate::runtime::{self, Device};
use crate::vecmath::{dot, normalize};

pub struct ClipModel {
    pub spec: &'static ClipSpec,
    pub labels: &'static LabelSet,
    sess: Session,
}

#[derive(Debug, Clone)]
pub struct Prediction {
    /// taxonomy key, or the fallback key when unsure
    pub category: String,
    pub confidence: f32,
    /// softmax over all categories (taxonomy order)
    pub probs: Vec<f32>,
}

impl ClipModel {
    pub fn load(model_dir: &Path, id: &str, device: Device, threads: usize) -> Result<Self> {
        let spec = registry::clip_spec(id).ok_or_else(|| anyhow!("unknown CLIP model {id}"))?;
        let labels = registry::labels(id).ok_or_else(|| anyhow!("no category embeddings shipped for {id}"))?;
        let sess = runtime::session(&model_dir.join(id).join("visual/model.onnx"), device, threads)?;
        Ok(Self { spec, labels, sess })
    }

    pub fn preprocess(&self, rgb: &RgbImage) -> Vec<f32> {
        let s = self.spec.image_size;
        let img = if self.spec.resize == "squash" {
            resize_exact(rgb, s, s)
        } else {
            let (w, h) = (rgb.width() as f32, rgb.height() as f32);
            let r = s as f32 / w.min(h);
            let (nw, nh) = (((w * r).round() as u32).max(s), ((h * r).round() as u32).max(s));
            let big = resize_exact(rgb, nw, nh);
            image::imageops::crop_imm(&big, (nw - s) / 2, (nh - s) / 2, s, s).to_image()
        };
        let n = (s * s) as usize;
        let mut out = vec![0f32; 3 * n];
        for (i, p) in img.pixels().enumerate() {
            for c in 0..3 {
                out[c * n + i] = (p[c] as f32 / 255.0 - self.spec.mean[c]) / self.spec.std[c];
            }
        }
        out
    }

    pub fn embed(&mut self, rgb: &RgbImage) -> Result<Vec<f32>> {
        let s = self.spec.image_size as usize;
        let data = self.preprocess(rgb);
        let mut outs = runtime::run1(&mut self.sess, "image", vec![1, 3, s, s], data)?;
        let mut v = outs.swap_remove(0).1;
        normalize(&mut v);
        Ok(v)
    }

    pub fn classify(&self, emb: &[f32]) -> Prediction {
        classify(self.spec, self.labels, emb)
    }
}

pub fn classify(spec: &ClipSpec, labels: &LabelSet, emb: &[f32]) -> Prediction {
    let logits: Vec<f32> = labels.embs.iter().map(|t| spec.logit_scale * dot(t, emb)).collect();
    let m = logits.iter().cloned().fold(f32::MIN, f32::max);
    let ex: Vec<f32> = logits.iter().map(|l| (l - m).exp()).collect();
    let sum: f32 = ex.iter().sum();
    let probs: Vec<f32> = ex.iter().map(|e| e / sum).collect();
    let (best, conf) = probs.iter().enumerate().fold((0, 0f32), |a, (i, &p)| if p > a.1 { (i, p) } else { a });
    let category = if conf >= spec.min_confidence {
        labels.keys[best].clone()
    } else {
        registry::taxonomy().fallback.key.clone()
    };
    Prediction { category, confidence: conf, probs }
}
