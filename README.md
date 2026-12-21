# Photo Organizer — จัดรูปอัตโนมัติ (ทำงานในเครื่อง)

โปรแกรมเดสก์ท็อป (Tauri) สำหรับจัดโฟลเดอร์รูปที่รก ๆ ให้อัตโนมัติ

- **จัดหมวดให้เอง** — ไม่ต้องพิมพ์อะไร: ภาพหน้าจอ, เอกสาร/ใบเสร็จ, อาหาร, ทะเล, สัตว์เลี้ยง, วัด/สถานที่ท่องเที่ยว ฯลฯ (21 หมวด + "อื่นๆ")
- **จับกลุ่มหน้าคน** — รวมรูปของคนเดียวกันไว้ด้วยกัน ตั้งชื่อ / รวมกลุ่ม / เอาหน้าที่ผิดออกได้
- **ค้นรูปด้วยคำ** ภาษาไทยหรืออังกฤษ เช่น "หมาที่ทะเล", "ใบเสร็จ", หรือผสมชื่อคน "แม่ ทะเล" (โหมดมาตรฐาน/แม่นสุด · ดาวน์โหลดตัวค้นหาเพิ่ม 1.1 GB ครั้งเดียว)
- **อัลบั้ม** ของตัวเอง, หา **รูปซ้ำ**, เปิดรูป **HEIC** จาก iPhone ได้
- **ไม่ย้าย/แก้/ลบไฟล์ต้นฉบับ** — การจัดทั้งหมดอยู่ในฐานข้อมูลของโปรแกรม ถ้าอยากได้เป็นโฟลเดอร์จริงใช้ "ส่งออกไปโฟลเดอร์" (คัดลอกหรือฮาร์ดลิงก์ไปยัง PATH ที่เลือก ไม่เขียนทับ)
- **ใช้ CPU ได้** — GPU เป็นตัวเลือก; รูปไม่ถูกส่งออกจากเครื่อง (เน็ตใช้แค่ดาวน์โหลดโมเดลครั้งแรก)

## โมเดล (โหลดจาก Hugging Face ตอนใช้ครั้งแรก, ตรวจ sha256)

| โหมด | จัดหมวด | หน้าคน | ดาวน์โหลด | ความเร็ว CPU* |
|---|---|---|---|---|
| เบา | `immich-app/ViT-B-32__openai` | `immich-app/buffalo_s` | ~350 MB | เร็วสุด |
| **มาตรฐาน (ค่าเริ่มต้น)** | `immich-app/ViT-B-16-SigLIP2__webli` | `immich-app/buffalo_l` | ~540 MB | ~0.26 วินาที/รูป |
| แม่นสุด | `immich-app/ViT-L-16-SigLIP2-384__webli` | `immich-app/antelopev2` | ~1.5 GB | ~1 วินาที/รูป (แนะนำ GPU) |

\* วัดบน CPU 12 เธรด (release build) รวมถอดรหัสรูป + จัดหมวด + หาหน้า — รูป 10,000 รูปประมาณ 45 นาที (ทำครั้งเดียว ครั้งถัดไปทำเฉพาะรูปใหม่)

ผลทดสอบบนชุดข้อมูลสาธารณะ (ไม่มีรูปจริงของผู้ใช้ — ดู [docs/DESIGN.md](docs/DESIGN.md)):
- จัดหมวด 21 หมวด, 488 รูป: Lite 68% · Standard 79.1% · Pro 79.5% (ส่วนที่ "ผิด" จำนวนมากเป็นกรณีกำกวม เช่น เด็ก vs ภาพบุคคล, ท้องฟ้าเหนือทะเล vs ทะเล)
- จับกลุ่มหน้า (LFW 60 คน + 80 คนแปลกหน้า): กลุ่มถูกคน 99.7%, ไม่แยกคนเดียวกันเป็นหลายกลุ่ม 59/60 คน
- ค้นด้วยคำ (19 คำค้น, 10 รูปแรกตรงกี่รูป): มาตรฐาน ไทย 66% / อังกฤษ 76% · แม่นสุด ไทย 61% / อังกฤษ 72% · โหมดเบาเข้าใจภาษาไทยไม่ได้ (6%) จึงปิดการค้นด้วยคำไว้

> ⚠️ โมเดลหน้าคนของ InsightFace (buffalo_*, antelopev2) อนุญาตเฉพาะการใช้งานส่วนตัว/ไม่เชิงพาณิชย์ ถ้าจะขายหรือแจกเชิงพาณิชย์ต้องเปลี่ยนเป็นโมเดลอื่น (เช่น YuNet + SFace ของ OpenCV)

## สร้างตัวติดตั้งให้เพื่อน

