//! Face detection (SCRFD) + alignment + embedding (ArcFace) — the InsightFace
//! "buffalo" pipeline, re-implemented without OpenCV.

use std::path::Path;

use anyhow::{anyhow, Result};
use image::{Rgb, RgbImage};
use ort::session::Session;

use crate::imageio::resize_exact;
use crate::registry::{self, FaceSpec};
use crate::runtime::{self, Device};
use crate::vecmath::normalize;

/// Reference landmark positions for a 112x112 ArcFace crop
/// (left eye, right eye, nose, left mouth corner, right mouth corner).
const ARCFACE_DST: [[f32; 2]; 5] =
    [[38.2946, 51.6963], [73.5318, 51.5014], [56.0252, 71.7366], [41.5493, 92.3655], [70.7299, 92.2041]];
const STRIDES: [usize; 3] = [8, 16, 32];
const ANCHORS: usize = 2;
const NMS_IOU: f32 = 0.4;

#[derive(Debug, Clone, serde::Serialize)]
pub struct Detection {
    /// x1, y1, x2, y2 in the coordinates of the image passed to `detect`
    pub bbox: [f32; 4],
    pub score: f32,
    pub kps: [[f32; 2]; 5],
}

impl Detection {
    pub fn min_side(&self) -> f32 {
        (self.bbox[2] - self.bbox[0]).min(self.bbox[3] - self.bbox[1])
    }
}

pub struct FaceModel {
    pub spec: &'static FaceSpec,
    det: Session,
    rec: Session,
    det_input: String,
    rec_input: String,
}

impl FaceModel {
    pub fn load(model_dir: &Path, id: &str, device: Device, threads: usize) -> Result<Self> {
        let spec = registry::face_spec(id).ok_or_else(|| anyhow!("unknown face model {id}"))?;
        let dir = model_dir.join(id);
        let det = runtime::session(&dir.join("detection/model.onnx"), device, threads)?;
        let rec = runtime::session(&dir.join("recognition/model.onnx"), device, threads)?;
        let det_input = det.inputs()[0].name().to_string();
        let rec_input = rec.inputs()[0].name().to_string();
        Ok(Self { spec, det, rec, det_input, rec_input })
    }

    pub fn detect(&mut self, img: &RgbImage) -> Result<Vec<Detection>> {
        let size = self.spec.det_size as usize;
        let (w, h) = (img.width() as f32, img.height() as f32);
        let (nw, nh) = if h / w > 1.0 {
            (((size as f32) * w / h) as u32, size as u32)
        } else {
            (size as u32, ((size as f32) * h / w) as u32)
        };
        let (nw, nh) = (nw.max(1), nh.max(1));
        let scale = nh as f32 / h;
        let resized = resize_exact(img, nw, nh);
        let n = size * size;
        let mut blob = vec![0f32; 3 * n]; // zero padding == (127.5-127.5)/128? no: pad value is 0 before norm
        // insightface pads with black (0) *before* normalising -> (0-127.5)/128
        let pad = -127.5 / 128.0;
        blob.iter_mut().for_each(|v| *v = pad);
        for (x, y, p) in resized.enumerate_pixels() {
            let i = y as usize * size + x as usize;
            for c in 0..3 {
                blob[c * n + i] = (p[c] as f32 - 127.5) / 128.0;
            }
        }
        let outs = runtime::run1(&mut self.det, &self.det_input.clone(), vec![1, 3, size, size], blob)?;

        // Group outputs by (anchor count, last dim) — names differ between exports.
        let find = |count: usize, last: usize| -> Result<&Vec<f32>> {
            outs.iter()
                .find(|(s, _)| s.len() >= 2 && s[s.len() - 2] == count && s[s.len() - 1] == last)
                .map(|(_, d)| d)
                .ok_or_else(|| anyhow!("SCRFD output [{count},{last}] missing"))
        };
        let mut dets = Vec::new();
        for &stride in &STRIDES {
            let fw = size / stride;
            let count = fw * fw * ANCHORS;
            let (scores, boxes, kps) = (find(count, 1)?, find(count, 4)?, find(count, 10)?);
            for i in 0..count {
                let score = scores[i];
                if score < self.spec.det_threshold {
                    continue;
                }
                let loc = i / ANCHORS;
                let (cx, cy) = (((loc % fw) * stride) as f32, ((loc / fw) * stride) as f32);
                let s = stride as f32;
                let b = &boxes[i * 4..i * 4 + 4];
                let bbox = [
                    (cx - b[0] * s) / scale,
                    (cy - b[1] * s) / scale,
                    (cx + b[2] * s) / scale,
                    (cy + b[3] * s) / scale,
                ];
                let k = &kps[i * 10..i * 10 + 10];
                let mut kp = [[0f32; 2]; 5];
                for j in 0..5 {
                    kp[j] = [(cx + k[2 * j] * s) / scale, (cy + k[2 * j + 1] * s) / scale];
                }
                dets.push(Detection { bbox, score, kps: kp });
            }
        }
        Ok(nms(dets, NMS_IOU))
    }

