//! Tauri shell: thin commands over `photocore`. Long jobs (download, scan,
//! index, export) run on a background thread and report via `job` events.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use photocore::db::{self, Library, Settings};
use photocore::export;
use photocore::indexer::{self, Progress};
use photocore::models;
use photocore::people;
use photocore::queries::{self, Filter};
use photocore::registry;
use photocore::runtime;
use photocore::search::{self, TextModel};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    format!("{e:#}")
}

/// The text encoder is ~1 GB in RAM: load on first search, drop when idle.
type TextSlot = Arc<Mutex<Option<(TextModel, Instant)>>>;
const TEXT_IDLE: Duration = Duration::from_secs(300);

struct AppState {
    lib: Library,
    job: Mutex<Option<String>>, // name of the running job
    cancel: Arc<AtomicBool>,
    text: TextSlot,
}

#[derive(Clone, Serialize)]
struct JobEvent {
    job: String,
    phase: String,
    done: u64,
    total: u64,
    current: Option<String>,
    errors: usize,
    eta_secs: Option<u64>,
    finished: bool,
    error: Option<String>,
    message: Option<String>,
}

impl JobEvent {
    fn new(job: &str, phase: &str) -> Self {
        Self {
            job: job.into(),
            phase: phase.into(),
            done: 0,
            total: 0,
            current: None,
            errors: 0,
            eta_secs: None,
            finished: false,
            error: None,
            message: None,
        }
    }
}

/// Throttle progress events so the UI isn't flooded.
struct Emit {
    app: AppHandle,
    last: Instant,
}
impl Emit {
    fn send(&mut self, ev: JobEvent, force: bool) {
        if force || self.last.elapsed() > Duration::from_millis(150) {
            self.last = Instant::now();
            let _ = self.app.emit("job", ev);
        }
    }
}

fn start_job(app: &AppHandle, st: &State<AppState>, name: &str, f: impl FnOnce(&Library, &AtomicBool, &mut Emit) -> anyhow::Result<String> + Send + 'static) -> CmdResult<()> {
    let mut job = st.job.lock();
    if let Some(j) = job.as_ref() {
        return Err(format!("งาน \"{j}\" กำลังทำอยู่ — รอให้เสร็จหรือกดยกเลิกก่อน"));
    }
    *job = Some(name.to_string());
    st.cancel.store(false, Ordering::Relaxed);
    let (lib, cancel, app2, name) = (st.lib.clone(), st.cancel.clone(), app.clone(), name.to_string());
    std::thread::spawn(move || {
        let mut em = Emit { app: app2.clone(), last: Instant::now() - Duration::from_secs(1) };
        let r = f(&lib, &cancel, &mut em);
        let mut ev = JobEvent::new(&name, "done");
        ev.finished = true;
        match r {
            Ok(msg) => ev.message = Some(msg),
            Err(e) => ev.error = Some(if cancel.load(Ordering::Relaxed) { "ยกเลิกแล้ว".into() } else { format!("{e:#}") }),
        }
        *app2.state::<AppState>().job.lock() = None;
        em.send(ev, true);
    });
    Ok(())
}

// ------------------------------------------------------------------ state
#[derive(Serialize)]
struct ModelChoice {
    id: String,
    kind: &'static str,
    installed: bool,
    download_bytes: u64,
    available: bool,
}

#[derive(Serialize)]
struct AppInfo {
    settings: Settings,
    overview: queries::Overview,
    presets: Vec<registry::Preset>,
    models: Vec<ModelChoice>,
    gpu_backends: Vec<&'static str>,
    job: Option<String>,
    data_dir: String,
}

#[tauri::command]
fn get_state(st: State<AppState>) -> CmdResult<AppInfo> {
    let c = st.lib.conn().map_err(err)?;
    let settings = db::get_settings(&c).map_err(err)?;
    let reg = registry::registry();
    let mut models = Vec::new();
    for m in &reg.clip {
        if let Some(s) = models::status(&st.lib.model_dir, &m.id) {
            models.push(ModelChoice { id: s.id, kind: s.kind, installed: s.installed, download_bytes: s.download_bytes, available: registry::has_labels(&m.id) });
        }
    }
    for m in &reg.face {
        if let Some(s) = models::status(&st.lib.model_dir, &m.id) {
            models.push(ModelChoice { id: s.id, kind: s.kind, installed: s.installed, download_bytes: s.download_bytes, available: true });
        }
    }
    Ok(AppInfo {
        overview: queries::overview(&c, &settings).map_err(err)?,
        settings,
        presets: reg.presets.clone(),
        models,
        gpu_backends: runtime::gpu_backends(),
        job: st.job.lock().clone(),
        data_dir: st.lib.data_dir.to_string_lossy().into(),
    })
}