**วิธีง่ายสุด (ไม่ต้องมี Windows):** push repo ขึ้น GitHub แล้วรัน workflow **build installers** (Actions → Run workflow)
จะได้ไฟล์ `.msi`/`.exe` (Windows), `.dmg` (Mac), `.deb`/`.AppImage` (Linux) ใน Artifacts

**ทดสอบบน Windows 11 จริงแล้ว** (VS Build Tools 2022 + Rust 1.100 + Node 22): `npm run tauri build` ใช้เวลา ~7 นาที ได้ `…-setup.exe` (10.6 MB, ติดตั้งแบบรายผู้ใช้ ไม่ต้องใช้สิทธิ์ admin) และ `.msi` (24 MB)
ทดสอบแล้วว่า: ติดตั้ง/มีทางลัดใน Start menu · โหลดโมเดลเอง · โฟลเดอร์และไฟล์ชื่อไทย · HEIC · ค้นด้วยคำ · ส่งออก (ชื่อหมวดที่มี `/` จะกลายเป็น `_`) — 947 รูปใช้ ~4.6 นาทีรวมดาวน์โหลดโมเดล 540 MB บน VM 8 คอร์

**build เองบนเครื่องนั้น ๆ:** ต้องมี Rust + Node 22 (+ [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/))

```bash
npm install
npm run tauri build            # CPU (ใช้ได้ทุกเครื่อง)
npm run tauri build -- --features directml   # Windows + GPU ทุกยี่ห้อ (ทดลอง)
npm run tauri build -- --features cuda       # NVIDIA (ต้องมี CUDA/cuDNN ในเครื่อง)
```

## พัฒนา

```bash
npm install
PHOTOCORE_MODELS=$PWD/.models npm run tauri dev   # ใช้โมเดลที่โหลดไว้แล้วใน .models/ แทนการโหลดใหม่
cargo test -p photocore
```

โครงสร้าง:

```
crates/photocore/        Rust core (ไม่ขึ้นกับ UI)
  clip.rs                จัดหมวด (CLIP/SigLIP2 zero-shot กับ embedding หมวดที่คำนวณไว้แล้ว)
  face.rs                SCRFD หาหน้า + จัดหน้าตรง 5 จุด + ArcFace embedding
  cluster.rs / people.rs DBSCAN จับกลุ่ม + กฎรักษาการแก้ไขของผู้ใช้
  indexer.rs             สแกนโฟลเดอร์ + ไปป์ไลน์ถอดรหัสขนาน/รันโมเดล
  export.rs              ส่งออก (คัดลอก/ฮาร์ดลิงก์, ไม่เขียนทับ)
  bin/photocore.rs       CLI สำหรับวัดผล: eval-cats, eval-faces, library
src-tauri/               Tauri commands (บาง ๆ ครอบ photocore)
src/                     หน้าจอ Svelte 5
taxonomy/categories.json รายการหมวด (ชื่อไทย + prompt ภาษาอังกฤษ)
resources/models.json    รายการโมเดล + sha256 + ค่า threshold
resources/labels/        embedding ของหมวด (สร้างด้วย tools/build_label_embeddings.py)
tools/                   สคริปต์ Python: สร้าง label embedding, ดึงชุดทดสอบสาธารณะ
```

### แก้/เพิ่มหมวด

1. แก้ `taxonomy/categories.json` (เพิ่ม `version` ด้วย)
2. `python tools/build_label_embeddings.py ViT-B-32__openai ViT-B-16-SigLIP2__webli` (ต้องมี text model ใน `.models/`)
3. `cargo run --release -p photocore --bin photocore -- eval-cats ViT-B-16-SigLIP2__webli .testdata/cats`
4. build ใหม่ — โปรแกรมจะจัดหมวดรูปเดิมใหม่จาก embedding ที่เก็บไว้โดยอัตโนมัติ (ไม่ต้องรันโมเดลภาพซ้ำ)

### ชุดทดสอบ

```bash
python tools/fetch_benchmark.py cats faces    # → .testdata/ (SUN397, COCO, Food-101, Oxford Pets, CORD, WaveUI, WikiArt, CC3M, LFW)
cargo run --release -p photocore --bin photocore -- eval-faces buffalo_l .testdata/faces
```

## ข้อจำกัดตอนนี้

- ยังไม่รองรับไฟล์ **RAW** จากกล้อง (HEIC จาก iPhone รองรับแล้ว ด้วย `heic-rs` ที่เป็น Rust ล้วน)
- ค้นด้วยคำ: คำที่โมเดลไม่ค่อยรู้จัก (เช่น ชื่อพันธุ์หมาเป็นภาษาไทย) อาจได้ผลดีกว่าถ้าพิมพ์อังกฤษ ("pug"); คำค้นที่กว้างอาจได้ผลหลายร้อยรูป แต่เรียงจากตรงที่สุดก่อน
- วิดีโอไม่ถูกจัด
