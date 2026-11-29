//! Commands for clipboard history and snippets.

use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    clips::{self, Clip},
    snippets::{self, Expanded, Snippet},
    state::{now_ms, AppState},
    winclip, windows,
};

fn changed(app: &AppHandle) {
    let _ = app.emit("clips-changed", ());
}

#[tauri::command]
pub fn clips_list(state: State<'_, AppState>, query: String, filter: String, limit: u32, offset: u32) -> Result<Vec<Clip>, String> {
    state.db.with(|c| clips::list(c, &query, &filter, limit.min(500), offset))
}

#[tauri::command]
pub fn clips_count(state: State<'_, AppState>) -> Result<i64, String> {
    state.db.with(clips::count)
}

/// Copy an entry back to the clipboard; with `paste`, also switch to the previous
/// window and press Ctrl+V there.
#[tauri::command]
pub async fn clip_use(app: AppHandle, id: i64, paste: bool) -> Result<(), String> {
    let clip = app.state::<AppState>().db.with(|c| clips::get(c, id))?.ok_or("这条记录已被删除")?;
    winclip::write_clip(&clip)?;
    if paste {
        // Focus goes back to the previous window first; the launcher then hides on blur.
        tauri::async_runtime::spawn_blocking(|| winclip::paste_into_previous(0)).await.map_err(|e| e.to_string())?;
        windows::hide_launcher(&app);
    }
    Ok(())
}

#[tauri::command]
pub fn clip_set_pinned(app: AppHandle, state: State<'_, AppState>, id: i64, pinned: bool) -> Result<(), String> {
    state.db.with(|c| clips::set_pinned(c, id, pinned))?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn clip_delete(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<Option<Clip>, String> {
    let c = state.db.with(|c| clips::delete(c, id))?;
    changed(&app);
    Ok(c)
}

#[tauri::command]
pub fn clip_restore(app: AppHandle, state: State<'_, AppState>, clip: Clip) -> Result<(), String> {
    state.db.with(|c| clips::restore(c, &clip))?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn clips_clear(app: AppHandle, state: State<'_, AppState>, keep_pinned: bool) -> Result<usize, String> {
    let (n, files) = state.db.with(|c| clips::clear(c, keep_pinned))?;
    clips::remove_files(&files);
    changed(&app);
    Ok(n)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    path: String,
    name: String,
    exists: bool,
    is_dir: bool,
    size: u64,
}

#[tauri::command]
pub fn file_infos(paths: Vec<String>) -> Vec<FileInfo> {
    paths
        .into_iter()
        .take(200)
        .map(|p| {
            let meta = std::fs::metadata(&p).ok();
            FileInfo {
                name: Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone()),
                exists: meta.is_some(),
                is_dir: meta.as_ref().is_some_and(|m| m.is_dir()),
                size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                path: p,
            }
        })
        .collect()
}

#[tauri::command]
pub fn snippets_list(state: State<'_, AppState>, query: String) -> Result<Vec<Snippet>, String> {
    state.db.with(|c| snippets::list(c, &query))
}

#[tauri::command]
pub fn snippet_save(app: AppHandle, state: State<'_, AppState>, snippet: Snippet) -> Result<Snippet, String> {
    let s = state.db.with(|c| Ok(snippets::save(c, &snippet, now_ms() as i64)))??;
    let _ = app.emit("snippets-changed", ());
    Ok(s)
}

#[tauri::command]
pub fn snippet_delete(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.db.with(|c| snippets::delete(c, id))?;
    let _ = app.emit("snippets-changed", ());
    Ok(())
}

/// Preview what a snippet body expands to right now (for the editor).
#[tauri::command]
pub fn snippet_preview(body: String) -> Expanded {
    snippets::expand(&body, chrono::Local::now(), winclip::read_text)
}

/// Expand a snippet and copy it; with `paste`, also paste it into the previous window.
#[tauri::command]
pub async fn snippet_use(app: AppHandle, id: i64, paste: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let s = state.db.with(|c| snippets::get(c, id))?.ok_or("片段不存在")?;
    let e = snippets::expand(&s.body, chrono::Local::now(), winclip::read_text);
    winclip::write_text(&e.text)?;
    state.db.with(|c| snippets::bump(c, id))?;
    if paste {
        let back = e.cursor_back;
        tauri::async_runtime::spawn_blocking(move || winclip::paste_into_previous(back)).await.map_err(|e| e.to_string())?;
        windows::hide_launcher(&app);
    }
    Ok(())
}
