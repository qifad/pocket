use std::sync::atomic::Ordering;

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Runtime, Window, WindowEvent};

use crate::state::{now_ms, AppState};

pub const MAIN: &str = "main";
pub const LAUNCHER: &str = "launcher";

pub fn show_main<R: Runtime>(app: &AppHandle<R>, page: Option<String>) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Some(p) = page {
            let _ = w.emit_to(MAIN, "navigate", p);
        }
    }
}

/// What a global shortcut does. Launcher-based actions open the launcher pre-filled
/// with their mode prefix ("c " clipboard, ";" snippets, "f " files).
pub fn run_action(app: &AppHandle, action: &str) {
    match action {
        "launcher" => toggle_launcher(app, ""),
        "clipboard" => toggle_launcher(app, "c "),
        "snippets" => toggle_launcher(app, ";"),
        "files" => toggle_launcher(app, "f "),
        "main" => toggle_main(app),
        "ocr" => crate::ocr::start_capture(app, "ocr"),
        "shot" => crate::ocr::start_capture(app, "shot"),
        _ => {}
    }
}

fn toggle_main<R: Runtime>(app: &AppHandle<R>) {
    let Some(w) = app.get_webview_window(MAIN) else { return };
    if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(false) {
        let _ = w.hide();
    } else {
        show_main(app, None);
    }
}

/// Same shortcut again closes the launcher; another mode's shortcut switches mode in place.
pub fn toggle_launcher<R: Runtime>(app: &AppHandle<R>, prefix: &str) {
    let Some(w) = app.get_webview_window(LAUNCHER) else { return };
    let open = w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false);
    let same = *app.state::<AppState>().launcher_mode.lock().unwrap_or_else(|e| e.into_inner()) == prefix;
    if open && same {
        let _ = w.hide();
    } else if open {
        *app.state::<AppState>().launcher_mode.lock().unwrap_or_else(|e| e.into_inner()) = prefix.to_string();
        let _ = w.emit_to(LAUNCHER, "launcher-mode", prefix);
    } else {
        show_launcher(app, prefix);
    }
}

pub fn show_launcher<R: Runtime>(app: &AppHandle<R>, prefix: &str) {
    let Some(w) = app.get_webview_window(LAUNCHER) else { return };
    *app.state::<AppState>().launcher_mode.lock().unwrap_or_else(|e| e.into_inner()) = prefix.to_string();
    // Open on the monitor the mouse is on, horizontally centred, a fifth of the way down.
    let monitor = w
        .cursor_position()
        .ok()
        .and_then(|p| w.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| w.primary_monitor().ok().flatten());
    if let (Some(m), Ok(size)) = (monitor, w.outer_size()) {
        let (mp, ms) = (m.position(), m.size());
        let x = mp.x + (ms.width as i32 - size.width as i32) / 2;
        let y = mp.y + (ms.height as f64 * 0.16) as i32;
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
    app.state::<AppState>().launcher_shown_at.store(now_ms(), Ordering::Relaxed);
    let _ = w.show();
    let _ = w.set_focus();
    let _ = w.emit_to(LAUNCHER, "launcher-shown", prefix);
}

pub fn hide_launcher<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(LAUNCHER) {
        let _ = w.hide();
    }
}

pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let app = window.app_handle();
    match (window.label(), event) {
        // Launcher disappears as soon as it loses focus, like Spotlight / Raycast.
        (LAUNCHER, WindowEvent::Focused(false)) => {
            let shown_at = app.state::<AppState>().launcher_shown_at.load(Ordering::Relaxed);
            if now_ms().saturating_sub(shown_at) > 250 {
                let _ = window.hide();
            }
        }
        (MAIN, WindowEvent::CloseRequested { api, .. }) => {
            if app.state::<AppState>().settings().close_to_tray {
                api.prevent_close();
                let _ = window.hide();
            }
        }
        _ => {}
    }
}
