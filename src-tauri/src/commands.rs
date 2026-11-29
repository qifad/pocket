use std::sync::atomic::Ordering;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

use crate::{settings, settings::Settings, shortcut, state::AppState, windows};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: String,
    shortcut_errors: std::collections::BTreeMap<String, String>,
    /// [action, label] in display order.
    shortcut_actions: Vec<(String, String)>,
}

#[tauri::command]
pub fn get_settings(app: AppHandle, state: State<'_, AppState>) -> Settings {
    let mut s = state.settings().clone();
    // The registry is the source of truth for autostart (the user may change it elsewhere).
    if let Ok(on) = app.autolaunch().is_enabled() {
        s.autostart = on;
    }
    s
}

#[tauri::command]
pub fn get_app_info(app: AppHandle, state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        data_dir: state.data_dir.to_string_lossy().into_owned(),
        shortcut_errors: state.shortcut_errors().clone(),
        shortcut_actions: settings::SHORTCUT_ACTIONS.iter().map(|(k, l, _)| (k.to_string(), l.to_string())).collect(),
    }
}

/// Partial update, e.g. `{ "theme": "dark" }`. Side effects (shortcut, autostart) are applied
/// first; if one fails nothing is saved and the error is returned for the UI to show.
#[tauri::command]
pub fn update_settings(app: AppHandle, state: State<'_, AppState>, patch: Value) -> Result<Settings, String> {
    let cur = get_settings(app.clone(), state.clone());
    let next = settings::merge(&cur, &patch)?;

    if next.shortcuts != cur.shortcuts {
        let errors = shortcut::apply_all(&app, &next.shortcuts);
        // Only the shortcuts the user just changed decide success; older failures stay listed.
        if let Some((_, e)) = errors.iter().find(|(k, _)| next.shortcuts.get(*k) != cur.shortcuts.get(*k)) {
            let e = e.clone();
            *state.shortcut_errors() = shortcut::apply_all(&app, &cur.shortcuts);
            return Err(e);
        }
        *state.shortcut_errors() = errors;
    }
    if next.autostart != cur.autostart {
        let al = app.autolaunch();
        let r = if next.autostart { al.enable() } else { al.disable() };
        r.map_err(|e| format!("设置开机自启失败：{e}"))?;
    }

    settings::save(&state.db, &next)?;
    *state.settings() = next.clone();
    if next.clipboard_max_items != cur.clipboard_max_items || next.clipboard_max_days != cur.clipboard_max_days {
        let files = state.db.with(|c| crate::clips::prune(c, next.clipboard_max_items, next.clipboard_max_days, crate::state::now_ms() as i64))?;
        crate::clips::remove_files(&files);
        let _ = app.emit("clips-changed", ());
    }
    if next.search_roots != cur.search_roots || next.search_excludes != cur.search_excludes {
        crate::search::reconfigure(&app);
    }
    if next.widget_on_top != cur.widget_on_top {
        windows::apply_widget_on_top(&app, next.widget_on_top);
    }
    let _ = app.emit("settings-changed", &next);
    Ok(next)
}

/// Release the launcher shortcut while the user records a new one, then restore it.
#[tauri::command]
pub fn pause_shortcut(app: AppHandle, state: State<'_, AppState>, paused: bool) -> Result<(), String> {
    if paused {
        shortcut::release(&app)
    } else {
        let map = state.settings().shortcuts.clone();
        *state.shortcut_errors() = shortcut::apply_all(&app, &map);
        Ok(())
    }
}

#[tauri::command]
pub fn show_main(app: AppHandle, page: Option<String>) {
    windows::show_main(&app, page);
}

#[tauri::command]
pub fn hide_launcher(app: AppHandle) {
    windows::hide_launcher(&app);
}

/// Called by each window once its first frame is styled, so the main window never
/// flashes white on startup.
#[tauri::command]
pub fn frontend_ready(window: WebviewWindow, state: State<'_, AppState>) {
    if window.label() == windows::MAIN
        && !state.start_minimized
        && !state.main_shown_once.swap(true, Ordering::Relaxed)
    {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
pub fn open_data_dir(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    app.opener()
        .open_path(state.data_dir.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}
