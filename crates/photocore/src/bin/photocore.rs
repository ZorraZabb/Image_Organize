//! Developer CLI: benchmark models on public data and inspect single photos.
//!
//!   photocore eval-cats  <clip-model> <dir/<category>/*.jpg>  [--csv out.csv]
//!   photocore eval-faces <face-model> <dir/<person>/*.jpg>
//!   photocore classify   <clip-model> <image>...
//!   photocore faces      <face-model> <image>...
//!   photocore text-ids   <clip-model> <text>          (token ids, for parity checks)
//!   photocore search     <data_dir> <query>
//!
//! Models are read from $PHOTOCORE_MODELS (default ./.models).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{bail, Result};
use photocore::clip::ClipModel;
use photocore::cluster::{dbscan, NOISE};
use photocore::face::FaceModel;
use photocore::imageio;
use photocore::registry;
use photocore::runtime::{default_threads, Device};
use photocore::vecmath::dot;

fn model_dir() -> PathBuf {
    std::env::var_os("PHOTOCORE_MODELS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".models"))
}

fn labelled_images(dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut v = Vec::new();
    for d in std::fs::read_dir(dir)? {
        let d = d?.path();
        if !d.is_dir() {
            continue;
        }
        let label = d.file_name().unwrap().to_string_lossy().to_string();
        for f in std::fs::read_dir(&d)? {
            let f = f?.path();
            if imageio::is_supported(&f) {
                v.push((label.clone(), f));
            }
        }
    }
    v.sort();
    Ok(v)
}

fn eval_cats(model: &str, dir: &Path, csv: Option<&Path>) -> Result<()> {
    let mut m = ClipModel::load(&model_dir(), model, Device::Cpu, default_threads())?;
    let imgs = labelled_images(dir)?;
    let keys = &m.labels.keys.clone();
    let mut per: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new(); // correct, total, fallback
    let mut confusion: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut rows = vec!["path,truth,pred,confidence,top1,top2,top3".to_string()];
    let t0 = Instant::now();
    let mut infer_ms = 0f64;
    for (truth, path) in &imgs {
        let img = imageio::load(path, 1024)?;
        let t = Instant::now();
        let emb = m.embed(&img.rgb)?;
        infer_ms += t.elapsed().as_secs_f64() * 1e3;
        let p = m.classify(&emb);
        let mut idx: Vec<usize> = (0..p.probs.len()).collect();
        idx.sort_by(|a, b| p.probs[*b].total_cmp(&p.probs[*a]));
        let e = per.entry(truth.clone()).or_default();
        e.1 += 1;
        if &p.category == truth {
            e.0 += 1;
        } else {
            *confusion.entry((truth.clone(), p.category.clone())).or_default() += 1;
        }
        if p.category == registry::taxonomy().fallback.key {
            e.2 += 1;
        }
        let top = |k: usize| format!("{}:{:.2}", keys[idx[k]], p.probs[idx[k]]);
        rows.push(format!("{},{},{},{:.3},{},{},{}", path.display(), truth, p.category, p.confidence, top(0), top(1), top(2)));
    }
    let (c, n): (usize, usize) = per.values().fold((0, 0), |a, v| (a.0 + v.0, a.1 + v.1));
    println!("\n== {model}: {c}/{n} = {:.1}% correct  ({:.0} ms/img inference, {:.1}s total)", 100.0 * c as f64 / n as f64, infer_ms / n as f64, t0.elapsed().as_secs_f64());
    for (k, (c, n, f)) in &per {
        println!("  {k:<11} {c:>3}/{n:<3} {:>5.1}%   (→ other: {f})", 100.0 * *c as f64 / *n as f64);
    }
    let mut conf: Vec<_> = confusion.into_iter().collect();
    conf.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("  most common mistakes:");
    for ((t, p), k) in conf.iter().take(15) {
        println!("    {t:>11} → {p:<11} ×{k}");
    }
    if let Some(csv) = csv {
        std::fs::write(csv, rows.join("\n"))?;
    }
    Ok(())
}

fn eval_faces(model: &str, dir: &Path) -> Result<()> {
    let mut m = FaceModel::load(&model_dir(), model, Device::Cpu, default_threads())?;
    let imgs = labelled_images(dir)?;
    let (mut embs, mut ids) = (Vec::new(), Vec::new());
    let mut missed = 0;
    let t0 = Instant::now();
    for (person, path) in &imgs {
        let img = imageio::load(path, 1920)?;
        let dets = m.detect(&img.rgb)?;
        // LFW: the labelled person is the face closest to the image centre
        let (cx, cy) = (img.rgb.width() as f32 / 2.0, img.rgb.height() as f32 / 2.0);
        let Some(d) = dets.iter().min_by(|a, b| {
            let da = ((a.bbox[0] + a.bbox[2]) / 2.0 - cx).hypot((a.bbox[1] + a.bbox[3]) / 2.0 - cy);
            let db = ((b.bbox[0] + b.bbox[2]) / 2.0 - cx).hypot((b.bbox[1] + b.bbox[3]) / 2.0 - cy);
            da.total_cmp(&db)
        }) else {
            missed += 1;
            continue;
        };
        embs.push(m.embed(&img.rgb, d)?);
        ids.push(person.clone());
    }
    let n = embs.len();
    println!("\n== {model}: {n} faces embedded, {missed} images without a face ({:.0} ms/img)", t0.elapsed().as_secs_f64() * 1e3 / imgs.len() as f64);

    // distance distributions
    let (mut same, mut diff) = (Vec::new(), Vec::new());
    for i in 0..n {
        for j in i + 1..n {
            let d = 1.0 - dot(&embs[i], &embs[j]);
            if ids[i] == ids[j] { same.push(d) } else { diff.push(d) }
        }
    }
    same.sort_by(f32::total_cmp);
    diff.sort_by(f32::total_cmp);
    let q = |v: &Vec<f32>, p: f64| v[((v.len() - 1) as f64 * p) as usize];
    println!("  same-person distance  p50={:.3} p90={:.3} p99={:.3}", q(&same, 0.5), q(&same, 0.9), q(&same, 0.99));
    println!("  diff-person distance  p0.1={:.3} p1={:.3} p50={:.3}", q(&diff, 0.001), q(&diff, 0.01), q(&diff, 0.5));

    let true_people: std::collections::HashSet<_> =
        ids.iter().enumerate().filter(|(i, p)| ids.iter().filter(|q| q == p).count() > 1 && *i < n).map(|(_, p)| p.clone()).collect();
    println!("  ground truth: {} people with ≥2 photos, {} singletons", true_people.len(), ids.iter().filter(|p| !true_people.contains(*p)).count());
    println!("  {:>5} {:>4} | {:>8} {:>9} {:>8} {:>8}", "eps", "minP", "clusters", "precision", "recall", "noise%");
    for &min_pts in &[2usize, 3] {
        for &eps in &[0.40f32, 0.45, 0.50, 0.55, 0.60, 0.65] {
            let l = dbscan(&embs, eps, min_pts);
            let (mut tp, mut fp, mut fn_) = (0u64, 0u64, 0u64);
            for i in 0..n {
                for j in i + 1..n {
                    let same_pred = l[i] != NOISE && l[i] == l[j];
                    match (ids[i] == ids[j], same_pred) {
                        (true, true) => tp += 1,
                        (false, true) => fp += 1,
                        (true, false) => fn_ += 1,
                        _ => {}
                    }
                }
            }
            let clusters = l.iter().filter(|&&x| x != NOISE).collect::<std::collections::HashSet<_>>().len();
            let noise = l.iter().filter(|&&x| x == NOISE).count();
            println!(
                "  {eps:>5.2} {min_pts:>4} | {clusters:>8} {:>8.1}% {:>7.1}% {:>7.1}%",
                100.0 * tp as f64 / (tp + fp).max(1) as f64,
                100.0 * tp as f64 / (tp + fn_).max(1) as f64,
                100.0 * noise as f64 / n as f64
            );
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    match args.first().map(String::as_str) {
        Some("eval-cats") if args.len() >= 3 => eval_cats(&args[1], Path::new(&args[2]), flag("--csv").as_deref()),
        Some("eval-faces") if args.len() >= 3 => eval_faces(&args[1], Path::new(&args[2])),
        Some("library") if args.len() >= 3 => library_cmd(Path::new(&args[1]), &args[2..]),
        Some("classify") if args.len() >= 3 => {
            let mut m = ClipModel::load(&model_dir(), &args[1], Device::Cpu, default_threads())?;
            for f in &args[2..] {
                let img = imageio::load(Path::new(f), 1024)?;
                let e = m.embed(&img.rgb)?;
                let p = m.classify(&e);
                println!("{f}: {} ({:.2})", p.category, p.confidence);
            }
            Ok(())
        }
        Some("faces") if args.len() >= 3 => {
            let mut m = FaceModel::load(&model_dir(), &args[1], Device::Cpu, default_threads())?;
            for f in &args[2..] {
                let img = imageio::load(Path::new(f), 1920)?;
                let d = m.detect(&img.rgb)?;
                println!("{f}: {} faces {:?}", d.len(), d.iter().map(|x| (x.bbox.map(|v| v as i32), (x.score * 100.0) as i32)).collect::<Vec<_>>());
            }
            Ok(())
        }
        Some("text-ids") if args.len() >= 3 => {
            let m = photocore::search::TextModel::load(&model_dir(), &args[1], Device::Cpu)?;
            println!("{:?}", m.token_ids(&args[2])?);
            Ok(())
        }
        Some("search") if args.len() >= 3 => search_cmd(Path::new(&args[1]), &args[2..].join(" ")),
        _ => bail!("usage: photocore eval-cats|eval-faces|classify|faces|text-ids|search <model> <path>..."),
    }
}


/// End-to-end: photocore library <data_dir> <folder>... (scan + index + people, prints a summary)
pub fn library_cmd(data: &Path, folders: &[String]) -> Result<()> {
    use photocore::{db, indexer, people, queries};
    use std::sync::atomic::AtomicBool;
    let lib = db::Library::open(data, &model_dir())?;
    let c = lib.conn()?;
    for f in folders {
        queries::add_source(&c, &std::fs::canonicalize(f)?.to_string_lossy())?;
    }
    let st = db::get_settings(&c)?;
    let cancel = AtomicBool::new(false);
    let t0 = Instant::now();
    let mut last = Instant::now();
    let mut cb = |p: &indexer::Progress| {
        if last.elapsed().as_secs_f32() > 5.0 {
            last = Instant::now();
            eprintln!("  {} {}/{} eta {:?}s", p.phase, p.done, p.total, p.eta_secs);
        }
    };
    let s = indexer::scan(&lib, &cancel, &mut cb)?;
    println!("scan: {s:?} in {:.1}s", t0.elapsed().as_secs_f32());
    let t1 = Instant::now();
    indexer::index(&lib, &cancel, &mut cb)?;
    println!("index: {:.1}s", t1.elapsed().as_secs_f32());
    let r = people::update(&mut lib.conn()?, &st)?;
    println!("people: {r:?}");
    let ov = queries::overview(&c, &st)?;
    println!("overview: photos={} pending={} errors={} people={} duplicates={}", ov.photos, ov.pending, ov.errors, ov.people, ov.duplicates);
    for cat in queries::categories(&c, &st)? {
        if cat.count > 0 {
            print!("{}={} ", cat.name, cat.count);
        }
    }
    println!();
    Ok(())
}

/// photocore search <data_dir> <query>: ranked file names
pub fn search_cmd(data: &Path, query: &str) -> Result<()> {
    use photocore::{db, search};
    let lib = db::Library::open(data, &model_dir())?;
    let c = lib.conn()?;
    let st = db::get_settings(&c)?;
    let t = Instant::now();
    let mut m = search::TextModel::load(&model_dir(), &st.clip_model, Device::Cpu)?;
    let load = t.elapsed();
    let t = Instant::now();
    let r = search::search(&c, &lib, &st, Some(&mut m), query, 600)?;
    println!("load {:?} search {:?} people={:?} text={:?} results={}", load, t.elapsed(), r.people, r.text, r.items.len());
    for it in r.items.iter().take(15) {
        println!("  {}", Path::new(&it.path).strip_prefix(data.parent().unwrap_or(data)).unwrap_or(Path::new(&it.path)).display());
    }
    Ok(())
}
