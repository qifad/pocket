use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use super::{HistoryItem, OcrResult, Translation};
use crate::{state::AppState, winclip, windows};

#[tauri::command]
pub fn ocr_start(app: AppHandle, mode: Option<String>) {
    super::start_capture(&app, mode.as_deref().unwrap_or("ocr"));
}

#[tauri::command]
pub fn capture_show(app: AppHandle) {
    super::show(&app);
}

#[tauri::command]
pub fn capture_close(app: AppHandle) {
    super::close(&app);
}

#[tauri::command]
pub fn capture_origin(app: AppHandle) -> Option<(i32, i32)> {
    super::frame_origin(&app)
}

#[tauri::command]
pub async fn ocr_recognize(app: AppHandle, x: u32, y: u32, w: u32, h: u32) -> Result<OcrResult, String> {
    tauri::async_runtime::spawn_blocking(move || super::recognize(&app, x, y, w, h)).await.map_err(|e| e.to_string())?
}

/// Translate `text`; with `history_id`, the result is stored on that history entry.
#[tauri::command]
pub async fn translate_text(app: AppHandle, text: String, history_id: Option<i64>) -> Result<Translation, String> {
    let t = super::translate(&text).await?;
    if let Some(id) = history_id {
        let _ = app.state::<AppState>().db.with(|c| {
            c.execute(
                "UPDATE ocr_history SET text = ?1, translation = ?2, from_lang = ?3, to_lang = ?4 WHERE id = ?5",
                rusqlite::params![text, t.text, t.from, t.to, id],
            )
        });
        let _ = app.emit("ocr-history-changed", ());
    }
    Ok(t)
}

#[tauri::command]
pub fn ocr_history_list(app: AppHandle, query: String, limit: u32) -> Result<Vec<HistoryItem>, String> {
    let like = format!("%{}%", query.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
    app.state::<AppState>().db.with(|c| {
        c.prepare(
            "SELECT id, image, width, height, text, translation, from_lang, to_lang, created_at FROM ocr_history
             WHERE ?1 = '' OR text LIKE ?2 ESCAPE '\\' OR translation LIKE ?2 ESCAPE '\\'
             ORDER BY created_at DESC LIMIT ?3",
        )?
        .query_map(rusqlite::params![query.trim(), like, limit.min(500)], |r| {
            Ok(HistoryItem {
                id: r.get(0)?,
                image: r.get(1)?,
                width: r.get(2)?,
                height: r.get(3)?,
                text: r.get(4)?,
                translation: r.get(5)?,
                from_lang: r.get(6)?,
                to_lang: r.get(7)?,
                created_at: r.get(8)?,
            })
        })?
        .collect()
    })
}

#[tauri::command]
pub fn ocr_history_delete(app: AppHandle, id: i64) -> Result<(), String> {
    let st = app.state::<AppState>();
    let db = &st.db;
    let img: Option<String> = db.with(|c| c.query_row("SELECT image FROM ocr_history WHERE id = ?1", [id], |r| r.get(0)))?;
    db.with(|c| c.execute("DELETE FROM ocr_history WHERE id = ?1", [id]))?;
    if let Some(p) = img {
        let _ = std::fs::remove_file(p);
    }
    let _ = app.emit("ocr-history-changed", ());
    Ok(())
}

/// Must be async: creating a window from a sync command (which runs on the main thread)
/// deadlocks on Windows, because the new webview needs that same thread's event loop.
#[tauri::command]
pub async fn ocr_pin(app: AppHandle, image: String, x: i32, y: i32, w: u32, h: u32) -> Result<(), String> {
    super::pin(&app, image, x, y, w, h)
}

/// Called by a pin window to learn which image it shows.
#[tauri::command]
pub fn pin_src(app: AppHandle, window: WebviewWindow) -> Option<String> {
    super::pin_src(&app, window.label())
}

#[tauri::command]
pub fn ocr_languages() -> Vec<String> {
    super::languages()
}

/// Put text on the clipboard and paste it into the window the user came from.
#[tauri::command]
pub async fn paste_text(app: AppHandle, text: String) -> Result<(), String> {
    winclip::write_text(&text)?;
    tauri::async_runtime::spawn_blocking(|| winclip::paste_into_previous(0)).await.map_err(|e| e.to_string())?;
    windows::hide_launcher(&app);
    Ok(())
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    winclip::write_text(&text)
}

fn model_dir(app: &AppHandle) -> std::path::PathBuf {
    app.state::<AppState>().data_dir.join(super::paddle::MODEL_DIR)
}

#[tauri::command]
pub fn ocr_model_status(app: AppHandle) -> super::paddle::ModelStatus {
    super::paddle::status(&model_dir(&app))
}

/// Download PaddleOCR models; progress is broadcast as `ocr-model` events (~10 per second).
#[tauri::command]
pub async fn ocr_model_download(app: AppHandle) -> Result<(), String> {
    let dir = model_dir(&app);
    let app2 = app.clone();
    let last = std::sync::Mutex::new(std::time::Instant::now() - std::time::Duration::from_secs(1));
    let r = super::paddle::download(dir.clone(), move |_| {
        let mut l = last.lock().unwrap();
        if l.elapsed().as_millis() >= 100 {
            *l = std::time::Instant::now();
            let _ = app2.emit("ocr-model", super::paddle::status(&model_dir(&app2)));
        }
    })
    .await;
    let _ = app.emit("ocr-model", super::paddle::status(&dir));
    r
}

#[tauri::command]
pub fn ocr_model_cancel() {
    super::paddle::cancel();
}

#[tauri::command]
pub fn ocr_model_remove(app: AppHandle) -> Result<(), String> {
    super::paddle::remove(&model_dir(&app))?;
    let _ = app.emit("ocr-model", super::paddle::status(&model_dir(&app)));
    Ok(())
}

#[tauri::command]
pub fn shot_finish(app: AppHandle, x: u32, y: u32, w: u32, h: u32, action: String) -> Result<super::shot::Shot, String> {
    super::shot::finish(&app, x, y, w, h, &action)
}

#[tauri::command]
pub fn shots_list(app: AppHandle, limit: u32) -> Result<Vec<super::shot::Shot>, String> {
    super::shot::list(&app, limit.min(500))
}

#[tauri::command]
pub fn shot_delete(app: AppHandle, id: i64) -> Result<(), String> {
    super::shot::delete(&app, id)
}

#[tauri::command]
pub fn shot_copy(app: AppHandle, id: i64) -> Result<(), String> {
    super::shot::copy(&app, id)
}

#[tauri::command]
pub fn shot_save(app: AppHandle, id: i64) -> Result<String, String> {
    super::shot::save(&app, id)
}

/// Async: creates a window (see `ocr_pin`).
#[tauri::command]
pub async fn shot_pin(app: AppHandle, id: i64) -> Result<(), String> {
    super::shot::pin_from_history(&app, id)
}

#[tauri::command]
pub fn shot_dir(app: AppHandle) -> String {
    super::shot::save_dir(&app).to_string_lossy().into_owned()
}

#[tauri::command]
pub fn shot_open_dir(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let d = super::shot::save_dir(&app);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    app.opener().open_path(d.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// Open an image with the default viewer.
#[tauri::command]
pub fn open_file(app: AppHandle, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string())
}
