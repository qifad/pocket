//! Commands for notes, todos, the focus timer and the floating widget.

use tauri::{AppHandle, Emitter, State};

use crate::{
    desk::{self, Note, NotePatch, Todo, TodoPatch},
    focus::{self, DayStat, FocusState},
    state::{now_ms, AppState},
    windows,
};

/// Finished todos stay visible for a day, then drop out of the list.
const DONE_VISIBLE_MS: i64 = 24 * 3600 * 1000;

fn notes_changed(app: &AppHandle) {
    let _ = app.emit("notes-changed", ());
}
fn todos_changed(app: &AppHandle) {
    let _ = app.emit("todos-changed", ());
}

#[tauri::command]
pub fn notes_list(state: State<'_, AppState>) -> Result<Vec<Note>, String> {
    state.db.with(desk::notes_list)
}

#[tauri::command]
pub fn note_create(app: AppHandle, state: State<'_, AppState>) -> Result<Note, String> {
    let n = state.db.with(|c| desk::note_create(c, now_ms() as i64))?;
    notes_changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn note_update(app: AppHandle, state: State<'_, AppState>, id: i64, patch: NotePatch) -> Result<Note, String> {
    let n = state.db.with(|c| desk::note_update(c, id, &patch, now_ms() as i64))?.ok_or("这条便签已被删除")?;
    notes_changed(&app);
    Ok(n)
}

/// Returns the deleted note so the UI can offer undo.
#[tauri::command]
pub fn note_delete(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<Option<Note>, String> {
    let n = state.db.with(|c| desk::note_delete(c, id))?;
    notes_changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn note_restore(app: AppHandle, state: State<'_, AppState>, note: Note) -> Result<(), String> {
    state.db.with(|c| desk::note_restore(c, &note))?;
    notes_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn todos_list(state: State<'_, AppState>) -> Result<Vec<Todo>, String> {
    state.db.with(|c| desk::todos_list(c, now_ms() as i64 - DONE_VISIBLE_MS))
}

#[tauri::command]
pub fn todo_add(app: AppHandle, state: State<'_, AppState>, text: String, due_at: Option<i64>, remind: bool) -> Result<Todo, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("待办内容不能为空".into());
    }
    let t = state.db.with(|c| desk::todo_add(c, text, due_at, remind, now_ms() as i64))?;
    todos_changed(&app);
    Ok(t)
}

#[tauri::command]
pub fn todo_update(app: AppHandle, state: State<'_, AppState>, id: i64, patch: TodoPatch) -> Result<Todo, String> {
    if patch.text.as_ref().is_some_and(|t| t.trim().is_empty()) {
        return Err("待办内容不能为空".into());
    }
    let t = state.db.with(|c| desk::todo_update(c, id, &patch, now_ms() as i64))?.ok_or("这条待办已被删除")?;
    todos_changed(&app);
    Ok(t)
}

#[tauri::command]
pub fn todo_delete(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<Option<Todo>, String> {
    let t = state.db.with(|c| desk::todo_delete(c, id))?;
    todos_changed(&app);
    Ok(t)
}

#[tauri::command]
pub fn todo_restore(app: AppHandle, state: State<'_, AppState>, todo: Todo) -> Result<(), String> {
    state.db.with(|c| desk::todo_restore(c, &todo))?;
    todos_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn todos_reorder(app: AppHandle, state: State<'_, AppState>, ids: Vec<i64>) -> Result<(), String> {
    state.db.with(|c| desk::todos_reorder(c, &ids))?;
    todos_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn todos_clear_done(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let n = state.db.with(desk::todos_clear_done)?;
    todos_changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn focus_get(app: AppHandle) -> FocusState {
    focus::get(&app)
}

#[tauri::command]
pub fn focus_control(app: AppHandle, action: String) -> Result<FocusState, String> {
    focus::control(&app, &action)
}

#[tauri::command]
pub fn focus_stats(app: AppHandle, days: u32) -> Result<Vec<DayStat>, String> {
    focus::stats(&app, days)
}

#[tauri::command]
pub fn widget_toggle(app: AppHandle) {
    windows::toggle_widget(&app);
}

#[tauri::command]
pub fn widget_hide(app: AppHandle) {
    windows::hide_widget(&app);
}

#[tauri::command]
pub fn widget_resize(app: AppHandle, width: f64, height: f64) -> bool {
    windows::resize_widget(&app, width, height)
}
