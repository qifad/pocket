use std::sync::atomic::Ordering;

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Runtime, Window, WindowEvent};

use crate::state::{now_ms, AppState};

pub const MAIN: &str = "main";
pub const LAUNCHER: &str = "launcher";
pub const WIDGET: &str = "widget";
const WIDGET_POS: &str = "widget-pos";
const WIDGET_OPEN: &str = "widget-open";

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
        "widget" => toggle_widget(app),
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

/// Floating notes / todos / focus widget. Remembers where it was left and whether it was open.
pub fn show_widget<R: Runtime>(app: &AppHandle<R>) {
    let Some(w) = app.get_webview_window(WIDGET) else { return };
    let state = app.state::<AppState>();
    let saved: Option<(i32, i32)> = state.db.get_json(WIDGET_POS);
    let size = w.outer_size().unwrap_or_default();
    // Use the saved spot only if it is still on a connected monitor (screens change).
    let on_screen = |x: i32, y: i32| {
        w.available_monitors().unwrap_or_default().iter().any(|m| {
            let (p, s) = (m.position(), m.size());
            x + 40 >= p.x && x + 40 < p.x + s.width as i32 && y + 20 >= p.y && y + 20 < p.y + s.height as i32
        })
    };
    let pos = saved.filter(|&(x, y)| on_screen(x, y)).or_else(|| {
        // Default: top-right corner of the primary monitor's work area.
        let m = w.primary_monitor().ok().flatten()?;
        let wa = m.work_area();
        let margin = (20.0 * m.scale_factor()) as i32;
        Some((wa.position.x + wa.size.width as i32 - size.width as i32 - margin, wa.position.y + margin))
    });
    if let Some((x, y)) = pos {
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
    let _ = w.set_always_on_top(state.settings().widget_on_top);
    let _ = w.show();
    let _ = state.db.set_json(WIDGET_OPEN, &true);
    let _ = w.emit_to(WIDGET, "widget-shown", ());
}

pub fn hide_widget<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(WIDGET) {
        let _ = w.hide();
    }
    let _ = app.state::<AppState>().db.set_json(WIDGET_OPEN, &false);
}

pub fn toggle_widget<R: Runtime>(app: &AppHandle<R>) {
    let visible = app.get_webview_window(WIDGET).is_some_and(|w| w.is_visible().unwrap_or(false));
    if visible { hide_widget(app) } else { show_widget(app) }
}

/// Reopen the widget at startup if it was open when Pocket last quit.
pub fn restore_widget<R: Runtime>(app: &AppHandle<R>) {
    if app.state::<AppState>().db.get_json::<bool>(WIDGET_OPEN).unwrap_or(false) {
        show_widget(app);
    }
}

pub fn apply_widget_on_top<R: Runtime>(app: &AppHandle<R>, on: bool) {
    if let Some(w) = app.get_webview_window(WIDGET) {
        let _ = w.set_always_on_top(on);
    }
}

/// Resize the widget to its content (logical px). A widget on the right half of its
/// monitor keeps its right edge in place, so folding into the capsule hugs the corner.
/// Returns whether the widget is anchored to the right, so the page can align to that edge.
pub fn resize_widget<R: Runtime>(app: &AppHandle<R>, width: f64, height: f64) -> bool {
    let Some(w) = app.get_webview_window(WIDGET) else { return false };
    let scale = w.scale_factor().unwrap_or(1.0);
    let (Ok(pos), Ok(old)) = (w.outer_position(), w.outer_size()) else { return false };
    let new_w = (width * scale).round() as i32;
    let new_h = (height * scale).round() as i32;
    let right_side = w
        .current_monitor()
        .ok()
        .flatten()
        .is_some_and(|m| pos.x + old.width as i32 / 2 > m.position().x + m.size().width as i32 / 2);
    let _ = w.set_size(tauri::PhysicalSize::new(new_w.max(1) as u32, new_h.max(1) as u32));
    if right_side {
        let _ = w.set_position(PhysicalPosition::new(pos.x + old.width as i32 - new_w, pos.y));
    }
    right_side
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
        (WIDGET, WindowEvent::Moved(p)) => {
            let _ = app.state::<AppState>().db.set_json(WIDGET_POS, &(p.x, p.y));
        }
        (WIDGET, WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            hide_widget(app);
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
