use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64},
        Mutex, MutexGuard,
    },
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{db::Db, settings::Settings};

pub struct AppState {
    pub db: Db,
    pub data_dir: PathBuf,
    pub settings: Mutex<Settings>,
    /// Launched by autostart with `--minimized`: stay in the tray.
    pub start_minimized: bool,
    pub main_shown_once: AtomicBool,
    /// When the launcher was last shown, to ignore the spurious blur that can follow `show()`.
    pub launcher_shown_at: AtomicU64,
    /// Mode prefix the launcher was last opened with ("" / "c " / ";" / "f ").
    pub launcher_mode: Mutex<String>,
    /// Actions whose global shortcut could not be registered, with the reason.
    pub shortcut_errors: Mutex<BTreeMap<String, String>>,
}

impl AppState {
    pub fn settings(&self) -> MutexGuard<'_, Settings> {
        self.settings.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn shortcut_errors(&self) -> MutexGuard<'_, BTreeMap<String, String>> {
        self.shortcut_errors.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Where clipboard images are stored (also the asset-protocol scope).
    pub fn clips_dir(&self) -> PathBuf {
        self.data_dir.join("clips")
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
