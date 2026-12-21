"""Precompute category text embeddings for each CLIP model.

The app ships resources/labels/<model_id>.json so end users never need the
(large) text encoder. Re-run after editing taxonomy/categories.json.

    python tools/build_label_embeddings.py ViT-B-32__openai ViT-B-16-SigLIP2__webli

Expects .models/<model_id>/{config.json,textual/model.onnx,textual/tokenizer.json}.
"""
import json
import sys

import numpy as np

from clipkit import ROOT, TextEncoder

TAXONOMY = json.loads((ROOT / "taxonomy" / "categories.json").read_text())


def build(model_id: str) -> None:
    enc = TextEncoder(model_id)
    out = []
    for c in TAXONOMY["categories"]:
        vs = np.stack([enc.embed(p) for p in c["prompts"]])
        v = vs.mean(0)
        v /= np.linalg.norm(v)
        out.append({"key": c["key"], "emb": [round(float(x), 6) for x in v]})
    dest = ROOT / "resources" / "labels" / f"{model_id}.json"
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(json.dumps({"model": model_id, "taxonomy_version": TAXONOMY["version"],
                                "dim": len(out[0]["emb"]), "categories": out}))
    print(f"wrote {dest.relative_to(ROOT)} ({len(out)} categories)")


if __name__ == "__main__":
    for m in sys.argv[1:]:
        build(m)
