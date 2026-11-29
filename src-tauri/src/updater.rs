//! Self-update from GitHub Releases (tauri-plugin-updater).
//!
//! The release workflow uploads a signed NSIS installer plus `latest.json`. We only install
//! packages whose minisign signature matches the public key in tauri.conf.json, so a tampered
//! download is rejected. Before the installer runs, the database is backed up to
//! `<data>/backups/`, keeping the last few copies.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::state::AppState;

const FIRST_CHECK: Duration = Duration::from_secs(15);
const RECHECK: Duration = Duration::from_secs(6 * 3600);
const KEEP_BACKUPS: usize = 5;

#[derive(Default)]
pub struct UpdaterState {
    pending: Mutex<Option<Update>>,
    busy: Mutex<bool>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    current: String,
    notes: String,
    date: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "download" | "backup" | "install"
    phase: &'static str,
    done: u64,
    total: Option<u64>,
}

fn info(u: &Update) -> UpdateInfo {
    UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone().unwrap_or_default(),
        date: u.date.map(|d| d.to_string()),
    }
}

async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let found = updater.check().await.map_err(|e| format!("检查更新失败：{e}"))?;
    let out = found.as_ref().map(info);
    *app.state::<UpdaterState>().pending.lock().unwrap() = found;
    if let Some(i) = &out {
        let _ = app.emit("update-available", i.clone());
    }
    Ok(out)
}

/// Background checks: shortly after startup, then every few hours, while the setting is on.
pub fn init(app: &AppHandle) {
    app.manage(UpdaterState::default());
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            let on = app.state::<AppState>().settings().update_check;
            if on && !*app.state::<UpdaterState>().busy.lock().unwrap() {
                if let Err(e) = tauri::async_runtime::block_on(check(&app)) {
                    eprintln!("[pocket] {e}");
                }
            }
            std::thread::sleep(RECHECK);
        }
    });
}

/// Copy the database aside before the new version (and its migrations) runs.
fn backup(state: &AppState, from_version: &str) -> Result<(), String> {
    let dir = state.data_dir.join("backups");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    state.db.backup_to(&dir.join(format!("pocket-v{from_version}-{stamp}.db")))?;

    let mut old: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "db") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("pocket-v")))
        .collect();
    // Oldest first.
    old.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    let extra = old.len().saturating_sub(KEEP_BACKUPS);
    for p in &old[..extra] {
        let _ = std::fs::remove_file(p);
    }
    Ok(())
}

pub mod commands {
    use super::*;

    #[tauri::command]
    pub async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
        check(&app).await
    }

    /// Download, verify, back up the database, then hand over to the installer.
    /// On Windows the installer closes Pocket and starts the new version itself.
    #[tauri::command]
    pub async fn update_install(app: AppHandle, state: State<'_, AppState>, up: State<'_, UpdaterState>) -> Result<(), String> {
        {
            let mut busy = up.busy.lock().unwrap();
            if *busy {
                return Err("正在更新中".into());
            }
            *busy = true;
        }
        let result = async {
            let pending = up.pending.lock().unwrap().clone();
            let update = match pending {
                Some(u) => u,
                None => {
                    check(&app).await?;
                    up.pending.lock().unwrap().clone().ok_or_else(|| "已经是最新版本".to_string())?
                }
            };

            let mut done = 0u64;
            let mut last = Instant::now() - Duration::from_secs(1);
            let emit_app = app.clone();
            let bytes = update
                .download(
                    move |chunk, total| {
                        done += chunk as u64;
                        if last.elapsed() >= Duration::from_millis(100) || total == Some(done) {
                            last = Instant::now();
                            let _ = emit_app.emit("update-progress", Progress { phase: "download", done, total });
                        }
                    },
                    || {},
                )
                .await
                .map_err(|e| format!("下载更新失败：{e}"))?;

            let _ = app.emit("update-progress", Progress { phase: "backup", done: 0, total: None });
            backup(&state, &update.current_version)?;

            let _ = app.emit("update-progress", Progress { phase: "install", done: 0, total: None });
            // Free the hotkeys so the new instance can register them straight away.
            let _ = crate::shortcut::release(&app);
            if let Err(e) = update.install(bytes) {
                let shortcuts = state.settings().shortcuts.clone();
                *state.shortcut_errors() = crate::shortcut::apply_all(&app, &shortcuts);
                return Err(format!("安装更新失败：{e}"));
            }
            // Not reached on Windows (the installer exits this process); other platforms restart.
            app.restart();
        }
        .await;
        *up.busy.lock().unwrap() = false;
        result
    }

    /// What the last background check found (the window may have loaded after the event).
    #[tauri::command]
    pub fn update_pending(up: State<'_, UpdaterState>) -> Option<UpdateInfo> {
        up.pending.lock().unwrap().as_ref().map(info)
    }

    #[tauri::command]
    pub fn backups_dir(state: State<'_, AppState>) -> String {
        state.data_dir.join("backups").to_string_lossy().into_owned()
    }
}
