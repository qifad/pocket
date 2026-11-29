use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::Db;

const KEY: &str = "settings";
pub const THEMES: &[&str] = &["auto", "light", "dark"];

/// Global-shortcut actions with their default accelerators ("" = not set).
/// Defaults avoid combos common apps rely on (e.g. JetBrains' Ctrl+Shift+Space / Ctrl+Alt+V).
pub const SHORTCUT_ACTIONS: &[(&str, &str, &str)] = &[
    ("launcher", "打开启动器", "Alt+Space"),
    ("clipboard", "剪贴板历史", "Ctrl+Shift+V"),
    ("snippets", "文本片段", "Ctrl+Shift+Semicolon"),
    // Not Alt+Shift+Space: Chinese IMEs swallow Shift+Space (full/half-width toggle).
    ("files", "文件搜索", "Alt+Shift+E"),
    ("shot", "截图", "Alt+Shift+S"),
    ("ocr", "截图翻译", "Alt+Shift+X"),
    ("widget", "悬浮便签", "Alt+Shift+N"),
    ("main", "主窗口", ""),
];

fn default_shortcuts() -> BTreeMap<String, String> {
    SHORTCUT_ACTIONS.iter().map(|(k, _, v)| (k.to_string(), v.to_string())).collect()
}

fn action_label(k: &str) -> &str {
    SHORTCUT_ACTIONS.iter().find(|(a, _, _)| *a == k).map(|(_, l, _)| *l).unwrap_or(k)
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// "auto" | "light" | "dark"
    pub theme: String,
    /// action -> accelerator understood by the global-shortcut plugin (e.g. "Alt+Space");
    /// an empty string disables that shortcut.
    pub shortcuts: BTreeMap<String, String>,
    /// Pre-M3 single launcher shortcut; read once and folded into `shortcuts`.
    #[serde(skip_serializing)]
    pub launcher_shortcut: Option<String>,
    pub autostart: bool,
    /// Closing the main window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Stop recording the clipboard (content already saved is kept).
    pub clipboard_paused: bool,
    /// Unpinned history beyond this many entries is dropped, oldest first.
    pub clipboard_max_items: u32,
    /// Unpinned entries older than this are dropped; 0 keeps them forever.
    pub clipboard_max_days: u32,
    /// Copies made while one of these programs is in front are never recorded
    /// (matched case-insensitively against the executable name).
    pub clipboard_ignore_apps: Vec<String>,
    /// "windows" (built in) or "paddle" (PaddleOCR, models downloaded on request).
    pub ocr_engine: String,
    /// Folder for saved screenshots; empty means Pictures\Pocket.
    pub screenshot_dir: String,
    /// Floating widget (notes, todos, focus timer) stays above other windows.
    pub widget_on_top: bool,
    /// Widget background opacity in percent (40–100).
    pub widget_opacity: u32,
    /// Focus timer lengths in minutes.
    pub focus_minutes: u32,
    pub break_minutes: u32,
    pub long_break_minutes: u32,
    /// Every n-th break is a long one.
    pub long_break_every: u32,
    /// Start the break automatically when a focus session ends.
    pub focus_auto_break: bool,
    /// Look for a new version on GitHub at startup and every few hours.
    pub update_check: bool,
    /// Folders to index for file search; empty means every fixed drive.
    pub search_roots: Vec<String>,
    /// Folder names (anywhere) or full paths that are not indexed.
    pub search_excludes: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            shortcuts: default_shortcuts(),
            launcher_shortcut: None,
            autostart: false,
            close_to_tray: true,
            clipboard_paused: false,
            clipboard_max_items: 1000,
            clipboard_max_days: 30,
            clipboard_ignore_apps: ["KeePass", "KeePassXC", "1Password", "Bitwarden"].map(String::from).to_vec(),
            ocr_engine: "windows".into(),
            screenshot_dir: String::new(),
            update_check: true,
            widget_on_top: true,
            widget_opacity: 100,
            focus_minutes: 25,
            break_minutes: 5,
            long_break_minutes: 15,
            long_break_every: 4,
            focus_auto_break: true,
            search_roots: Vec::new(),
            search_excludes: [r"C:\Windows", "$Recycle.Bin", "System Volume Information", "node_modules", ".git", "__pycache__"]
                .map(String::from)
                .into_iter()
                // Temp churns constantly and is rarely searched. (%TEMP% may be an 8.3 short path
                // that never matches walked paths, so use %LOCALAPPDATA%\Temp.)
                .chain(std::env::var("LOCALAPPDATA").ok().map(|d| format!(r"{}\Temp", d.trim_end_matches('\\'))))
                .collect(),
        }
    }
}

pub fn load(db: &Db) -> Settings {
    let mut s: Settings = db.get_json(KEY).unwrap_or_default();
    if let Some(old) = s.launcher_shortcut.take() {
        s.shortcuts.insert("launcher".into(), old);
    }
    // Old default that Chinese IMEs intercept; only replaced if the user never changed it.
    if s.shortcuts.get("files").is_some_and(|v| v == "Alt+Shift+Space") {
        s.shortcuts.insert("files".into(), "Alt+Shift+E".into());
    }
    // Actions added in later versions get their default.
    for (k, _, v) in SHORTCUT_ACTIONS {
        s.shortcuts.entry(k.to_string()).or_insert_with(|| v.to_string());
    }
    s
}

pub fn save(db: &Db, s: &Settings) -> Result<(), String> {
    db.set_json(KEY, s)
}

