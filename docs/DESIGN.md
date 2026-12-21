# Design notes

## Goals / constraints

- Organise a large, unstructured photo collection **without requiring any typing**: no prompts, no manual tagging.
- **Never move or modify originals.** Organisation lives in SQLite; "export" copies/hard-links into a user-chosen PATH and never overwrites.
- **CPU first.** GPU is an optional build feature. Model size is user-selectable (Lite / Standard / Pro).
- **Tuned without access to users' photos.** Taxonomy and thresholds were tuned on public datasets, and the app exposes the settings that matter (face-grouping strictness, per-photo category override).

## Auto-categories: zero-shot CLIP/SigLIP2 against a fixed taxonomy

- 21 categories, chosen for a personal phone/PC library (`taxonomy/categories.json`). Each has a Thai display name and several English prompts.
- Category text embeddings are **precomputed offline** for each supported model (`resources/labels/*.json`, ~100 KB). The app ships no text encoder. That saves the user ~0.25–2.3 GB of download (the SigLIP2 text encoder alone is 1.1 GB).
- Per photo: image embedding → cosine to each category → softmax (scale 100). The top category is used unless its confidence is below `min_confidence` (per model, in `models.json`), in which case the photo goes to "อื่นๆ" (other).
- Screenshots use extra metadata: a file name containing "screenshot" (in several languages) forces the category. A PNG with no camera EXIF and a phone/desktop aspect ratio needs only a weak CLIP vote.
- Image embeddings are stored. When the taxonomy or thresholds change, the app re-derives categories from them (`indexer::reclassify_if_needed`) without running the image model again. A later "search by text" feature can reuse them too.
- The user can move any photo to another category (`category_override`). Overrides survive re-indexing and model changes.

Benchmark (`.testdata/cats`: 488 images, 21 categories, drawn from SUN397, COCO, Food-101, Oxford Pets, CORD receipts, WaveUI screenshots, WikiArt and CC3M caption search):

| model | top-1 | CPU inference |
|---|---|---|
| ViT-B-32 (OpenAI) | 68.0 % | 31 ms |
| SigLIP2 ViT-B-16 | 79.1 % | 87 ms |
| SigLIP2 ViT-L-16-384 | 79.5 % | 942 ms |

Pro is barely better than Standard on this set and about 10× slower on CPU, so Standard is the default and Pro is offered for machines with a GPU.

Many of the remaining "errors" are defensible: kid portrait → kids, an empty banquet hall → indoor, a dog on a car → pets. Some come from noisy labels in the caption-searched CC3M images. Prompt tweaks for gyms, weddings and birthday cakes added about 1.5 points.

## Faces: InsightFace buffalo pipeline, re-implemented in Rust (no OpenCV)

- SCRFD detector at 640², anchor decoding + NMS (IoU 0.4) in Rust.
- 5-point similarity transform (least squares, Umeyama 2-D) to the canonical 112×112 ArcFace crop, with bilinear warp.
- ArcFace embedding (512-d, L2-normalised).
- Faces whose shorter side is under 40 px (in the original image) are stored but not grouped, because their embeddings are unreliable.

Grouping is DBSCAN on cosine distance (`face_distance`, default 0.5; `face_min_photos`, default 3). LFW benchmark, 443 images, 60 identities and 80 distractors:

| model | same-person p99 dist | diff-person p0.1 dist | at eps 0.5: precision / recall |
|---|---|---|---|
| buffalo_l | 0.57 | 0.81 | 100 % / 99.6 % |
| buffalo_s | 0.65 | 0.78 | 100 % / 97.5 % |

LFW is easier than a real phone library, which has profile shots, kids, blur and small faces in group shots. That is why the UI has a strictness slider and why every automatic decision can be corrected.

Rules that keep user corrections safe (`people.rs`):

- Naming a person marks its faces `confirmed`. Confirmed faces are never moved automatically.
- "Not this person" stores `rejected_person`. The face is never re-attached there.
- Re-grouping only clears unconfirmed, unnamed assignments.
- Switching face models: new detections inherit person, confirmed and rejected state from the old-model face at the same spot (IoU > 0.5). Old-model faces are then dropped.

Tested end to end on a simulated messy library: 934 files in nested folders, including a duplicate, a corrupt file, a hidden folder and a HEIC file. The run produced 61 people, with 0.3 % of grouped faces in a wrong group and 1 of 60 identities split. Names survived a model switch.

## HEIC (iPhone photos)

Pure-Rust `heic-rs` (MIT/Apache, no C toolchain, so Windows/macOS builds stay simple). Compared against libheif (pillow-heif) on 12 public files: iPhone 8 Plus / 13 Pro, a 12 MP photo, Apple Vision Pro, Sony 10-bit `.hif`, monochrome, alpha and 10-bit test images.

| decoder | decoded | PSNR vs libheif | iPhone 12 MP |
|---|---|---|---|
| **heic-rs 0.1** | 12/12 | 36.5–99 dB (iPhone 45–64) | 59–103 ms |
| heic-decoder 0.1 | 12/12 | 33.6–99 dB | 86–117 ms |
| heif-oxide 0.3 | 9/12 (no 4:0:0 / 4:2:2) | 38.7–63.5 dB | 187–204 ms |
| heic 0.2 | not tested: AGPL-3.0 | | |

HEIF rotation lives in the container (`irot`/`imir`) and is applied by the decoder, so EXIF orientation is ignored for HEIC (it would rotate twice). EXIF date and camera are still read from the container. Webviews can't show HEIC, so indexing writes a 1920 px JPEG preview that the viewer loads instead of the original.

## Text search

Image embeddings are stored at index time, so search only needs the matching text encoder (immich `textual/model.onnx` + `tokenizer.json`). It is downloaded on demand from the search page, not with the preset.

- Tokenization matches open_clip's SigLIP path: strip ASCII punctuation, lowercase, collapse whitespace, encode with no special tokens, truncate to ctx−1, append `<eos>`, pad with `<pad>`. Token ids were checked against the Python reference (Thai and English).
- Query parsing: named, visible people found in the query (longest names first) become a filter (photos must contain all of them). The rest of the query is embedded and ranked by cosine against the stored image embeddings. Without a person filter, results with score ≥ `min_score` (0.05) are kept, with at least 30.
- The encoder is loaded on the first query (~2 s) and dropped after 5 minutes idle (~1 GB RAM). A query then takes ~40–100 ms for 1,000 photos.
- Lite (CLIP B/32) has no search: it is English-only, and Thai queries scored 6 %.

P@10 over 19 queries on the benchmark set (488 images):

| model | Thai | English | download |
|---|---|---|---|
| CLIP B/32 | 6 % | 66 % | — (disabled) |
| **SigLIP2 B/16** | 66 % | 76 % | 1.16 GB |
| SigLIP2 L/16-384 | 61 % | 72 % | 2.30 GB |

With L/16 the weakest Thai queries were "งานแต่งงาน" (wedding) and "กลุ่มเพื่อน" (group of friends).

## Runtime

- `ort` 2.0 (ONNX Runtime). CPU by default. `cuda`, `directml` and `coreml` are cargo features. The models are immich-app's ONNX exports.
- Decoding (with EXIF orientation, downscaled to ≤1920 px) and hashing (blake3, for duplicates) run on a rayon pool. Inference runs on one thread with all intra-op threads.
- Library state is in SQLite (WAL). Thumbnails are JPEGs under the app data dir and served via Tauri's asset protocol.
