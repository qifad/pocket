use std::process::Command;

use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use super::{FileHit, IndexStatus};
use crate::winclip;

#[tauri::command]
pub async fn files_search(app: AppHandle, query: String, limit: usize) -> Result<Vec<FileHit>, String> {
    tauri::async_runtime::spawn_blocking(move || super::query(&app, &query, limit.min(100))).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn index_status(app: AppHandle) -> IndexStatus {
    super::status(&app)
}

#[tauri::command]
pub fn index_rebuild(app: AppHandle) {
    super::rebuild(&app);
}

#[tauri::command]
pub fn fixed_drives() -> Vec<String> {
    super::fixed_drives()
}

#[tauri::command]
pub fn file_open(app: AppHandle, path: String) -> Result<(), String> {
    if !std::path::Path::new(&path).exists() {
        return Err("文件已不存在".into());
    }
    app.opener().open_path(&path, None::<&str>).map_err(|e| format!("无法打开：{e}"))?;
    super::record_open(&app, &path);
    Ok(())
}

/// Open Explorer with the item selected.
#[tauri::command]
pub fn file_reveal(app: AppHandle, path: String) -> Result<(), String> {
    Command::new("explorer").arg(format!("/select,{path}")).spawn().map_err(|e| format!("无法打开资源管理器：{e}"))?;
    super::record_open(&app, &path);
    Ok(())
}

#[tauri::command]
pub fn file_copy_path(path: String) -> Result<(), String> {
    winclip::write_text(&path)
}