/// Apply a partial update (`{"theme": "dark"}`) on top of `cur`, rejecting unknown keys
/// and invalid values so a typo in the frontend can't silently corrupt settings.
pub fn merge(cur: &Settings, patch: &Value) -> Result<Settings, String> {
    let patch = patch.as_object().ok_or("设置格式错误")?;
    let mut v = serde_json::to_value(cur).map_err(|e| e.to_string())?;
    let obj = v.as_object_mut().ok_or("设置格式错误")?;
    for (k, val) in patch {
        if !obj.contains_key(k) {
            return Err(format!("未知设置项：{k}"));
        }
        obj.insert(k.clone(), val.clone());
    }
    let next: Settings = serde_json::from_value(v).map_err(|e| format!("设置值无效：{e}"))?;
    if !THEMES.contains(&next.theme.as_str()) {
        return Err(format!("未知主题：{}", next.theme));
    }
    let mut next = next;
    next.launcher_shortcut = None;
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for (k, v) in next.shortcuts.iter_mut() {
        if !SHORTCUT_ACTIONS.iter().any(|(a, _, _)| a == k) {
            return Err(format!("未知快捷键项：{k}"));
        }
        *v = v.trim().to_string();
        if v.is_empty() {
            continue;
        }
        if let Some(other) = seen.insert(v.to_lowercase(), k) {
            return Err(format!("{v} 同时分配给了「{}」和「{}」", action_label(other), action_label(k)));
        }
    }
    if next.shortcuts.get("launcher").is_none_or(|v| v.is_empty()) {
        return Err("启动器的快捷键不能为空".into());
    }
    if !["windows", "paddle"].contains(&next.ocr_engine.as_str()) {
        return Err(format!("未知识别引擎：{}", next.ocr_engine));
    }
    if !(40..=100).contains(&next.widget_opacity) {
        return Err("便签透明度需在 40% 到 100% 之间".into());
    }
    if !(1..=180).contains(&next.focus_minutes) || !(1..=60).contains(&next.break_minutes) || !(1..=90).contains(&next.long_break_minutes) {
        return Err("专注 1–180 分钟，休息 1–60 分钟，长休息 1–90 分钟".into());
    }
    if !(2..=10).contains(&next.long_break_every) {
        return Err("长休息间隔需在 2 到 10 个专注之间".into());
    }
    if !(50..=20_000).contains(&next.clipboard_max_items) {
        return Err("剪贴板保留数量需在 50 到 20000 之间".into());
    }
    next.clipboard_ignore_apps = next
        .clipboard_ignore_apps
        .iter()
        .map(|s| s.trim().trim_end_matches(".exe").to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let clean = |v: &[String]| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in v.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&s)) {
                out.push(s);
            }
        }
        out
    };
    next.search_roots = clean(&next.search_roots);
    next.search_excludes = clean(&next.search_excludes);
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn merge_applies_known_keys() {
        let s = merge(&Settings::default(), &json!({ "theme": "dark", "closeToTray": false })).unwrap();
        assert_eq!(s.theme, "dark");
        assert!(!s.close_to_tray);
        assert_eq!(s.shortcuts["launcher"], "Alt+Space");
    }

    #[test]
    fn merge_rejects_unknown_key_and_bad_values() {
        assert!(merge(&Settings::default(), &json!({ "nope": 1 })).is_err());
        assert!(merge(&Settings::default(), &json!({ "theme": "pink" })).is_err());
        assert!(merge(&Settings::default(), &json!({ "autostart": "yes" })).is_err());
        assert!(merge(&Settings::default(), &json!({ "shortcuts": { "launcher": " " } })).is_err());
        assert!(merge(&Settings::default(), &json!({ "shortcuts": { "launcher": "Alt+Space", "nope": "F1" } })).is_err());
        assert!(merge(&Settings::default(), &json!({ "clipboardMaxItems": 10 })).is_err());
    }

    #[test]
    fn merge_normalises_ignore_list() {
        let s = merge(&Settings::default(), &json!({ "clipboardIgnoreApps": [" KeePass.exe ", "", "Bitwarden"] })).unwrap();
        assert_eq!(s.clipboard_ignore_apps, vec!["KeePass", "Bitwarden"]);
    }

    #[test]
    fn load_falls_back_to_defaults_and_fills_missing_fields() {
        let db = Db::open_in_memory();
        assert_eq!(load(&db), Settings::default());
        db.set_json(KEY, &json!({ "theme": "light" })).unwrap();
        let s = load(&db);
        assert_eq!(s.theme, "light");
        assert!(s.close_to_tray);
    }

    #[test]
    fn shortcuts_reject_duplicates_and_migrate_legacy() {
        let dup = json!({ "shortcuts": { "launcher": "Alt+Space", "clipboard": "alt+space" } });
        let e = merge(&Settings::default(), &dup).unwrap_err();
        assert!(e.contains("同时分配"), "{e}");
        let ok = merge(&Settings::default(), &json!({ "shortcuts": { "launcher": "F2", "main": "" } })).unwrap();
        assert_eq!(ok.shortcuts["launcher"], "F2");

        let db = Db::open_in_memory();
        db.set_json(KEY, &json!({ "launcherShortcut": "Ctrl+Space" })).unwrap();
        let s = load(&db);
        assert_eq!(s.shortcuts["launcher"], "Ctrl+Space");
        assert_eq!(s.shortcuts["clipboard"], "Ctrl+Shift+V");
        assert_eq!(s.shortcuts["ocr"], "Alt+Shift+X");

        // the IME-unfriendly old default for file search is migrated
        db.set_json(KEY, &json!({ "shortcuts": { "launcher": "Alt+Space", "files": "Alt+Shift+Space" } })).unwrap();
        assert_eq!(load(&db).shortcuts["files"], "Alt+Shift+E");
        assert!(!serde_json::to_string(&s).unwrap().contains("launcherShortcut"));
    }
}
