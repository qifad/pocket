//! File search: a full index built in the background, kept fresh by filesystem
//! watchers (changes go into a small `Delta` until the next rebuild).

pub mod commands;
mod index;
pub mod matcher;

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, RwLock,
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use notify::{event::ModifyKind, event::RenameMode, EventKind, RecursiveMode, Watcher};
use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{now_ms, AppState};
use index::{Excludes, Index};

/// Rebuild on start when the saved index is older than this.
const STALE_MS: i64 = 6 * 3600 * 1000;
/// Too many live changes means the delta is no longer cheap to scan: rebuild instead.
const MAX_DELTA: usize = 50_000;

#[derive(Default)]
struct Delta {
    /// (full path, file name, is_dir)
    added: Vec<(String, String, bool)>,
    /// Lower-cased full paths removed since the last build.
    removed: HashSet<String>,
}

pub struct SearchState {
    index: RwLock<Arc<Index>>,
    delta: RwLock<Delta>,
    loaded: AtomicBool,
    scanning: AtomicBool,
    cancel: AtomicBool,
    scanned: AtomicU64,
    /// path (lower-case) -> (times opened, last opened ms)
    opens: Mutex<HashMap<String, (i64, i64)>>,
    watchers: Mutex<Vec<notify::RecommendedWatcher>>,
    cache: PathBuf,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IndexStatus {
    /// "loading" | "scanning" | "ready" | "empty"
    pub state: &'static str,
    pub count: usize,
    pub scanned: u64,
    pub roots: Vec<String>,
    pub built_at: i64,
    pub changes: usize,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FileHit {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: i64,
    pub opened: i64,
}

/// Fixed (non-removable, non-network) drives, e.g. ["C:\\", "E:\\", "F:\\"].
pub fn fixed_drives() -> Vec<String> {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives}};
    const DRIVE_FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|d| unsafe { GetDriveTypeW(&HSTRING::from(d.as_str())) } == DRIVE_FIXED)
        .collect()
}

fn roots_for(app: &AppHandle) -> (Vec<String>, Excludes) {
    let s = app.state::<AppState>().settings().clone();
    let roots = if s.search_roots.is_empty() { fixed_drives() } else { s.search_roots.clone() };
    (roots, Excludes::new(&s.search_excludes))
}

pub fn init(app: &AppHandle) {
    let cache = app.state::<AppState>().data_dir.join("file-index.bin");
    let opens = app
        .state::<AppState>()
        .db
        .with(|c| {
            c.prepare("SELECT path, count, last_at FROM file_opens")?
                .query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))?
                .collect::<rusqlite::Result<HashMap<_, _>>>()
        })
        .unwrap_or_default();
    app.manage(SearchState {
        index: RwLock::new(Arc::new(Index::default())),
        delta: RwLock::new(Delta::default()),
        loaded: AtomicBool::new(false),
        scanning: AtomicBool::new(false),
        cancel: AtomicBool::new(false),
        scanned: AtomicU64::new(0),
        opens: Mutex::new(opens),
        watchers: Mutex::new(Vec::new()),
        cache,
    });
    let app = app.clone();
    thread::spawn(move || {
        let st = app.state::<SearchState>();
        let (roots, _) = roots_for(&app);
        let mut fresh = false;
        if let Ok(idx) = Index::load(&st.cache) {
            fresh = idx.roots == roots && now_ms() as i64 - idx.built_at < STALE_MS;
            *st.index.write().unwrap() = Arc::new(idx);
        }
        st.loaded.store(true, Ordering::Relaxed);
        emit_status(&app);
        start_watchers(&app);
        if !fresh {
            rebuild(&app);
        }
    });
}

pub fn status(app: &AppHandle) -> IndexStatus {
    let st = app.state::<SearchState>();
    let idx = st.index.read().unwrap().clone();
    let scanning = st.scanning.load(Ordering::Relaxed);
    IndexStatus {
        state: if !st.loaded.load(Ordering::Relaxed) {
            "loading"
        } else if scanning {
            "scanning"
        } else if idx.len() == 0 {
            "empty"
        } else {
            "ready"
        },
        count: idx.len(),
        scanned: st.scanned.load(Ordering::Relaxed),
        roots: if idx.roots.is_empty() { roots_for(app).0 } else { idx.roots.clone() },
        built_at: idx.built_at,
        changes: st.delta.read().unwrap().added.len(),
    }
}

fn emit_status(app: &AppHandle) {
    let _ = app.emit("index-status", status(app));
}

/// Rebuild the index in the background (no-op if a rebuild is already running).
pub fn rebuild(app: &AppHandle) {
    let st = app.state::<SearchState>();
    if st.scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    st.cancel.store(false, Ordering::Relaxed);
    st.scanned.store(0, Ordering::Relaxed);
    emit_status(app);
    let app = app.clone();
    thread::spawn(move || {
        let st = app.state::<SearchState>();
        // Progress ticker.
        let ticker = {
            let app = app.clone();
            thread::spawn(move || {
                let st = app.state::<SearchState>();
                while st.scanning.load(Ordering::Relaxed) {
                    emit_status(&app);
                    thread::sleep(Duration::from_millis(400));
                }
            })
        };
        let (roots, ex) = roots_for(&app);
        let started = Instant::now();
        let mut idx = Index::build(&roots, &ex, &st.scanned, &st.cancel);
        if !st.cancel.load(Ordering::Relaxed) {
            idx.built_at = now_ms() as i64;
            eprintln!("[pocket] indexed {} entries in {:.1}s", idx.len(), started.elapsed().as_secs_f32());
            let idx = Arc::new(idx);
            *st.index.write().unwrap() = idx.clone();
            *st.delta.write().unwrap() = Delta::default();
            if let Err(e) = idx.save(&st.cache) {
                eprintln!("[pocket] could not save file index: {e}");
            }
        }
        st.scanning.store(false, Ordering::SeqCst);
        let _ = ticker.join();
        emit_status(&app);
    });
}

