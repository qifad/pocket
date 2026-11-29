mod clip_commands;
mod clips;
mod commands;
mod db;
mod desk;
mod desk_commands;
mod focus;
mod ocr;
mod search;
mod settings;
mod shortcut;
mod snippets;
mod state;
mod tray;
mod updater;
mod winclip;
mod windows;

use std::sync::{
    atomic::{AtomicBool, AtomicU64},
    Mutex,
};

use tauri::Manager;
use tauri_plugin_global_shortcut::ShortcutState;

use state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    tauri::Builder::default()
        // Must be first: a second launch just brings the running instance forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            windows::show_main(app, None);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        if let Some(action) = shortcut::action_for(_shortcut.id()) {
                            windows::run_action(app, &action);
                        }
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let data_dir = app.path().app_data_dir()?;
            let db = db::Db::open(&data_dir)?;
            let settings = settings::load(&db);
            let shortcut_errors = shortcut::apply_all(app.handle(), &settings.shortcuts);
            for (action, e) in &shortcut_errors {
                eprintln!("[pocket] shortcut for {action} not registered: {e}");
            }
            app.manage(AppState {
                db,
                data_dir,
                settings: Mutex::new(settings),
                shortcut_errors: Mutex::new(shortcut_errors),
                launcher_mode: Mutex::new(String::new()),
                start_minimized,
                main_shown_once: AtomicBool::new(false),
                launcher_shown_at: AtomicU64::new(0),
            });
            // Windows are declared with "create": false and built only now, once AppState is
            // managed: a fast (release) webview would otherwise call commands before it exists.
            for w in app.config().app.windows.clone() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), &w)?.build()?;
            }
            tray::create(app.handle())?;

            // Clipboard history: apply retention, drop orphaned images, then start listening.
            {
                let state = app.state::<AppState>();
                let s = state.settings().clone();
                if let Ok(files) = state.db.with(|c| clips::prune(c, s.clipboard_max_items, s.clipboard_max_days, state::now_ms() as i64)) {
                    clips::remove_files(&files);
                }
                clips::sweep_orphans(&state.db, &state.clips_dir());
            }
            winclip::start(app.handle().clone());
            search::init(app.handle());
            ocr::init(app.handle());
            updater::init(app.handle());
            focus::init(app.handle());
            windows::restore_widget(app.handle());
            Ok(())
        })
        .on_window_event(windows::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::get_app_info,
            commands::update_settings,
            commands::pause_shortcut,
            commands::show_main,
            commands::hide_launcher,
            commands::frontend_ready,
            commands::open_data_dir,
            commands::quit_app,
            clip_commands::clips_list,
            clip_commands::clips_count,
            clip_commands::clip_use,
            clip_commands::clip_set_pinned,
            clip_commands::clip_delete,
            clip_commands::clip_restore,
            clip_commands::clips_clear,
            clip_commands::file_infos,
            clip_commands::snippets_list,
            clip_commands::snippet_save,
            clip_commands::snippet_delete,
            clip_commands::snippet_preview,
            clip_commands::snippet_use,
            search::commands::files_search,
            search::commands::index_status,
            search::commands::index_rebuild,
            search::commands::fixed_drives,
            search::commands::file_open,
            search::commands::file_reveal,
            search::commands::file_copy_path,
            ocr::commands::ocr_start,
            ocr::commands::capture_show,
            ocr::commands::capture_close,
            ocr::commands::capture_origin,
            ocr::commands::ocr_recognize,
            ocr::commands::translate_text,
            ocr::commands::ocr_history_list,
            ocr::commands::ocr_history_delete,
            ocr::commands::ocr_pin,
            ocr::commands::pin_src,
            ocr::commands::ocr_languages,
            ocr::commands::paste_text,
            ocr::commands::copy_text,
            ocr::commands::ocr_model_status,
            ocr::commands::ocr_model_download,
            ocr::commands::ocr_model_cancel,
            ocr::commands::ocr_model_remove,
            ocr::commands::shot_finish,
            ocr::commands::shots_list,
            ocr::commands::shot_delete,
            ocr::commands::shot_copy,
            ocr::commands::shot_save,
            ocr::commands::shot_pin,
            ocr::commands::shot_dir,
            ocr::commands::shot_open_dir,
            ocr::commands::open_file,
            desk_commands::notes_list,
            desk_commands::note_create,
            desk_commands::note_update,
            desk_commands::note_delete,
            desk_commands::note_restore,
            desk_commands::todos_list,
            desk_commands::todo_add,
            desk_commands::todo_update,
            desk_commands::todo_delete,
            desk_commands::todo_restore,
            desk_commands::todos_reorder,
            desk_commands::todos_clear_done,
            desk_commands::focus_get,
            desk_commands::focus_control,
            desk_commands::focus_stats,
            desk_commands::widget_toggle,
            desk_commands::widget_hide,
            desk_commands::widget_resize,
            updater::commands::update_check,
            updater::commands::update_install,
            updater::commands::update_pending,
            updater::commands::backups_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Pocket");
}
