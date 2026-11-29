//! Plain screenshots: crop the frozen frame, copy / save / pin, and keep a history.

use std::{fs, path::PathBuf};

use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::{save_png, OcrState};
use crate::state::{now_ms, AppState};

const MAX_HISTORY: i64 = 200;

/// A top-level window's visible bounds, relative to the captured monitor (physical px).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct WinRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Visible windows in z-order (topmost first), clipped to the monitor at (mx, my, mw, mh).
/// Used to snap the selection to the window under the cursor.
pub fn window_rects(mx: i32, my: i32, mw: i32, mh: i32) -> Vec<WinRect> {
    use ::windows::Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible},
    };
    let mut raw: Vec<RECT> = Vec::new();
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> ::windows::core::BOOL {
        unsafe {
            let out = &mut *(lp.0 as *mut Vec<RECT>);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || pid == std::process::id() || GetWindowTextLengthW(hwnd) == 0 {
                return true.into();
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
            if cloaked != 0 {
                return true.into();
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32).is_ok() {
                out.push(r);
            }
            true.into()
        }
    }
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut raw as *mut _ as isize));
    }
    raw.into_iter()
        .filter_map(|r| {
            let (l, t) = ((r.left - mx).max(0), (r.top - my).max(0));
            let (rr, b) = ((r.right - mx).min(mw), (r.bottom - my).min(mh));
            (rr - l >= 40 && b - t >= 30).then(|| WinRect { x: l, y: t, w: rr - l, h: b - t })
        })
        .collect()
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    pub id: i64,
    pub path: String,
    pub width: i64,
    pub height: i64,
    pub saved_path: Option<String>,
    pub created_at: i64,
}

/// Where "保存" puts screenshots: the configured folder, else Pictures\Pocket.
pub fn save_dir(app: &AppHandle) -> PathBuf {
    let s = app.state::<AppState>().settings().screenshot_dir.clone();
    if !s.trim().is_empty() {
        return PathBuf::from(s.trim());
    }
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join("Pictures").join("Pocket")
}

fn export(app: &AppHandle, src: &str) -> Result<String, String> {
    let dir = save_dir(app);
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建保存文件夹：{e}"))?;
    let name = chrono::Local::now().format("Pocket_%Y%m%d_%H%M%S").to_string();
    let mut dest = dir.join(format!("{name}.png"));
    let mut n = 2;
    while dest.exists() {
        dest = dir.join(format!("{name}_{n}.png"));
        n += 1;
    }
    fs::copy(src, &dest).map_err(|e| format!("保存失败：{e}"))?;
    Ok(dest.to_string_lossy().into_owned())
}

fn get(app: &AppHandle, id: i64) -> Result<Shot, String> {
    let st = app.state::<AppState>();
    st.db.with(|c| {
        c.query_row("SELECT id, path, width, height, saved_path, created_at FROM screenshots WHERE id = ?1", [id], |r| {
            Ok(Shot { id: r.get(0)?, path: r.get(1)?, width: r.get(2)?, height: r.get(3)?, saved_path: r.get(4)?, created_at: r.get(5)? })
        })
    })
}

/// Crop the selection out of the frozen frame and store it. `action`: "copy" | "save" | "none".
pub fn finish(app: &AppHandle, x: u32, y: u32, w: u32, h: u32, action: &str) -> Result<Shot, String> {
    let crop = {
        let st = app.state::<OcrState>();
        let guard = st.frame.lock().unwrap();
        let f = guard.as_ref().ok_or("截图已失效，请重新截图")?;
        let (fw, fh) = f.img.dimensions();
        let x = x.min(fw.saturating_sub(1));
        let y = y.min(fh.saturating_sub(1));
        image::imageops::crop_imm(&f.img, x, y, w.clamp(1, fw - x), h.clamp(1, fh - y)).to_image()
    };
    let dir = app.state::<AppState>().clips_dir().join("shots");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.png", now_ms()));
    save_png(&crop, &path)?;
    let path = path.to_string_lossy().into_owned();
    let saved = if action == "save" { Some(export(app, &path)?) } else { None };
    let now = now_ms() as i64;
    let id = {
        let st = app.state::<AppState>();
        st.db.with(|c| {
            c.execute(
                "INSERT INTO screenshots (path, width, height, saved_path, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![path, crop.width(), crop.height(), saved, now],
            )?;
            Ok(c.last_insert_rowid())
        })?
    };
    if action == "copy" {
        crate::winclip::write_image_file(&path)?;
    }
    prune(app);
    let _ = app.emit("shots-changed", ());
    get(app, id)
}

fn prune(app: &AppHandle) {
    let st = app.state::<AppState>();
    let old: Vec<(i64, String)> = st
        .db
        .with(|c| {
            c.prepare("SELECT id, path FROM screenshots ORDER BY created_at DESC LIMIT -1 OFFSET ?1")?
                .query_map([MAX_HISTORY], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
        .unwrap_or_default();
    for (id, p) in old {
        let _ = st.db.with(|c| c.execute("DELETE FROM screenshots WHERE id = ?1", [id]));
        let _ = fs::remove_file(p);
    }
}

pub fn list(app: &AppHandle, limit: u32) -> Result<Vec<Shot>, String> {
    let st = app.state::<AppState>();
    st.db.with(|c| {
        c.prepare("SELECT id, path, width, height, saved_path, created_at FROM screenshots ORDER BY created_at DESC LIMIT ?1")?
            .query_map([limit], |r| {
                Ok(Shot { id: r.get(0)?, path: r.get(1)?, width: r.get(2)?, height: r.get(3)?, saved_path: r.get(4)?, created_at: r.get(5)? })
            })?
            .collect()
    })
}

pub fn delete(app: &AppHandle, id: i64) -> Result<(), String> {
    let s = get(app, id)?;
    {
        let st = app.state::<AppState>();
        st.db.with(|c| c.execute("DELETE FROM screenshots WHERE id = ?1", [id]))?;
    }
    let _ = fs::remove_file(&s.path); // the exported copy (if any) is the user's file and stays
    let _ = app.emit("shots-changed", ());
    Ok(())
}

pub fn copy(app: &AppHandle, id: i64) -> Result<(), String> {
    crate::winclip::write_image_file(&get(app, id)?.path)
}

/// Export a history entry to the save folder; returns the new file's path.
pub fn save(app: &AppHandle, id: i64) -> Result<String, String> {
    let s = get(app, id)?;
    let dest = export(app, &s.path)?;
    {
        let st = app.state::<AppState>();
        st.db.with(|c| c.execute("UPDATE screenshots SET saved_path = ?1 WHERE id = ?2", params![dest, id]))?;
    }
    let _ = app.emit("shots-changed", ());
    Ok(dest)
}

/// Pin a history entry at its real size, centred on the monitor under the mouse.
pub fn pin_from_history(app: &AppHandle, id: i64) -> Result<(), String> {
    let s = get(app, id)?;
    let (cx, cy) = super::cursor();
    let (mx, my, mw, mh) = xcap::Monitor::from_point(cx, cy)
        .ok()
        .map(|m| (m.x().unwrap_or(0), m.y().unwrap_or(0), m.width().unwrap_or(1920) as i32, m.height().unwrap_or(1080) as i32))
        .unwrap_or((0, 0, 1920, 1080));
    let (w, h) = (s.width as i32, s.height as i32);
    super::pin(app, s.path, mx + (mw - w).max(0) / 2, my + (mh - h).max(0) / 2, w as u32, h as u32)
}
