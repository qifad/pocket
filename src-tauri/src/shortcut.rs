//! Global shortcuts: one per action (launcher, clipboard, snippets, …).

use std::{
    collections::{BTreeMap, HashMap},
    sync::{OnceLock, RwLock},
};

use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

/// Registered hotkey id -> action name, read by the plugin's handler.
fn ids() -> &'static RwLock<HashMap<u32, String>> {
    static IDS: OnceLock<RwLock<HashMap<u32, String>>> = OnceLock::new();
    IDS.get_or_init(Default::default)
}

pub fn action_for(id: u32) -> Option<String> {
    ids().read().ok()?.get(&id).cloned()
}

/// Replace all registered shortcuts with `map` (action -> accelerator; empty = off).
/// Returns the actions that could not be registered, with a reason.
pub fn apply_all<R: Runtime>(app: &AppHandle<R>, map: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut table = ids().write().unwrap_or_else(|e| e.into_inner());
    table.clear();
    let mut errors = BTreeMap::new();
    for (action, accel) in map {
        if accel.trim().is_empty() {
            continue;
        }
        match accel.parse::<Shortcut>() {
            Err(e) => {
                errors.insert(action.clone(), format!("快捷键格式无效：{e}"));
            }
            Ok(sc) => match gs.register(sc) {
                Ok(()) => {
                    table.insert(sc.id(), action.clone());
                }
                Err(e) => {
                    errors.insert(action.clone(), format!("{accel} 可能已被其他程序占用（{e}）"));
                }
            },
        }
    }
    errors
}

/// Temporarily release every shortcut, e.g. while the user records a new one.
pub fn release<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    app.global_shortcut().unregister_all().map_err(|e| e.to_string())
}