#[tauri::command]
fn save_settings(st: State<AppState>, settings: Settings) -> CmdResult<()> {
    if registry::clip_spec(&settings.clip_model).is_none() || !registry::has_labels(&settings.clip_model) {
        return Err(format!("โมเดลจัดหมวด {} ยังไม่รองรับ", settings.clip_model));
    }
    if registry::face_spec(&settings.face_model).is_none() {
        return Err(format!("ไม่รู้จักโมเดลหน้าคน {}", settings.face_model));
    }
    let c = st.lib.conn().map_err(err)?;
    db::set_settings(&c, &settings).map_err(err)
}

#[tauri::command]
fn add_source(app: AppHandle, st: State<AppState>, path: String) -> CmdResult<()> {
    let p = PathBuf::from(&path);
    if !p.is_dir() {
        return Err("ไม่พบโฟลเดอร์นี้".into());
    }
    if p.starts_with(&st.lib.data_dir) {
        return Err("เลือกโฟลเดอร์ข้อมูลของโปรแกรมไม่ได้".into());
    }
    let _ = app.asset_protocol_scope().allow_directory(&p, true);
    queries::add_source(&st.lib.conn().map_err(err)?, &path).map_err(err)
}

#[tauri::command]
fn remove_source(st: State<AppState>, id: i64) -> CmdResult<()> {
    queries::remove_source(&st.lib.conn().map_err(err)?, id).map_err(err)
}

// ------------------------------------------------------------------ jobs
#[tauri::command]
fn start_indexing(app: AppHandle, st: State<AppState>) -> CmdResult<()> {
    start_job(&app, &st, "index", |lib, cancel, em| {
        let settings = db::get_settings(&lib.conn()?)?;
        // 1. models — one progress bar over all missing files
        let ids = [&settings.clip_model, &settings.face_model];
        let total: u64 = ids.iter().filter_map(|id| models::status(&lib.model_dir, id)).map(|s| s.download_bytes).sum();
        let mut base = 0u64;
        for id in ids {
            let missing = models::status(&lib.model_dir, id).map(|s| s.download_bytes).unwrap_or(0);
            if missing > 0 {
                models::ensure(&lib.model_dir, id, cancel, |d, _| {
                    let mut ev = JobEvent::new("index", "download");
                    ev.done = base + d;
                    ev.total = total;
                    ev.current = Some(id.clone());
                    em.send(ev, false);
                })?;
                base += missing;
            }
        }
        // 2. scan folders
        let mut cb = |p: &Progress| em.send(progress_event("index", p), false);
        let scan = indexer::scan(lib, cancel, &mut cb)?;
        // 3. models over new photos
        indexer::index(lib, cancel, &mut cb)?;
        // 4. people
        em.send(JobEvent::new("index", "people"), true);
        let pr = people::update(&mut lib.conn()?, &settings)?;
        Ok(format!(
            "พบรูป {} รูป (ใหม่ {}, เปลี่ยน {}, หายไป {}) · บุคคลใหม่ {} · หน้าที่จับคู่เพิ่ม {}",
            scan.found, scan.added, scan.changed, scan.missing, pr.new_people, pr.attached
        ))
    })
}

fn progress_event(job: &str, p: &Progress) -> JobEvent {
    let mut ev = JobEvent::new(job, p.phase);
    ev.done = p.done as u64;
    ev.total = p.total as u64;
    ev.current = p.current.clone();
    ev.errors = p.errors;
    ev.eta_secs = p.eta_secs;
    ev
}

