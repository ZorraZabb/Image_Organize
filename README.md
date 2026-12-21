<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="128" height="128" alt="Photo Organizer icon">
</p>

<h1 align="center">Photo Organizer</h1>

<p align="center">
  Automatic, private photo organisation for Windows: categories, face grouping and text search, all on your own computer.
</p>

<p align="center">
  <a href="https://github.com/ZorraZabb/Image_Organize/releases/latest"><b>Download the latest release</b></a>
</p>

---

A desktop application that organises large, unstructured photo collections automatically and entirely on the local machine. It sorts photos into categories, groups faces by person, and supports searching photos with natural-language queries in Thai or English. It never moves, modifies, or deletes the original files.

The user interface is in Thai. The application is built with [Tauri 2](https://tauri.app), Svelte 5 and a Rust core that runs ONNX models through ONNX Runtime.

## Features

- **Automatic categorisation.** Every photo is assigned to one of 21 categories without any user input. Categories include screenshots, documents and receipts, food, beaches, pets, landmarks and temples, plus an "Other" fallback. Categories can be renamed or hidden, and individual photos can be reassigned.
- **Face grouping.** Faces are detected and clustered by person. Users can name people, merge groups and remove misassigned faces. Manual corrections are preserved when photos are re-indexed or regrouped.
- **Text search.** Queries such as "หมาที่ทะเล" ("a dog at the beach") or "receipt" are matched against image content. A query can also contain a person's name, for example "แม่ ทะเล" ("Mum, beach"). It then returns that person's photos ranked by the remaining terms.
- **Albums and duplicates.** Users can create their own albums. Byte-identical duplicate files are detected and listed.
- **HEIC support.** iPhone photos (HEIC/HEIF) are decoded natively, with correct orientation and EXIF metadata.
- **Non-destructive by design.** All organisation is stored in the application's database. *Export to folder* copies or hard-links photos into real folders at a chosen location, and it never overwrites existing files.
- **Private and offline.** All processing runs on the local CPU, and a GPU is optional. The network is used only to download models from Hugging Face on first use. Every downloaded file is verified against a SHA-256 checksum.

## Installation

Windows installers are published on the [Releases](../../releases) page:

| File | Description |
|---|---|
| `Photo Organizer_<version>_x64-setup.exe` | Recommended. Per-user installer, no administrator rights required. |
| `Photo Organizer_<version>_x64_en-US.msi` | MSI package, for managed deployments. |

The installers are not code-signed. Windows SmartScreen may show "Windows protected your PC". Select **More info**, then **Run anyway**.

**Requirements:**
- Windows 10 or 11 (x64) with the Microsoft Edge WebView2 runtime, which is included in Windows 11.
- About 1 GB of free disk space for the default models, plus about 1.1 GB more if text search is enabled.
- An internet connection on first use, to download the models.

macOS and Linux builds can be produced from source (see [Building from source](#building-from-source)).

## Getting started

On first launch, a three-step setup screen appears:

1. **Choose photo folders.** Select one or more folders. Subfolders are included.
2. **Choose an accuracy level.** *Standard* is recommended for most computers (see [Models](#models)).
3. **Start.** The application downloads the models on first run and then analyses the photos. Results appear progressively while indexing runs, at roughly 4–5 minutes per 1,000 photos on a modern CPU.

After setup, the sidebar is organised as follows:

| Menu (Thai) | Meaning | Purpose |
|---|---|---|
| หมวดหมู่ | Categories | Browse photos by automatic category |
| บุคคล | People | Name people, merge groups, review faces |
| อัลบั้ม | Albums | User-defined albums |
| รูปทั้งหมด | All photos | Every photo, newest first |
| เพิ่มเติม → รูปซ้ำ | More → Duplicates | Byte-identical duplicates |
| เพิ่มเติม → ส่งออกไปโฟลเดอร์ | More → Export to folder | Copy categories, people or albums into real folders |
| โฟลเดอร์รูป | Photo folders | Add or remove source folders, scan for new photos |
| ตั้งค่า | Settings | Accuracy level, CPU/GPU, face-grouping strictness |

The search box at the top of the sidebar provides text search. The first search asks to download the text encoder (1.1 GB, one time only).

### Correcting results

- **Wrong category:** open the photo and choose another category, or select several photos and use "Move to category".
- **One person split into several groups:** in *People*, select the groups and choose *Merge*.
- **Wrong face in a group:** open the person, switch to the *Check faces* tab, and remove the face.
- **Groups too fragmented or too merged:** adjust the face-grouping slider in *Settings* and choose *Regroup*. Names and manual corrections are kept.

## Models

Models are downloaded from Hugging Face on first use and verified by SHA-256 checksum.

| Level | Categories and search | Faces | Download | CPU speed\* |
|---|---|---|---|---|
| Lite | `immich-app/ViT-B-32__openai` | `immich-app/buffalo_s` | ~350 MB | fastest |
| **Standard (default)** | `immich-app/ViT-B-16-SigLIP2__webli` | `immich-app/buffalo_l` | ~540 MB | ~0.26 s per photo |
| Pro | `immich-app/ViT-L-16-SigLIP2-384__webli` | `immich-app/antelopev2` | ~1.5 GB | ~1 s per photo (GPU recommended) |

\* Measured on a 12-thread CPU with a release build, including decoding, categorisation and face analysis. A 10,000-photo library takes about 45 minutes. Later runs process only new or changed files.

Text search requires the matching text encoder. It is available for Standard (1.16 GB) and Pro (2.30 GB). It is disabled for Lite, because the CLIP B/32 encoder does not understand Thai.

### Accuracy

All figures were measured on public datasets. See [docs/DESIGN.md](docs/DESIGN.md) for methodology.

| Task | Lite | Standard | Pro |
|---|---|---|---|
| Categorisation (21 classes, 488 images) | 68.0 % | 79.1 % | 79.5 % |
| Text search, precision@10, Thai / English (19 queries) | — | 66 % / 76 % | 61 % / 72 % |

Face grouping with the Standard model (LFW: 60 identities plus 80 distractors) reached 99.7 % group purity. 59 of the 60 identities were kept in a single group.

Many remaining categorisation "errors" are genuinely ambiguous cases, such as children versus portraits, or sky over the sea versus beach.

### Licensing note

The InsightFace face models (`buffalo_*`, `antelopev2`) are licensed for **non-commercial use only**. Commercial distribution requires replacing them with a permissively licensed alternative, such as OpenCV's YuNet and SFace.

## Building from source

**Prerequisites:**
- Rust (stable) and Node.js 22.
- The [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform. On Windows this means Visual Studio Build Tools 2022 with the C++ workload, and WebView2.

```bash
npm install
npm run tauri build                              # CPU build (portable)
npm run tauri build -- --features directml       # Windows, any GPU (experimental)
npm run tauri build -- --features cuda           # NVIDIA, requires CUDA and cuDNN
```

Installers are written to `target/release/bundle/`. On Windows, a clean release build takes about 7 minutes. It produces an NSIS installer (~11 MB) and an MSI package (~24 MB).

The GitHub Actions workflow `.github/workflows/build.yml` builds installers for Windows, macOS and Linux. It runs when a `v*` tag is pushed, or manually. It attaches the installers to a draft release.

### Platform status

| Platform | Status |
|---|---|
| Windows 11 x64 | Build, installation and end-to-end use verified. This covered model download, Thai folder and file names, HEIC, text search and export. |
| Linux x64 | Development platform. Verified end to end. |
| macOS | Builds through CI. Not yet tested by hand. |

## Development

```bash
npm install
PHOTOCORE_MODELS=$PWD/.models npm run tauri dev   # reuse models already present in .models/
cargo test -p photocore
```

### Project structure

```
crates/photocore/        Rust core, independent of the UI
  clip.rs                zero-shot categorisation against precomputed label embeddings
  face.rs                SCRFD detection, 5-point alignment, ArcFace embeddings
  cluster.rs, people.rs  DBSCAN clustering and rules that preserve user corrections
  search.rs              text search: query parsing, SigLIP2 text encoder, ranking
  indexer.rs             folder scanning and the parallel decode/inference pipeline
  imageio.rs             image decoding (including HEIC), EXIF, thumbnails
  export.rs              export to folders (copy or hard link, never overwrite)
  bin/photocore.rs       command-line tools: eval-cats, eval-faces, library, search
src-tauri/               Tauri commands (a thin layer over photocore)
src/                     Svelte 5 user interface
taxonomy/categories.json category list (Thai names, English prompts)
resources/models.json    model registry: files, SHA-256 checksums, thresholds
resources/labels/        precomputed category embeddings
tools/                   Python scripts: label embeddings, public benchmark download
```

### Changing the categories

1. Edit `taxonomy/categories.json` and increment its `version`.
2. Regenerate the label embeddings. This requires the text models in `.models/`:
   ```bash
   python tools/build_label_embeddings.py ViT-B-32__openai ViT-B-16-SigLIP2__webli
   ```
3. Evaluate the result:
   ```bash
   cargo run --release -p photocore --bin photocore -- eval-cats ViT-B-16-SigLIP2__webli .testdata/cats
   ```
4. Rebuild the application. Existing libraries are reclassified from their stored image embeddings, without re-running the image model.

### Benchmarks

```bash
python tools/fetch_benchmark.py cats faces   # downloads public datasets into .testdata/
cargo run --release -p photocore --bin photocore -- eval-faces buffalo_l .testdata/faces
```

The benchmark sets draw on SUN397, COCO, Food-101, Oxford-IIIT Pets, CORD, WaveUI, WikiArt, CC3M and LFW.

## Known limitations

- Camera RAW files are not supported.
- Videos are not indexed.
- Text search works best with common concepts. Rare or highly specific terms, such as dog breeds written in Thai, often perform better in English ("pug"). Broad queries may return several hundred results, ranked by relevance.
- Installers are not code-signed.