/// Settings changed: cancel any running scan, re-watch and rebuild with the new scope.
pub fn reconfigure(app: &AppHandle) {
    let st = app.state::<SearchState>();
    st.cancel.store(true, Ordering::Relaxed);
    let app = app.clone();
    thread::spawn(move || {
        let st = app.state::<SearchState>();
        while st.scanning.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(50));
        }
        start_watchers(&app);
        rebuild(&app);
    });
}

fn start_watchers(app: &AppHandle) {
    let st = app.state::<SearchState>();
    let (roots, ex) = roots_for(app);
    let ex = Arc::new(ex);
    let mut ws = Vec::new();
    for root in roots {
        let app2 = app.clone();
        let ex2 = ex.clone();
        let w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                on_fs_event(&app2, &ex2, ev);
            }
        });
        match w {
            Ok(mut w) => match w.watch(Path::new(&root), RecursiveMode::Recursive) {
                Ok(()) => ws.push(w),
                Err(e) => eprintln!("[pocket] cannot watch {root}: {e}"),
            },
            Err(e) => eprintln!("[pocket] watcher error: {e}"),
        }
    }
    *st.watchers.lock().unwrap() = ws;
}

fn on_fs_event(app: &AppHandle, ex: &Excludes, ev: notify::Event) {
    let (removed, added): (Vec<&PathBuf>, Vec<&PathBuf>) = match ev.kind {
        EventKind::Create(_) => (vec![], ev.paths.iter().collect()),
        EventKind::Remove(_) => (ev.paths.iter().collect(), vec![]),
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) => (ev.paths.iter().collect(), vec![]),
        EventKind::Modify(ModifyKind::Name(RenameMode::To)) => (vec![], ev.paths.iter().collect()),
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) if ev.paths.len() == 2 => (vec![&ev.paths[0]], vec![&ev.paths[1]]),
        _ => return,
    };
    let st = app.state::<SearchState>();
    let mut d = st.delta.write().unwrap();
    for p in removed {
        let s = p.to_string_lossy().into_owned();
        d.added.retain(|(a, _, _)| *a != s);
        d.removed.insert(s.to_lowercase());
    }
    for p in added {
        if ex.excludes(p) {
            continue;
        }
        let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        let s = p.to_string_lossy().into_owned();
        d.removed.remove(&s.to_lowercase());
        if !d.added.iter().any(|(a, _, _)| *a == s) {
            d.added.push((s, name, p.is_dir()));
        }
    }
    if d.added.len() > MAX_DELTA {
        drop(d);
        rebuild(app);
    }
}

fn is_removed(removed: &HashSet<String>, path: &str) -> bool {
    if removed.is_empty() {
        return false;
    }
    Path::new(path).ancestors().any(|a| removed.contains(&a.to_string_lossy().to_lowercase()))
}

/// Search index + live changes, then re-rank the best candidates with how often
/// and how recently each file was opened from Pocket.
pub fn query(app: &AppHandle, q: &str, limit: usize) -> Vec<FileHit> {
    let parsed = matcher::parse(q);
    if parsed.is_empty() {
        return Vec::new();
    }
    let st = app.state::<SearchState>();
    let idx = st.index.read().unwrap().clone();
    let mut cands: Vec<(String, String, bool, i32)> =
        idx.search(&parsed, 200).into_iter().map(|(i, s)| (idx.path(i), idx.name(i).to_string(), idx.is_dir(i), s)).collect();
    {
        let d = st.delta.read().unwrap();
        for (path, name, dir) in &d.added {
            let py = matcher::pinyin_initials(name);
            if let Some(s) = matcher::score(name, py.as_deref(), &parsed, *dir) {
                cands.push((path.clone(), name.clone(), *dir, s));
            }
        }
        cands.retain(|(p, ..)| !is_removed(&d.removed, p));
    }
    let opens = st.opens.lock().unwrap();
    let now = now_ms() as i64;
    let mut seen = HashSet::new();
    let mut ranked: Vec<(i32, String, String, bool, i64)> = cands
        .into_iter()
        .filter(|(p, ..)| seen.insert(p.to_lowercase()))
        .map(|(p, n, dir, s)| {
            let (count, last) = opens.get(&p.to_lowercase()).copied().unwrap_or((0, 0));
            let recency = if last > 0 { (30 - ((now - last) / 86_400_000).min(30)) as i32 * 4 } else { 0 };
            let depth = p.matches('\\').count() as i32;
            (s + (count.min(20) as i32) * 30 + recency - depth * 4, p, n, dir, last)
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.len().cmp(&b.1.len())));
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, path, name, is_dir, opened)| {
            let meta = std::fs::metadata(&path).ok();
            FileHit {
                size: meta.as_ref().filter(|m| m.is_file()).map(|m| m.len()).unwrap_or(0),
                modified: meta
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0),
                path,
                name,
                is_dir,
                opened,
            }
        })
        .collect()
}

pub fn record_open(app: &AppHandle, path: &str) {
    let st = app.state::<SearchState>();
    let key = path.to_lowercase();
    let now = now_ms() as i64;
    let mut opens = st.opens.lock().unwrap();
    let e = opens.entry(key.clone()).or_insert((0, 0));
    e.0 += 1;
    e.1 = now;
    let (count, last) = *e;
    drop(opens);
    let _ = app.state::<AppState>().db.with(|c| {
        c.execute(
            "INSERT INTO file_opens (path, count, last_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET count = excluded.count, last_at = excluded.last_at",
            params![key, count, last],
        )
    });
}