#[tauri::command]
fn cancel_job(st: State<AppState>) {
    st.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
fn regroup_people(app: AppHandle, st: State<AppState>) -> CmdResult<()> {
    start_job(&app, &st, "people", |lib, _cancel, em| {
        em.send(JobEvent::new("people", "people"), true);
        let mut c = lib.conn()?;
        let s = db::get_settings(&c)?;
        let r = people::regroup(&mut c, &s)?;
        Ok(format!("จัดกลุ่มใหม่แล้ว: บุคคลใหม่ {} · ยังไม่จัดกลุ่ม {} หน้า", r.new_people, r.ungrouped))
    })
}

// ------------------------------------------------------------- categories
#[tauri::command]
fn categories(st: State<AppState>) -> CmdResult<Vec<queries::CategoryInfo>> {
    let c = st.lib.conn().map_err(err)?;
    let s = db::get_settings(&c).map_err(err)?;
    queries::categories_with(&c, &s, Some(&st.lib)).map_err(err)
}

#[tauri::command]
fn rename_category(st: State<AppState>, key: String, name: String) -> CmdResult<()> {
    queries::rename_category(&st.lib.conn().map_err(err)?, &key, &name).map_err(err)
}

#[tauri::command]
fn hide_category(st: State<AppState>, key: String, hidden: bool) -> CmdResult<()> {
    queries::hide_category(&st.lib.conn().map_err(err)?, &key, hidden).map_err(err)
}

#[tauri::command]
fn set_photo_category(st: State<AppState>, photo_ids: Vec<i64>, key: Option<String>) -> CmdResult<()> {
    queries::set_photo_category(&mut st.lib.conn().map_err(err)?, &photo_ids, key.as_deref()).map_err(err)
}

// ------------------------------------------------------------------ photos
#[derive(Serialize)]
struct Page {
    total: i64,
    items: Vec<queries::PhotoItem>,
}

#[tauri::command]
fn photos(st: State<AppState>, filter: Filter, offset: i64, limit: i64) -> CmdResult<Page> {
    let c = st.lib.conn().map_err(err)?;
    let s = db::get_settings(&c).map_err(err)?;
    let (total, items) = queries::photos(&c, &st.lib, &s, &filter, offset, limit.clamp(1, 1000)).map_err(err)?;
    Ok(Page { total, items })
}

#[tauri::command]
fn photo_detail(st: State<AppState>, id: i64) -> CmdResult<queries::PhotoDetail> {
    let c = st.lib.conn().map_err(err)?;
    let s = db::get_settings(&c).map_err(err)?;
    queries::photo_detail(&c, &st.lib, &s, id).map_err(err)
}

#[tauri::command]
fn reveal(app: AppHandle, path: String) -> CmdResult<()> {
    app.opener().reveal_item_in_dir(&path).map_err(err)
}

#[tauri::command]
fn open_path(app: AppHandle, path: String) -> CmdResult<()> {
    app.opener().open_path(&path, None::<&str>).map_err(err)
}

// ------------------------------------------------------------------ people
#[tauri::command]
fn people_list(st: State<AppState>, include_hidden: bool) -> CmdResult<Vec<queries::PersonInfo>> {
    queries::people(&st.lib.conn().map_err(err)?, &st.lib, include_hidden).map_err(err)
}

#[tauri::command]
fn person_faces(st: State<AppState>, id: i64) -> CmdResult<Vec<queries::FaceItem>> {
    queries::person_faces(&st.lib.conn().map_err(err)?, &st.lib, id).map_err(err)
}

#[tauri::command]
fn ungrouped_faces(st: State<AppState>, limit: i64) -> CmdResult<Vec<queries::FaceItem>> {
    let c = st.lib.conn().map_err(err)?;
    let s = db::get_settings(&c).map_err(err)?;
    queries::ungrouped_faces(&c, &st.lib, &s, limit).map_err(err)
}

#[tauri::command]
fn rename_person(st: State<AppState>, id: i64, name: String) -> CmdResult<()> {
    people::rename(&st.lib.conn().map_err(err)?, id, &name).map_err(err)
}

#[tauri::command]
fn merge_people(st: State<AppState>, into: i64, from: Vec<i64>) -> CmdResult<()> {
    people::merge(&mut st.lib.conn().map_err(err)?, into, &from).map_err(err)
}

#[tauri::command]
fn remove_faces(st: State<AppState>, face_ids: Vec<i64>) -> CmdResult<()> {
    people::remove_faces(&mut st.lib.conn().map_err(err)?, &face_ids).map_err(err)
}

/// Assign faces to an existing person, or to a brand-new one when `person` is None.
#[tauri::command]
fn assign_faces(st: State<AppState>, face_ids: Vec<i64>, person: Option<i64>, name: Option<String>) -> CmdResult<i64> {
    let mut c = st.lib.conn().map_err(err)?;
    let pid = match person {
        Some(p) => p,
        None => {
            c.execute("INSERT INTO persons(name) VALUES(?1)", [name.as_deref().map(str::trim).filter(|s| !s.is_empty())]).map_err(err)?;
            c.last_insert_rowid()
        }
    };
    people::assign_faces(&mut c, &face_ids, pid).map_err(err)?;
    Ok(pid)
}

#[tauri::command]
fn hide_person(st: State<AppState>, id: i64, hidden: bool) -> CmdResult<()> {
    people::set_hidden(&st.lib.conn().map_err(err)?, id, hidden).map_err(err)
}

// ------------------------------------------------------------------ search
#[derive(Serialize)]
struct SearchStatus {
    /// current category model has a text encoder (Lite doesn't)
    supported: bool,
    installed: bool,
    download_bytes: u64,
}

#[tauri::command]
fn search_status(st: State<AppState>) -> CmdResult<SearchStatus> {
    let s = db::get_settings(&st.lib.conn().map_err(err)?).map_err(err)?;
    Ok(match models::status(&st.lib.model_dir, &format!("{}{}", s.clip_model, models::SEARCH_SUFFIX)) {
        Some(m) => SearchStatus { supported: true, installed: m.installed, download_bytes: m.download_bytes },
        None => SearchStatus { supported: false, installed: false, download_bytes: 0 },
    })
}

#[tauri::command]
fn install_search(app: AppHandle, st: State<AppState>) -> CmdResult<()> {
    start_job(&app, &st, "search-model", |lib, cancel, em| {
        let s = db::get_settings(&lib.conn()?)?;
        search::search_spec(&s.clip_model)?;
        let id = format!("{}{}", s.clip_model, models::SEARCH_SUFFIX);
        models::ensure(&lib.model_dir, &id, cancel, |d, t| {
            let mut ev = JobEvent::new("search-model", "download");
            ev.done = d;
            ev.total = t;
            ev.current = Some(id.clone());
            em.send(ev, false);
        })?;
        Ok("ติดตั้งตัวค้นหาด้วยข้อความแล้ว".into())
    })
}

/// Runs off the main thread: the first query loads the text encoder (a few seconds).
#[tauri::command]
async fn search(st: State<'_, AppState>, query: String, limit: Option<usize>) -> CmdResult<search::SearchResult> {
    let (lib, slot) = (st.lib.clone(), st.text.clone());
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<search::SearchResult> {
        let c = lib.conn()?;
        let s = db::get_settings(&c)?;
        let limit = limit.unwrap_or(600).clamp(1, 2000);
        let (_, text) = search::parse_people(&c, &query)?;
        let installed = models::status(&lib.model_dir, &format!("{}{}", s.clip_model, models::SEARCH_SUFFIX)).map(|m| m.installed).unwrap_or(false);
        if text.is_empty() || !installed {
            return search::search(&c, &lib, &s, None, &query, limit);
        }
        let mut guard = slot.lock();
        if guard.as_ref().map(|(m, _)| m.clip_id != s.clip_model).unwrap_or(true) {
            *guard = None; // free the old one first
            *guard = Some((TextModel::load(&lib.model_dir, &s.clip_model, s.device)?, Instant::now()));
        }
        let (m, used) = guard.as_mut().unwrap();
        *used = Instant::now();
        search::search(&c, &lib, &s, Some(m), &query, limit)
    })
    .await
    .map_err(err)?
    .map_err(err)
}

