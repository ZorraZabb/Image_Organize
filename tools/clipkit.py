"""Shared helpers for the offline Python tools (label embedding + evaluation).

The Rust app re-implements the *image* side (preprocess + visual encoder);
these helpers are the reference implementation it is tested against.
"""
from __future__ import annotations

import json
import re
import string
from pathlib import Path

import numpy as np
import onnxruntime as ort
from PIL import Image, ImageOps

ROOT = Path(__file__).resolve().parent.parent
MODEL_CACHE = ROOT / ".models"
REGISTRY = json.loads((ROOT / "resources" / "models.json").read_text())


def clip_spec(model_id: str) -> dict:
    for m in REGISTRY["clip"]:
        if m["id"] == model_id:
            return m
    raise KeyError(model_id)


def _session(path: Path) -> ort.InferenceSession:
    opts = ort.SessionOptions()
    opts.log_severity_level = 3
    return ort.InferenceSession(str(path), opts, providers=["CPUExecutionProvider"])


# ---------------------------------------------------------------- text side
class TextEncoder:
    def __init__(self, model_id: str):
        from tokenizers import Tokenizer

        self.spec = clip_spec(model_id)
        d = MODEL_CACHE / model_id / "textual"
        self.tok = Tokenizer.from_file(str(d / "tokenizer.json"))
        cfg = json.loads((MODEL_CACHE / model_id / "config.json").read_text())
        self.ctx = cfg["text_cfg"]["context_length"]
        self.siglip = "siglip" in model_id.lower()
        self.sess = _session(d / "model.onnx")
        if self.siglip:
            self.pad_id = self.tok.token_to_id("<pad>")
            self.eos_id = self.tok.token_to_id("<eos>")
        else:
            self.pad_id = 0

    def _canonicalize(self, text: str) -> str:
        # open_clip "canonicalize" cleaning used by SigLIP tokenizers
        text = text.translate(str.maketrans("", "", string.punctuation))
        return re.sub(r"\s+", " ", text.lower()).strip()

    def ids(self, text: str) -> np.ndarray:
        if self.siglip:
            ids = self.tok.encode(self._canonicalize(text), add_special_tokens=False).ids
            ids = ids[: self.ctx - 1] + [self.eos_id]
        else:
            ids = self.tok.encode(text).ids[: self.ctx]  # post-processor adds SOT/EOT
        out = np.full((1, self.ctx), self.pad_id, dtype=np.int32)
        out[0, : len(ids)] = ids
        return out

    def embed(self, text: str) -> np.ndarray:
        (v,) = self.sess.run(None, {"text": self.ids(text)})
        v = v[0].astype(np.float32)
        return v / np.linalg.norm(v)


# --------------------------------------------------------------- image side
def preprocess(img: Image.Image, spec: dict) -> np.ndarray:
    img = ImageOps.exif_transpose(img).convert("RGB")
    s = spec["image_size"]
    if spec["resize"] == "squash":
        img = img.resize((s, s), Image.BICUBIC)
    else:  # shortest side -> s, then center crop
        w, h = img.size
        r = s / min(w, h)
        img = img.resize((max(s, round(w * r)), max(s, round(h * r))), Image.BICUBIC)
        w, h = img.size
        l, t = (w - s) // 2, (h - s) // 2
        img = img.crop((l, t, l + s, t + s))
    a = np.asarray(img, dtype=np.float32) / 255.0
    a = (a - np.array(spec["mean"], np.float32)) / np.array(spec["std"], np.float32)
    return a.transpose(2, 0, 1)[None]


class ImageEncoder:
    def __init__(self, model_id: str):
        self.spec = clip_spec(model_id)
        self.sess = _session(MODEL_CACHE / model_id / "visual" / "model.onnx")

    def embed(self, img: Image.Image) -> np.ndarray:
        (v,) = self.sess.run(None, {"image": preprocess(img, self.spec)})
        v = v[0].astype(np.float32)
        return v / np.linalg.norm(v)


def load_labels(model_id: str) -> tuple[list[str], np.ndarray]:
    d = json.loads((ROOT / "resources" / "labels" / f"{model_id}.json").read_text())
    keys = [c["key"] for c in d["categories"]]
    return keys, np.array([c["emb"] for c in d["categories"]], dtype=np.float32)


def classify(img_emb: np.ndarray, label_embs: np.ndarray, scale: float) -> np.ndarray:
    logits = scale * (label_embs @ img_emb)
    e = np.exp(logits - logits.max())
    return e / e.sum()