    /// 512-d L2-normalised identity embedding of an aligned face.
    pub fn embed(&mut self, img: &RgbImage, det: &Detection) -> Result<Vec<f32>> {
        let crop = align(img, &det.kps);
        let n = 112 * 112;
        let mut blob = vec![0f32; 3 * n];
        for (i, p) in crop.pixels().enumerate() {
            for c in 0..3 {
                blob[c * n + i] = (p[c] as f32 - 127.5) / 127.5;
            }
        }
        let mut outs = runtime::run1(&mut self.rec, &self.rec_input.clone(), vec![1, 3, 112, 112], blob)?;
        let mut v = outs.swap_remove(0).1;
        normalize(&mut v);
        Ok(v)
    }
}

fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let iw = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let ih = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let inter = iw * ih;
    let area = |r: &[f32; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    inter / (area(a) + area(b) - inter).max(1e-6)
}

fn nms(mut d: Vec<Detection>, thr: f32) -> Vec<Detection> {
    d.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut keep: Vec<Detection> = Vec::new();
    for x in d {
        if keep.iter().all(|k| iou(&k.bbox, &x.bbox) <= thr) {
            keep.push(x);
        }
    }
    keep
}

/// Least-squares similarity transform (rotation + uniform scale + translation)
/// mapping `src` points onto `dst` (2-D Umeyama). Returns [a, b, tx, c, d, ty]
/// for x' = a*x + b*y + tx, y' = c*x + d*y + ty.
pub fn similarity(src: &[[f32; 2]; 5], dst: &[[f32; 2]; 5]) -> [f32; 6] {
    let n = 5.0;
    let (mut msx, mut msy, mut mdx, mut mdy) = (0f32, 0f32, 0f32, 0f32);
    for i in 0..5 {
        msx += src[i][0] / n;
        msy += src[i][1] / n;
        mdx += dst[i][0] / n;
        mdy += dst[i][1] / n;
    }
    let (mut a, mut b, mut norm) = (0f32, 0f32, 0f32);
    for i in 0..5 {
        let (sx, sy) = (src[i][0] - msx, src[i][1] - msy);
        let (dx, dy) = (dst[i][0] - mdx, dst[i][1] - mdy);
        a += sx * dx + sy * dy;
        b += sx * dy - sy * dx;
        norm += sx * sx + sy * sy;
    }
    let (c, s) = (a / norm.max(1e-9), b / norm.max(1e-9));
    [c, -s, mdx - (c * msx - s * msy), s, c, mdy - (s * msx + c * msy)]
}

fn bilinear(img: &RgbImage, x: f32, y: f32) -> Rgb<u8> {
    let (w, h) = (img.width() as i32, img.height() as i32);
    if x < 0.0 || y < 0.0 || x > (w - 1) as f32 || y > (h - 1) as f32 {
        return Rgb([0, 0, 0]);
    }
    let (x0, y0) = (x.floor() as i32, y.floor() as i32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |xx: i32, yy: i32| img.get_pixel(xx as u32, yy as u32);
    let mut out = [0u8; 3];
    for (c, o) in out.iter_mut().enumerate() {
        let v = p(x0, y0)[c] as f32 * (1.0 - fx) * (1.0 - fy)
            + p(x1, y0)[c] as f32 * fx * (1.0 - fy)
            + p(x0, y1)[c] as f32 * (1.0 - fx) * fy
            + p(x1, y1)[c] as f32 * fx * fy;
        *o = v.round().clamp(0.0, 255.0) as u8;
    }
    Rgb(out)
}

/// Warp the face to the canonical 112x112 ArcFace crop.
pub fn align(img: &RgbImage, kps: &[[f32; 2]; 5]) -> RgbImage {
    let m = similarity(kps, &ARCFACE_DST);
    // invert [[a b tx][c d ty]]
    let det = m[0] * m[4] - m[1] * m[3];
    let (ia, ib, ic, id) = (m[4] / det, -m[1] / det, -m[3] / det, m[0] / det);
    let (itx, ity) = (-(ia * m[2] + ib * m[5]), -(ic * m[2] + id * m[5]));
    RgbImage::from_fn(112, 112, |u, v| {
        let (u, v) = (u as f32, v as f32);
        bilinear(img, ia * u + ib * v + itx, ic * u + id * v + ity)
    })
}

/// Square crop around the face for UI thumbnails.
pub fn face_thumb(img: &RgbImage, det: &Detection, out: u32) -> RgbImage {
    let [x1, y1, x2, y2] = det.bbox;
    let (cx, cy) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
    let half = ((x2 - x1).max(y2 - y1) * 0.75).max(8.0);
    let l = (cx - half).max(0.0) as u32;
    let t = (cy - half).max(0.0) as u32;
    let r = ((cx + half) as u32).min(img.width());
    let b = ((cy + half) as u32).min(img.height());
    let crop = image::imageops::crop_imm(img, l, t, (r - l).max(1), (b - t).max(1)).to_image();
    resize_exact(&crop, out, out)
}