// ------------------------------------------------------------------ albums
#[tauri::command]
fn albums(st: State<AppState>) -> CmdResult<Vec<queries::AlbumInfo>> {
    queries::albums(&st.lib.conn().map_err(err)?, &st.lib).map_err(err)
}

#[tauri::command]
fn create_album(st: State<AppState>, name: String, photo_ids: Vec<i64>) -> CmdResult<i64> {
    let mut c = st.lib.conn().map_err(err)?;
    let id = queries::create_album(&c, &name).map_err(err)?;
    queries::album_add(&mut c, id, &photo_ids).map_err(err)?;
    Ok(id)
}

#[tauri::command]
fn rename_album(st: State<AppState>, id: i64, name: String) -> CmdResult<()> {
    queries::rename_album(&st.lib.conn().map_err(err)?, id, &name).map_err(err)
}

#[tauri::command]
fn delete_album(st: State<AppState>, id: i64) -> CmdResult<()> {
    queries::delete_album(&st.lib.conn().map_err(err)?, id).map_err(err)
}

#[tauri::command]
fn album_add(st: State<AppState>, id: i64, photo_ids: Vec<i64>) -> CmdResult<()> {
    queries::album_add(&mut st.lib.conn().map_err(err)?, id, &photo_ids).map_err(err)
}

