use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle,
};

use crate::windows;

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let launcher = MenuItem::with_id(app, "launcher", "打开启动器", true, None::<&str>)?;
    let main = MenuItem::with_id(app, "main", "打开主窗口", true, None::<&str>)?;
    let widget = MenuItem::with_id(app, "widget", "悬浮便签", true, None::<&str>)?;
    let focus = MenuItem::with_id(app, "focus", "开始 / 暂停专注", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 Pocket", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&launcher, &main, &sep2, &widget, &focus, &settings, &sep, &quit])?;

    let mut builder = TrayIconBuilder::with_id("pocket")
        .tooltip("Pocket")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "launcher" => windows::show_launcher(app, ""),
            "main" => windows::show_main(app, None),
            "widget" => windows::toggle_widget(app),
            "focus" => {
                let _ = crate::focus::control(app, "toggle");
            }
            "settings" => windows::show_main(app, Some("settings".into())),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                windows::show_main(tray.app_handle(), None);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}