#[tauri::command]
fn album_remove(st: State<AppState>, id: i64, photo_ids: Vec<i64>) -> CmdResult<()> {
    queries::album_remove(&mut st.lib.conn().map_err(err)?, id, &photo_ids).map_err(err)
}

// ------------------------------------------------------------------ export
#[derive(Serialize)]
struct PlanSummary {
    folders: Vec<(String, usize)>,
    files: usize,
    already: usize,
    new_bytes: u64,
    sample: Vec<(String, String)>,
}

#[tauri::command]
fn export_preview(st: State<AppState>, req: export::Request) -> CmdResult<PlanSummary> {
    let c = st.lib.conn().map_err(err)?;
    let s = db::get_settings(&c).map_err(err)?;
    let p = export::plan(&c, &s, &req).map_err(err)?;
    Ok(PlanSummary {
        files: p.items.len(),
        already: p.items.iter().filter(|i| i.exists).count(),
        new_bytes: p.new_bytes,
        sample: p
            .items
            .iter()
            .filter(|i| !i.exists)
            .take(8)
            .map(|i| (i.src.to_string_lossy().into(), i.dest.to_string_lossy().into()))
            .collect(),
        folders: p.folders,
    })
}

#[tauri::command]
fn export_run(app: AppHandle, st: State<AppState>, req: export::Request) -> CmdResult<()> {
    start_job(&app, &st, "export", move |lib, cancel, em| {
        let c = lib.conn()?;
        let s = db::get_settings(&c)?;
        let p = export::plan(&c, &s, &req)?;
        let out = export::run(&p, req.mode, cancel, |d, t| {
            let mut ev = JobEvent::new("export", "export");
            ev.done = d as u64;
            ev.total = t as u64;
            em.send(ev, false);
        })?;
        c.execute(
            "INSERT INTO exports(target,mode,copied,skipped) VALUES(?1,?2,?3,?4)",
            rusqlite_params(&req.target.to_string_lossy(), &format!("{:?}", req.mode), (out.copied + out.linked) as i64, out.skipped as i64),
        )?;
        let mut msg = format!("ส่งออกแล้ว {} ไฟล์ (ข้ามที่มีอยู่แล้ว {})", out.copied + out.linked, out.skipped);
        if !out.failed.is_empty() {
            msg += &format!(" · ล้มเหลว {} ไฟล์ เช่น {}: {}", out.failed.len(), out.failed[0].0, out.failed[0].1);
        }
        Ok(msg)
    })
}

fn rusqlite_params<'a>(a: &'a str, b: &'a str, c: i64, d: i64) -> (&'a str, &'a str, i64, i64) {
    (a, b, c, d)
}

// ------------------------------------------------------------------ main
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            // Dev convenience: reuse an existing model cache instead of re-downloading.
            let model_dir = std::env::var_os("PHOTOCORE_MODELS").map(PathBuf::from).unwrap_or_else(|| data_dir.join("models"));
            let lib = Library::open(&data_dir.join("library"), &model_dir)?;
            // Originals live in user-chosen folders: allow the asset protocol to serve them.
            if let Ok(c) = lib.conn() {
                if let Ok(ov) = queries::overview(&c, &db::get_settings(&c).unwrap_or_default()) {
                    for s in ov.sources {
                        let _ = app.asset_protocol_scope().allow_directory(&s.path, true);
                    }
                }
            }
            let _ = app.asset_protocol_scope().allow_directory(&lib.data_dir, true);
            let text: TextSlot = Arc::new(Mutex::new(None));
            let idle = text.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(30));
                let mut g = idle.lock();
                if g.as_ref().map(|(_, t)| t.elapsed() > TEXT_IDLE).unwrap_or(false) {
                    *g = None;
                }
            });
            app.manage(AppState { lib, job: Mutex::new(None), cancel: Arc::new(AtomicBool::new(false)), text });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state, save_settings, add_source, remove_source,
            start_indexing, cancel_job, regroup_people,
            categories, rename_category, hide_category, set_photo_category,
            photos, photo_detail, reveal, open_path,
            people_list, person_faces, ungrouped_faces, rename_person, merge_people, remove_faces, assign_faces, hide_person,
            albums, create_album, rename_album, delete_album, album_add, album_remove,
            export_preview, export_run,
            search_status, install_search, search,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Photo Organizer");
}
